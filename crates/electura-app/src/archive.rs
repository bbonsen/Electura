//! Unpacking a `.tar.gz` while it comes in, file by file, without keeping more than the last 32 kB.
//! Everything in it is untrusted: whoever calls [`unpack`] says which names it takes and how much.

use std::io::{self, Read};

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("The archive is damaged: {what}."))
}

// ---- deflate (RFC 1951) in gzip (RFC 1952) ---------------------------------------------------------------

const WINDOW: usize = 32 * 1024;

/// A canonical Huffman code: how many codes have each length, and the symbols in the order of their codes.
struct Huffman {
    count: [u16; 16],
    symbols: Vec<u16>,
}

impl Huffman {
    fn new(lengths: &[u8]) -> io::Result<Huffman> {
        let mut count = [0u16; 16];
        lengths.iter().for_each(|l| count[*l as usize] += 1);
        count[0] = 0;
        let mut left = 1i32;
        for c in &count[1..] {
            left = left * 2 - i32::from(*c);
            if left < 0 {
                return Err(bad("a code table with too many codes"));
            }
        }
        let mut at = [0u16; 16];
        for i in 1..15 {
            at[i + 1] = at[i] + count[i];
        }
        let mut symbols = vec![0; lengths.len()];
        for (s, l) in lengths.iter().enumerate().filter(|(_, l)| **l > 0) {
            symbols[at[*l as usize] as usize] = s as u16;
            at[*l as usize] += 1;
        }
        Ok(Huffman { count, symbols })
    }
}

enum Block {
    /// Between two blocks.
    None,
    Stored(usize),
    Coded(Huffman, Huffman),
}

/// Reads the contents of a gzip file from the file.
pub struct Gunzip<R> {
    from: R,
    /// Bytes read and not used yet.
    buffer: Vec<u8>,
    used: usize,
    bits: u32,
    have: u32,
    window: Vec<u8>,
    /// Where the next byte goes in the window, and how many of those before it have been handed out.
    at: usize,
    block: Block,
    last: bool,
    done: bool,
    /// What is still to be copied from earlier on: length and distance.
    copy: (usize, usize),
    total: u64,
    crc: u32,
    table: [u32; 256],
}

const LENGTH: [(u16, u8); 29] = [
    (3, 0), (4, 0), (5, 0), (6, 0), (7, 0), (8, 0), (9, 0), (10, 0), (11, 1), (13, 1), (15, 1), (17, 1), (19, 2), (23, 2), (27, 2), (31, 2), (35, 3), (43, 3), (51, 3), (59, 3), (67, 4),
    (83, 4), (99, 4), (115, 4), (131, 5), (163, 5), (195, 5), (227, 5), (258, 0),
];
const DISTANCE: [(u16, u8); 30] = [
    (1, 0), (2, 0), (3, 0), (4, 0), (5, 1), (7, 1), (9, 2), (13, 2), (17, 3), (25, 3), (33, 4), (49, 4), (65, 5), (97, 5), (129, 6), (193, 6), (257, 7), (385, 7), (513, 8), (769, 8),
    (1025, 9), (1537, 9), (2049, 10), (3073, 10), (4097, 11), (6145, 11), (8193, 12), (12289, 12), (16385, 13), (24577, 13),
];
/// The order in which the lengths of the code for the lengths are written.
const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

