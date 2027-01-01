//! The file of a plugin: a WebAssembly module with its description in a section of its own.
//!
//! [`open`] reads just enough of the module to hold it to what a plugin may be, and writes it again
//! with an upper limit on its memory and tables. The engine of the web view then keeps to that limit
//! and checks everything else, as it does for any page. What is refused here, and why:
//!
//! * imports other than `electura.host`: they would be a way out;
//! * shared, 64-bit or several memories, and types for objects and exceptions: the first could not be
//!   limited in the same way, the others take room outside the memory, where nothing limits it;
//! * sections this program does not know.

use crate::manifest::Manifest;

/// The largest file of a plugin.
pub const MOST_BYTES: usize = 4 * 1024 * 1024;
/// The memory a plugin may have, in pages of 64 kB: 256 MB.
pub const MOST_PAGES: u32 = 4096;
/// Entries of its tables, all together.
const MOST_ENTRIES: u32 = 65_536;
/// The name of the section with the description.
pub const SECTION: &str = "electura-plugin";

const HEADER: &[u8] = b"\0asm\x01\0\0\0";
const I32: u8 = 0x7F;
const FUNC: u8 = 0x70;

/// A plugin that was read.
#[derive(Debug)]
pub struct Opened {
    pub manifest: Manifest,
    /// The module to run.
    pub module: Vec<u8>,
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Reader { bytes, at: 0 }
    }
    fn done(&self) -> bool {
        self.at >= self.bytes.len()
    }
    fn byte(&mut self) -> Result<u8, String> {
        let b = *self.bytes.get(self.at).ok_or_else(cut_off)?;
        self.at += 1;
        Ok(b)
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.at.checked_add(n).filter(|e| *e <= self.bytes.len()).ok_or_else(cut_off)?;
        let out = &self.bytes[self.at..end];
        self.at = end;
        Ok(out)
    }
    /// A whole number in LEB128.
    fn number(&mut self) -> Result<u32, String> {
        let mut out = 0u32;
        for shift in [0, 7, 14, 21, 28] {
            let b = self.byte()?;
            if shift == 28 && b > 0x0F {
                break;
            }
            out |= u32::from(b & 0x7F) << shift;
            if b < 0x80 {
                return Ok(out);
            }
        }
        Err("it is not a correct WebAssembly module".into())
    }
    fn name(&mut self) -> Result<&'a str, String> {
        let n = self.number()? as usize;
        std::str::from_utf8(self.take(n)?).map_err(|_| "it is not a correct WebAssembly module".into())
    }
    /// The smallest and, when stated, the largest size of a memory or table.
    fn limits(&mut self, what: &str) -> Result<(u32, Option<u32>), String> {
        match self.byte()? {
            0 => Ok((self.number()?, None)),
            1 => Ok((self.number()?, Some(self.number()?))),
            _ => Err(format!("its {what} is shared or of a kind that cannot be limited")),
        }
    }
}

fn cut_off() -> String {
    "the file is cut off".into()
}

