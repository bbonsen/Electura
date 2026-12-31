//! Writes the net list for the electrical test of the bare board: IPC-D-356A.
//!
//! One line of fixed columns per pad and via, in units of 0.0001 inch, y up.

use std::collections::BTreeMap;
use std::fmt::Write;

use electura_core::board::PlacedPad;
use electura_core::{PadKind, Via};

use crate::gerber::Header;

fn units(mm: f64) -> i64 {
    (mm / 25.4 * 10_000.0).round() as i64
}

/// Net names of at most 14 characters, as the format has room for. Longer ones get a number, and the
/// file says which name it stands for.
struct Nets {
    short: BTreeMap<String, String>,
}

impl Nets {
    fn name(&mut self, net: &str) -> String {
        if net.is_empty() {
            return "N/C".into();
        }
        let plain = net.len() <= 14 && net.chars().all(|c| c.is_ascii_graphic()) && !net.starts_with("NNAME");
        if plain {
            return net.to_string();
        }
        let next = format!("NNAME{}", self.short.len() + 1);
        self.short.entry(net.to_string()).or_insert(next).clone()
    }
}

struct Record<'a> {
    net: String,
    reference: &'a str,
    pin: &'a str,
    /// Diameter and whether it is plated.
    hole: Option<(f64, bool)>,
    /// 0: from both sides, else the layer from 1.
    access: usize,
    at: [f64; 2],
    size: [f64; 2],
    /// Counter-clockwise.
    rot: f64,
    /// Sides covered by solder mask: 0 none, 1 top, 2 bottom, 3 both.
    mask: u8,
}

fn cut(s: &str, n: usize) -> String {
    s.chars().filter(char::is_ascii_graphic).take(n).collect()
}

fn line(r: &Record) -> String {
    let code = match r.hole {
        Some((_, true)) => "317",
        Some((_, false)) => "367",
        None => "327",
    };
    let mut out = format!("{code}{:<14}   {:<6}", r.net, cut(r.reference, 6));
    write!(out, "{}{:<4}{}", if r.pin.is_empty() { ' ' } else { '-' }, cut(r.pin, 4), if r.reference == "VIA" { 'M' } else { ' ' }).unwrap();
    match r.hole {
        Some((d, plated)) => write!(out, "D{:04}{}", units(d).min(9999), if plated { 'P' } else { 'U' }).unwrap(),
        None => out += "      ",
    }
    let signed = |v: f64| {
        let v = units(v);
        format!("{}{:06}", if v < 0 { '-' } else { '+' }, v.abs().min(999_999))
    };
    write!(out, "A{:02}X{}Y{}", r.access, signed(r.at[0]), signed(r.at[1])).unwrap();
    // A second size of 0 stands for a circle.
    let round = (r.size[0] - r.size[1]).abs() < 1e-9;
    let size = |v: f64| units(v).clamp(0, 9999);
    write!(out, "X{:04}Y{:04}", size(r.size[0]), if round { 0 } else { size(r.size[1]) }).unwrap();
    writeln!(out, "R{:03} S{}", r.rot.rem_euclid(360.0).round() as i64 % 360, r.mask).unwrap();
    out
}

/// The net list of a board with `header.layers` copper layers.
pub fn write(pads: &[PlacedPad], vias: &[Via], header: &Header) -> String {
    let mut nets = Nets { short: BTreeMap::new() };
    let bottom = header.layers.max(1) - 1;
    let mut lines = String::new();
    for p in pads {
        let round = matches!(p.shape, electura_core::PadShape::Round) || (p.w - p.h).abs() < 1e-9 && p.shape == electura_core::PadShape::Oval;
        let size = if round { [p.w, p.w] } else { [p.w, p.h + if p.w == p.h { 2e-3 } else { 0.0 }] };
        let through = p.kind != PadKind::Smd;
        lines += &line(&Record {
            net: if p.kind == PadKind::Npth { "N/C".into() } else { nets.name(&p.net) },
            reference: &p.reference,
            pin: &p.number,
            hole: p.drill.filter(|_| through).map(|d| (d, p.kind == PadKind::Through)),
            access: if through { 0 } else if p.first_layer == 0 { 1 } else { bottom + 1 },
            at: header.at([p.x, p.y]),
            size,
            rot: -p.rot,
            mask: if through { 0 } else if p.first_layer == 0 { 2 } else { 1 },
        });
    }
    for v in vias {
        let (from, to) = (v.from.min(v.to), v.from.max(v.to).min(bottom));
        let access = if from == 0 && to == bottom { 0 } else if to == bottom { bottom + 1 } else { from + 1 };
        let via = Record { net: nets.name(&v.net), reference: "VIA", pin: "", hole: Some((v.drill, true)), access, at: header.at([v.x, v.y]), size: [v.diameter, v.diameter], rot: 0.0, mask: 3 };
        if access == 0 {
            lines += &line(&via);
            continue;
        }
        // A hole that does not go through takes two lines: which layers it joins, and the copper
        // that can be touched on the outside.
        let first = line(&via);
        writeln!(lines, "307{}{:15}S3L{:02}L{:02}", &first[3..57], "", from + 1, to + 1).unwrap();
        if from == 0 || to == bottom {
            lines += &line(&Record { hole: None, ..via }).replacen("327", "027", 1);
        }
    }
    let mut out = format!("P  JOB   {}\nP  CODE  00\nP  UNITS CUST 0\nP  VER   IPC-D-356A\nP  IMAGE PRIMARY\n", cut(&header.project.replace(' ', "_"), 60));
    let mut aliases: Vec<(&String, &String)> = nets.short.iter().map(|(long, short)| (short, long)).collect();
    aliases.sort_by_key(|(short, _)| (short.len(), (*short).clone()));
    for (short, long) in aliases {
        // Characters the format does not have are left out; the number in front keeps names apart.
        writeln!(out, "P  {short:<7} {}", cut(long, 60)).unwrap();
    }
    out + &lines + "999\n"
}