impl<R: Read> Gunzip<R> {
    pub fn new(from: R) -> io::Result<Gunzip<R>> {
        let table = std::array::from_fn(|i| (0..8).fold(i as u32, |c, _| if c & 1 == 1 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 }));
        let mut g = Gunzip {
            from, buffer: Vec::new(), used: 0, bits: 0, have: 0, window: vec![0; WINDOW], at: 0, block: Block::None, last: false, done: false, copy: (0, 0), total: 0, crc: !0, table,
        };
        let head: Vec<u8> = (0..10).map(|_| g.byte()).collect::<io::Result<_>>()?;
        if head[..3] != [0x1f, 0x8b, 8] {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "What came back is not the archive that was asked for."));
        }
        let flags = head[3];
        if flags & 4 != 0 {
            let n = u16::from_le_bytes([g.byte()?, g.byte()?]);
            for _ in 0..n {
                g.byte()?;
            }
        }
        for flag in [8, 16] {
            while flags & flag != 0 && g.byte()? != 0 {}
        }
        if flags & 2 != 0 {
            g.byte()?;
            g.byte()?;
        }
        Ok(g)
    }

    fn byte(&mut self) -> io::Result<u8> {
        if self.used == self.buffer.len() {
            self.buffer.resize(64 * 1024, 0);
            let n = self.from.read(&mut self.buffer)?;
            self.buffer.truncate(n);
            self.used = 0;
            if n == 0 {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "The download ended too early."));
            }
        }
        self.used += 1;
        Ok(self.buffer[self.used - 1])
    }

    fn bits(&mut self, n: u32) -> io::Result<u32> {
        while self.have < n {
            self.bits |= u32::from(self.byte()?) << self.have;
            self.have += 8;
        }
        let v = self.bits & ((1u32 << n) - 1);
        self.bits >>= n;
        self.have -= n;
        Ok(v)
    }

    fn symbol(&mut self, count: &[u16; 16], symbols: &[u16]) -> io::Result<u16> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for c in &count[1..] {
            code |= self.bits(1)? as i32;
            let c = i32::from(*c);
            if code - c < first {
                return symbols.get((index + code - first) as usize).copied().ok_or_else(|| bad("a code that stands for nothing"));
            }
            index += c;
            first = (first + c) << 1;
            code <<= 1;
        }
        Err(bad("a code that stands for nothing"))
    }

    fn start_block(&mut self) -> io::Result<()> {
        self.last = self.bits(1)? == 1;
        self.block = match self.bits(2)? {
            0 => {
                (self.bits, self.have) = (0, 0);
                let n = u16::from_le_bytes([self.byte()?, self.byte()?]);
                let not = u16::from_le_bytes([self.byte()?, self.byte()?]);
                if n != !not {
                    return Err(bad("a length that does not match"));
                }
                Block::Stored(n as usize)
            }
            1 => {
                let lengths: Vec<u8> = (0..288).map(|i| match i { 0..=143 => 8, 144..=255 => 9, 256..=279 => 7, _ => 8 }).collect();
                Block::Coded(Huffman::new(&lengths)?, Huffman::new(&[5; 30])?)
            }
            2 => {
                let (literals, distances, n) = (self.bits(5)? as usize + 257, self.bits(5)? as usize + 1, self.bits(4)? as usize + 4);
                let mut lengths = [0u8; 19];
                for i in &ORDER[..n] {
                    lengths[*i] = self.bits(3)? as u8;
                }
                let code = Huffman::new(&lengths)?;
                let mut all: Vec<u8> = Vec::with_capacity(320);
                while all.len() < literals + distances {
                    let (value, times) = match self.symbol(&code.count, &code.symbols)? {
                        s @ 0..=15 => (s as u8, 1),
                        16 => (*all.last().ok_or_else(|| bad("a repeat of nothing"))?, 3 + self.bits(2)?),
                        17 => (0, 3 + self.bits(3)?),
                        _ => (0, 11 + self.bits(7)?),
                    };
                    all.extend((0..times).map(|_| value));
                }
                if all.len() > literals + distances || literals > 286 || distances > 30 {
                    return Err(bad("a code table that is too long"));
                }
                Block::Coded(Huffman::new(&all[..literals])?, Huffman::new(&all[literals..])?)
            }
            _ => return Err(bad("an unknown kind of block")),
        };
        Ok(())
    }

    fn finish(&mut self) -> io::Result<()> {
        // What is left of the last byte means nothing; whole bytes that were taken belong to the end.
        let spare = self.have / 8;
        self.bits >>= self.have % 8;
        let mut end = [0u8; 8];
        for (i, b) in end.iter_mut().enumerate() {
            *b = if (i as u32) < spare { let v = self.bits as u8; self.bits >>= 8; v } else { self.byte()? };
        }
        let [a, b, c, d, e, f, g, h] = end;
        if u32::from_le_bytes([a, b, c, d]) != !self.crc || u32::from_le_bytes([e, f, g, h]) != self.total as u32 {
            return Err(bad("the contents are not what was packed"));
        }
        self.done = true;
        Ok(())
    }
}