fn put_number(out: &mut Vec<u8>, mut n: u32) {
    while n >= 0x80 {
        out.push(n as u8 | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
}

fn put_section(out: &mut Vec<u8>, id: u8, body: &[u8]) {
    out.push(id);
    put_number(out, body.len() as u32);
    out.extend_from_slice(body);
}

fn put_limits(out: &mut Vec<u8>, (min, max): (u32, u32)) {
    out.push(1);
    put_number(out, min);
    put_number(out, max);
}

/// The limits with an upper one that is at most `most`.
fn capped((min, max): (u32, Option<u32>), most: u32, what: &str) -> Result<(u32, u32), String> {
    if min > most {
        return Err(format!("it wants more {what} than a plugin may have"));
    }
    Ok((min, max.unwrap_or(most).clamp(min, most)))
}

fn sections(bytes: &[u8]) -> Result<Vec<(u8, &[u8])>, String> {
    if !bytes.starts_with(&HEADER[..4]) {
        return Err("it is not a WebAssembly file".into());
    }
    if !bytes.starts_with(HEADER) {
        return Err("it is a WebAssembly file of another kind than plugins are (a component, or a later version)".into());
    }
    let mut r = Reader::new(&bytes[HEADER.len()..]);
    let mut out = Vec::new();
    while !r.done() {
        let id = r.byte()?;
        let n = r.number()? as usize;
        out.push((id, r.take(n)?));
    }
    Ok(out)
}

/// Read a plugin and make its module safe to run.
pub fn open(bytes: &[u8]) -> Result<Opened, String> {
    if bytes.len() > MOST_BYTES {
        return Err(format!("it is larger than {} MB", MOST_BYTES / 1024 / 1024));
    }
    let sections = sections(bytes)?;
    let mut description = None;
    let mut out = HEADER.to_vec();
    // For each kind of function: is it (i32, i32) -> i32?
    let mut types: Vec<bool> = Vec::new();
    let (mut memory, mut exported) = (false, [false; 3]);
    for (id, body) in sections {
        let mut r = Reader::new(body);
        match id {
            // Sections for other programs are left out: some make the tools of a browser load an address.
            0 => {
                if r.name()? == SECTION && description.replace(&body[r.at..]).is_some() {
                    return Err("it has two descriptions".into());
                }
                continue;
            }
            1 => types = read_types(&mut r)?,
            2 => read_imports(&mut r, &types)?,
            4 => {
                put_section(&mut out, id, &capped_tables(&mut r)?);
                continue;
            }
            5 => {
                if r.number()? != 1 {
                    return Err("it has more than one memory".into());
                }
                let limits = capped(r.limits("memory")?, MOST_PAGES, "memory")?;
                let mut body = vec![1];
                put_limits(&mut body, limits);
                put_section(&mut out, id, &body);
                memory = true;
                continue;
            }
            7 => {
                for _ in 0..r.number()? {
                    let name = r.name()?;
                    let kind = r.byte()?;
                    r.number()?;
                    if let Some(i) = [("memory", 2), ("el_alloc", 0), ("el_call", 0)].iter().position(|x| *x == (name, kind)) {
                        exported[i] = true;
                    }
                }
            }
            3 | 6 | 8..=12 => {}
            _ => return Err("it uses a part of WebAssembly that plugins may not use".into()),
        }
        put_section(&mut out, id, body);
    }
    let description = description.ok_or("it is a WebAssembly file, but not a plugin for Electura: there is no description in it")?;
    let manifest = Manifest::read(description)?;
    if !memory || exported != [true; 3] {
        return Err("it does not export memory, el_alloc and el_call, which Electura calls it by".into());
    }
    Ok(Opened { manifest, module: out })
}

fn read_types(r: &mut Reader) -> Result<Vec<bool>, String> {
    let mut out = Vec::new();
    for _ in 0..r.number()? {
        // Objects (structs, arrays) live outside the memory. They begin with another byte.
        if r.byte()? != 0x60 {
            return Err("it uses objects outside its memory, which cannot be limited".into());
        }
        let mut lists = [&[][..]; 2];
        for list in &mut lists {
            let n = r.number()? as usize;
            *list = r.take(n)?;
            // Numbers, vectors, and references to functions or to things of the host.
            if list.iter().any(|t| !matches!(t, 0x7B..=0x7F | 0x70 | 0x6F)) {
                return Err("it uses types that plugins may not use".into());
            }
        }
        out.push(lists == [&[I32, I32][..], &[I32][..]]);
    }
    Ok(out)
}

fn read_imports(r: &mut Reader, types: &[bool]) -> Result<(), String> {
    for _ in 0..r.number()? {
        let (from, name, kind) = (r.name()?, r.name()?, r.byte()?);
        if (from, name, kind) != ("electura", "host", 0) {
            let short = |s: &str| s.chars().filter(|c| !crate::manifest::hidden(*c)).take(40).collect::<String>();
            return Err(format!("it asks for '{}.{}', which a plugin does not get", short(from), short(name)));
        }
        if types.get(r.number()? as usize) != Some(&true) {
            return Err("it calls electura.host in another way than (address, length) -> address".into());
        }
    }
    Ok(())
}

fn capped_tables(r: &mut Reader) -> Result<Vec<u8>, String> {
    let n = r.number()?;
    let mut body = Vec::new();
    put_number(&mut body, n);
    let mut left = MOST_ENTRIES;
    for i in 0..n {
        if r.byte()? != FUNC {
            return Err("it has a table of a kind that plugins may not use".into());
        }
        // What one table does not need is there for the next; the last one gets the rest.
        let limits = r.limits("table")?;
        let most = if i + 1 == n { left } else { limits.1.unwrap_or(limits.0).max(limits.0) };
        let limits = capped(limits, most.min(left), "room in tables")?;
        left -= limits.1;
        body.push(FUNC);
        put_limits(&mut body, limits);
    }
    Ok(body)
}

/// A module with a description in it: how a plugin is made from what another compiler gives.
pub fn pack(module: &[u8], description: &[u8]) -> Result<Vec<u8>, String> {
    Manifest::read(description)?;
    let mut out = HEADER.to_vec();
    for (id, body) in sections(module)? {
        if id != 0 || Reader::new(body).name() != Ok(SECTION) {
            put_section(&mut out, id, body);
        }
    }
    let mut body = Vec::new();
    put_number(&mut body, SECTION.len() as u32);
    body.extend_from_slice(SECTION.as_bytes());
    body.extend_from_slice(description);
    put_section(&mut out, 0, &body);
    open(&out)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ABOUT: &[u8] = br#"{"protocol":1,"id":"test","name":"Test","version":"1.0.0","about":"For tests.","commands":[{"id":"go","title":"Go"}]}"#;

    fn section(id: u8, body: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        put_section(&mut out, id, body);
        out
    }
    fn description(text: &[u8]) -> Vec<u8> {
        section(0, &[&[15], SECTION.as_bytes(), text].concat())
    }
    fn text(s: &str) -> Vec<u8> {
        [&[s.len() as u8], s.as_bytes()].concat()
    }
    const TYPES: &[u8] = &[2, 0x60, 2, I32, I32, 1, I32, 0x60, 1, I32, 1, I32];
    fn import(from: &str, name: &str, kind: u8, of: u8) -> Vec<u8> {
        section(2, &[vec![1], text(from), text(name), vec![kind, of]].concat())
    }
    fn exports() -> Vec<u8> {
        section(7, &[vec![3], text("memory"), vec![2, 0], text("el_alloc"), vec![0, 1], text("el_call"), vec![0, 2]].concat())
    }
    /// A plugin made of these parts: it has the right outside, and functions that return 0.
    fn made(types: &[u8], import: Vec<u8>, table: Vec<u8>, memory: &[u8]) -> Vec<u8> {
        [HEADER.to_vec(), section(1, types), import, section(3, &[2, 1, 0]), table, section(5, memory), exports(), section(10, &[2, 4, 0, 0x41, 0, 0x0B, 4, 0, 0x41, 0, 0x0B]), description(ABOUT)].concat()
    }
    fn usual() -> Vec<u8> {
        made(TYPES, import("electura", "host", 0, 0), vec![], &[1, 0, 1])
    }
    fn refused(bytes: &[u8], why: &str) {
        let e = open(bytes).unwrap_err();
        assert!(e.contains(why), "{why}: {e}");
    }
    fn part(module: &[u8], id: u8) -> Vec<u8> {
        sections(module).unwrap().iter().find(|s| s.0 == id).unwrap().1.to_vec()
    }

    #[test]
    fn memory_and_tables_get_an_upper_limit() {
        let o = open(&usual()).unwrap();
        assert_eq!(o.manifest.id, "test");
        assert_eq!(part(&o.module, 5), [1, 1, 1, 0x80, 0x20], "4096 pages");
        assert!(sections(&o.module).unwrap().iter().all(|s| s.0 != 0), "nothing for other programs is left");
        let small = open(&made(TYPES, import("electura", "host", 0, 0), vec![], &[1, 1, 1, 5])).unwrap();
        assert_eq!(part(&small.module, 5), [1, 1, 1, 5], "its own limit stays when it is lower");
        let large = open(&made(TYPES, import("electura", "host", 0, 0), vec![], &[1, 1, 1, 0x80, 0x80, 4])).unwrap();
        assert_eq!(part(&large.module, 5), [1, 1, 1, 0x80, 0x20]);
        let t = open(&made(TYPES, import("electura", "host", 0, 0), section(4, &[2, FUNC, 0, 3, FUNC, 0, 9]), &[1, 0, 1])).unwrap();
        assert_eq!(part(&t.module, 4), [2, FUNC, 1, 3, 3, FUNC, 1, 9, 0xFD, 0xFF, 3], "65,536 entries together");
    }

    #[test]
    fn there_is_one_way_out() {
        for (from, name) in [("env", "el_now"), ("wasi_snapshot_preview1", "fd_write"), ("electura", "file"), ("", "")] {
            refused(&made(TYPES, import(from, name, 0, 0), vec![], &[1, 0, 1]), "does not get");
        }
        refused(&made(TYPES, import("electura", "host", 2, 0), vec![], &[1, 0, 1]), "does not get");
        refused(&made(TYPES, import("electura", "host", 0, 1), vec![], &[1, 0, 1]), "in another way");
        refused(&made(TYPES, import("electura", "host", 0, 9), vec![], &[1, 0, 1]), "in another way");
        open(&made(TYPES, vec![], vec![], &[1, 0, 1])).expect("a plugin that needs nothing");
    }

    #[test]
    fn what_could_not_be_limited_is_refused() {
        let host = || import("electura", "host", 0, 0);
        for (memory, why) in [(&[1u8, 3, 1, 2][..], "shared"), (&[1, 4, 1], "shared"), (&[2, 0, 1, 0, 1], "more than one"), (&[1, 0, 0x81, 0x20], "more memory"), (&[1, 0], "cut off")] {
            refused(&made(TYPES, host(), vec![], memory), why);
        }
        refused(&made(&[1, 0x5F, 1, I32, 1], host(), vec![], &[1, 0, 1]), "objects");
        refused(&made(&[1, 0x4E, 1, 0x5E, I32, 1], host(), vec![], &[1, 0, 1]), "objects");
        refused(&made(&[1, 0x60, 1, 0x6E, 0], host(), vec![], &[1, 0, 1]), "types");
        refused(&made(TYPES, host(), section(13, &[1, 0, 0]), &[1, 0, 1]), "may not use");
        refused(&made(TYPES, host(), section(4, &[1, 0x6F, 0, 1]), &[1, 0, 1]), "table");
        refused(&made(TYPES, host(), section(4, &[1, FUNC, 0, 0x81, 0x80, 4]), &[1, 0, 1]), "room in tables");
        refused(&made(TYPES, host(), section(4, &[2, FUNC, 0, 0xFF, 0xFF, 3, FUNC, 0, 9]), &[1, 0, 1]), "room in tables");
        refused(&vec![0; MOST_BYTES + 1], "larger than 4 MB");
    }

    #[test]
    fn a_file_that_is_no_plugin_says_what_it_is() {
        refused(b"PK\x03\x04", "not a WebAssembly file");
        refused(b"", "not a WebAssembly file");
        refused(b"\0asm\x0d\0\x01\0", "of another kind");
        refused(HEADER, "not a plugin");
        refused(&[HEADER.to_vec(), description(ABOUT)].concat(), "does not export");
        refused(&[usual(), description(ABOUT)].concat(), "two descriptions");
        refused(&[HEADER.to_vec(), description(b"{}")].concat(), "description");
    }

    #[test]
    fn a_description_is_put_in_and_replaced() {
        let bare: Vec<u8> = usual()[..usual().len() - description(ABOUT).len()].to_vec();
        refused(&bare, "not a plugin");
        let first = pack(&bare, ABOUT).unwrap();
        assert_eq!(first, usual());
        let text = String::from_utf8(ABOUT.to_vec()).unwrap().replace("1.0.0", "1.0.1");
        assert_eq!(open(&pack(&first, text.as_bytes()).unwrap()).unwrap().manifest.version, "1.0.1");
        assert!(pack(&bare, b"{}").is_err() && pack(b"x", ABOUT).is_err());
    }

    /// Whatever is done to the bytes, the answer is a result: no crash, no endless work.
    #[test]
    fn broken_files_are_refused_and_do_no_harm() {
        let good = made(TYPES, import("electura", "host", 0, 0), section(4, &[1, FUNC, 0, 3]), &[1, 0, 1]);
        open(&good).unwrap();
        for n in 0..good.len() {
            let _ = open(&good[..n]);
        }
        let mut seed = 12345u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as usize
        };
        for _ in 0..20_000 {
            let mut b = good.clone();
            for _ in 0..1 + next() % 4 {
                let at = next() % b.len();
                b[at] = next() as u8;
            }
            if let Ok(o) = open(&b) {
                let memory = part(&o.module, 5);
                let mut r = Reader::new(&memory[1..]);
                assert!(matches!(r.limits("").unwrap(), (_, Some(max)) if max <= MOST_PAGES), "a limit, whatever else changed");
            }
        }
    }
}