impl<R: Read> Read for Gunzip<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let mut n = 0;
        while n < out.len() && !self.done {
            let byte = if self.copy.0 > 0 {
                self.copy.0 -= 1;
                self.window[(self.at + WINDOW - self.copy.1) % WINDOW]
            } else {
                match std::mem::replace(&mut self.block, Block::None) {
                    Block::None => {
                        if self.last { self.finish()? } else { self.start_block()? }
                        continue;
                    }
                    Block::Stored(0) => continue,
                    Block::Stored(left) => {
                        self.block = Block::Stored(left - 1);
                        self.byte()?
                    }
                    Block::Coded(literals, distances) => match self.symbol(&literals.count, &literals.symbols)? {
                        s @ 0..=255 => {
                            self.block = Block::Coded(literals, distances);
                            s as u8
                        }
                        256 => continue,
                        s => {
                            let (base, more) = *LENGTH.get(s as usize - 257).ok_or_else(|| bad("an unknown length"))?;
                            let length = base as usize + self.bits(u32::from(more))? as usize;
                            let d = self.symbol(&distances.count, &distances.symbols)?;
                            let (base, more) = *DISTANCE.get(d as usize).ok_or_else(|| bad("an unknown distance"))?;
                            let distance = base as usize + self.bits(u32::from(more))? as usize;
                            if distance as u64 > self.total {
                                return Err(bad("a copy from before the beginning"));
                            }
                            self.copy = (length, distance);
                            self.block = Block::Coded(literals, distances);
                            continue;
                        }
                    },
                }
            };
            self.window[self.at] = byte;
            self.at = (self.at + 1) % WINDOW;
            self.total += 1;
            self.crc = self.table[((self.crc ^ u32::from(byte)) & 255) as usize] ^ (self.crc >> 8);
            out[n] = byte;
            n += 1;
        }
        Ok(n)
    }
}

// ---- tar -------------------------------------------------------------------------------------------------

/// How much an archive may hold: bytes of one file, files, bytes of all together.
pub struct Limits {
    pub file: u64,
    pub files: usize,
    pub all: u64,
}

/// Read a `.tar.gz` and hand over the files `wants` says yes to, by name. Links, devices and all else
/// that is no plain file are passed over.
pub fn unpack(from: impl Read, limits: &Limits, wants: impl Fn(&str) -> bool, mut take: impl FnMut(&str, Vec<u8>) -> io::Result<()>) -> io::Result<()> {
    let mut from = Gunzip::new(from)?;
    let (mut all, mut files) = (0u64, 0usize);
    // A name that did not fit in the head of its file comes in an entry of its own before it.
    let mut long: Option<String> = None;
    loop {
        let mut head = [0u8; 512];
        from.read_exact(&mut head)?;
        if head.iter().all(|b| *b == 0) {
            // To the end, where the check of the whole stands.
            io::copy(&mut from.by_ref().take(limits.all), &mut io::sink())?;
            return Ok(());
        }
        let text = |r: std::ops::Range<usize>| String::from_utf8_lossy(head[r].split(|b| *b == 0).next().unwrap_or_default()).into_owned();
        let sum: u32 = head.iter().enumerate().map(|(i, b)| if (148..156).contains(&i) { 32 } else { u32::from(*b) }).sum();
        let octal = |r: std::ops::Range<usize>| u64::from_str_radix(text(r).trim(), 8).ok();
        if octal(148..156) != Some(u64::from(sum)) {
            return Err(bad("the head of a file does not add up"));
        }
        let size = octal(124..136).ok_or_else(|| bad("a file without a size"))?;
        all += size;
        if all > limits.all {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "The archive holds more than libraries can be."));
        }
        let kind = head[156];
        let mut name = text(0..100);
        if &head[257..262] == b"ustar" && !text(345..500).is_empty() {
            name = format!("{}/{name}", text(345..500));
        }
        let plain = matches!(kind, b'0' | 0);
        let name = if plain { long.take().unwrap_or(name) } else { name };
        let about_next = matches!(kind, b'x' | b'L') && size <= 64 * 1024;
        let wanted = plain && wants(&name);
        if wanted && size > limits.file {
            return Err(io::Error::new(io::ErrorKind::InvalidData, format!("{name} is too large.")));
        }
        let padded = size.div_ceil(512) * 512;
        if wanted || about_next {
            let mut data = vec![0; size as usize];
            from.read_exact(&mut data)?;
            io::copy(&mut from.by_ref().take(padded - size), &mut io::sink())?;
            match kind {
                b'L' => long = Some(String::from_utf8_lossy(&data).trim_end_matches('\0').to_string()),
                b'x' => long = pax_path(&data).or(long),
                _ => {
                    files += 1;
                    if files > limits.files {
                        return Err(io::Error::new(io::ErrorKind::InvalidData, "The archive holds more files than libraries have."));
                    }
                    take(&name, data)?;
                }
            }
        } else {
            io::copy(&mut from.by_ref().take(padded), &mut io::sink())?;
        }
    }
}

/// The name in an extended header: lines such as `30 path=some/long/name`.
fn pax_path(data: &[u8]) -> Option<String> {
    let mut rest = data;
    while let Some(space) = rest.iter().position(|b| *b == b' ') {
        let n: usize = std::str::from_utf8(&rest[..space]).ok()?.parse().ok()?;
        let line = rest.get(space + 1..n)?;
        if let Some(path) = line.strip_prefix(b"path=") {
            return Some(String::from_utf8_lossy(path).trim_end_matches('\n').to_string());
        }
        rest = rest.get(n..)?;
    }
    None
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A `.tar.gz` of these files, packed by the system's own program.
    pub fn packed(files: &[(&str, Vec<u8>)], level: &str) -> Vec<u8> {
        static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!("electura-archive-{}-{}", std::process::id(), COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        for (name, data) in files {
            let path = dir.join("in").join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, data).unwrap();
        }
        let top = files[0].0.split('/').next().unwrap();
        let ok = std::process::Command::new("tar").env("GZIP", level).env("COPYFILE_DISABLE", "1").arg("-czf").arg(dir.join("a.tar.gz")).arg("-C").arg(dir.join("in")).arg(top).status().unwrap().success();
        let out = std::fs::read(dir.join("a.tar.gz"));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(ok);
        out.unwrap()
    }

    fn noise(n: usize) -> Vec<u8> {
        let mut x = 1u32;
        (0..n).map(|_| { x ^= x << 13; x ^= x >> 17; x ^= x << 5; x as u8 }).collect()
    }

    const LIMITS: Limits = Limits { file: 1 << 20, files: 10, all: 1 << 24 };

    #[test]
    fn files_come_out_as_they_went_in() {
        let long = format!("top/{}/{}.txt", "folder".repeat(12), "name".repeat(20));
        let text = (0..20_000).map(|i| format!("(pad {} smd {})", i % 97, i * i % 1000)).collect::<String>().into_bytes();
        let files = [("top/a.txt", text), ("top/noise", noise(100_000)), ("top/empty.txt", Vec::new()), (long.as_str(), b"far down".to_vec()), ("top/other.bin", noise(700))];
        let gz = packed(&files, "-9");
        let mut seen = Vec::new();
        unpack(&gz[..], &LIMITS, |n| !n.ends_with(".bin"), |n, d| { seen.push((n.to_string(), d)); Ok(()) }).unwrap();
        seen.sort();
        let mut wanted: Vec<(String, Vec<u8>)> = files[..4].iter().map(|(n, d)| (n.to_string(), d.clone())).collect();
        wanted.sort();
        assert!(seen == wanted, "{:?}", seen.iter().map(|s| (&s.0, s.1.len())).collect::<Vec<_>>());
    }

    #[test]
    fn damage_and_excess_end_in_an_error() {
        let gz = packed(&[("top/a.txt", noise(3000)), ("top/b.txt", vec![7; 300_000])], "-6");
        let run = |gz: &[u8], limits: &Limits| unpack(gz, limits, |_| true, |_, _| Ok(()));
        run(&gz, &LIMITS).unwrap();
        for cut in (0..gz.len()).step_by(7) {
            assert!(run(&gz[..cut], &LIMITS).is_err(), "cut at {cut}");
        }
        // Some damage changes nothing: in a run of equal bytes a copy from one place further back is the same.
        // Which bytes those are depends on the program that packed it.
        let contents = |gz: &[u8]| {
            let mut files = Vec::new();
            unpack(gz, &LIMITS, |_| true, |n, d| { files.push((n.to_string(), d)); Ok(()) }).map(|()| files)
        };
        let whole = contents(&gz).unwrap();
        let (mut refused, mut tried) = (0, 0);
        for at in (10..gz.len()).step_by(5) {
            let mut bad = gz.clone();
            bad[at] ^= 0x55;
            tried += 1;
            match contents(&bad) {
                Ok(files) => assert!(files == whole, "damage at {at} gives other files"),
                Err(_) => refused += 1,
            }
        }
        assert!(refused * 2 > tried, "only {refused} of {tried} refused");
        assert!(run(b"<html><body>No such page", &LIMITS).unwrap_err().to_string().contains("asked for"));
        assert!(run(&gz, &Limits { file: 1000, ..LIMITS }).unwrap_err().to_string().contains("too large"));
        assert!(run(&gz, &Limits { files: 1, ..LIMITS }).unwrap_err().to_string().contains("more files"));
        assert!(run(&gz, &Limits { all: 100_000, ..LIMITS }).unwrap_err().to_string().contains("more than"));
    }
}
