//! The container of Altium's binary files: a compound file (OLE, "structured storage"), as Microsoft
//! describes it in the open specification [MS-CFB]. It is a small file system: sectors, a table that
//! chains them, and a tree of folders ("storages") and files ("streams").
//!
//! The files come from outside and are not trusted. Every chain is followed for at most as many
//! sectors as the file has, every folder entry is visited once, and no more than
//! [`READ_FACTOR`] times the size of the file is handed out in all, so that many entries that point
//! at the same sectors cannot multiply a small file into a large one.

use std::cell::Cell;
use std::collections::BTreeMap;

const SIGNATURE: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
/// Largest file that is read.
pub const MAX_FILE: usize = 512 << 20;
/// How many times the size of the file may be read from it.
const READ_FACTOR: usize = 4;
/// Most folder entries that are looked at. A library with thousands of footprints has some ten each.
const MAX_ENTRIES: usize = 1 << 20;
/// Deepest folder: Altium uses three.
const MAX_DEPTH: usize = 8;

const END: u32 = 0xFFFF_FFFE;
const FREE: u32 = 0xFFFF_FFFF;
const FAT_SECTOR: u32 = 0xFFFF_FFFD;
/// The first number that is not a sector.
const NO_SECTOR: u32 = 0xFFFF_FFFA;
/// Streams shorter than this are kept in the small sectors.
const MINI_CUTOFF: usize = 4096;
const MINI: usize = 64;

/// Whether these bytes start like a compound file.
pub fn is_compound(data: &[u8]) -> bool {
    data.starts_with(&SIGNATURE)
}

struct Entry {
    name: String,
    folder: bool,
    start: u32,
    size: usize,
    children: Vec<usize>,
}

/// An opened compound file.
pub struct Compound<'a> {
    data: &'a [u8],
    sector: usize,
    fat: Vec<u32>,
    mini_fat: Vec<u32>,
    mini: Vec<u8>,
    entries: Vec<Entry>,
    left: Cell<usize>,
}

/// A folder in a compound file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Folder(usize);

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    data.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn words(data: &[u8]) -> impl Iterator<Item = u32> + '_ {
    data.as_chunks().0.iter().map(|b| u32::from_le_bytes(*b))
}

impl<'a> Compound<'a> {
    pub fn open(data: &'a [u8]) -> Result<Compound<'a>, String> {
        if !is_compound(data) {
            return Err("this is not a file of Altium Designer (a compound file)".into());
        }
        if data.len() > MAX_FILE {
            return Err(format!("the file is larger than {} MB", MAX_FILE >> 20));
        }
        let cut = || "the file is cut off or damaged".to_string();
        let shift = u16_at(data, 30).ok_or_else(cut)?;
        let mini_shift = u16_at(data, 32).ok_or_else(cut)?;
        if !matches!(shift, 9 | 12) || mini_shift != 6 || data.len() < 512 {
            return Err(cut());
        }
        let sector = 1usize << shift;
        let mut file = Compound {
            data,
            sector,
            fat: Vec::new(),
            mini_fat: Vec::new(),
            mini: Vec::new(),
            entries: Vec::new(),
            left: Cell::new(data.len().saturating_mul(READ_FACTOR).max(1 << 20)),
        };
        file.read_fat()?;
        file.mini_fat = words(&file.chain(u32_at(data, 60).unwrap_or(END), None)?).collect();
        file.read_entries(u32_at(data, 48).unwrap_or(END))?;
        // The small sectors are themselves a stream: that of the root.
        let (start, size) = (file.entries[0].start, file.entries[0].size);
        if size > 0 {
            file.mini = file.chain(start, Some(size.min(data.len())))?;
        }
        Ok(file)
    }

    /// How many sectors there can be.
    fn count(&self) -> usize {
        self.data.len() / self.sector
    }

    /// A sector; the last one of a file may be short.
    fn sector(&self, n: u32) -> Option<&'a [u8]> {
        let from = (n as usize).checked_add(1)?.checked_mul(self.sector)?;
        if n >= NO_SECTOR || from >= self.data.len() {
            return None;
        }
        Some(&self.data[from..self.data.len().min(from + self.sector)])
    }

    /// The table that says which sector follows which. The first 109 of its own sectors stand in the
    /// header, the others in a chain of their own.
    fn read_fat(&mut self) -> Result<(), String> {
        let mut list: Vec<u32> = words(&self.data[76..512]).collect();
        let mut next = u32_at(self.data, 68).unwrap_or(END);
        let mut seen = 0;
        while next < NO_SECTOR {
            seen += 1;
            let part = self.sector(next).filter(|_| seen <= self.count()).ok_or("the table of sectors is damaged")?;
            let mut all: Vec<u32> = words(part).collect();
            next = all.pop().unwrap_or(END);
            list.extend(all);
        }
        list.retain(|s| *s < NO_SECTOR);
        if list.len() > self.count() {
            return Err("the table of sectors is damaged".into());
        }
        for s in list {
            let part = self.sector(s).ok_or("the file is cut off: its table of sectors is missing")?;
            self.fat.extend(words(part));
        }
        Ok(())
    }

    fn spend(&self, n: usize) -> Result<(), String> {
        let left = self.left.get().checked_sub(n).ok_or("the file refers to the same data over and over")?;
        self.left.set(left);
        Ok(())
    }

    /// Follow a chain of sectors, up to `size` bytes when that is known.
    fn chain(&self, start: u32, size: Option<usize>) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        let (mut at, mut steps) = (start, 0);
        while at < NO_SECTOR && size.is_none_or(|s| out.len() < s) {
            steps += 1;
            if steps > self.count() + 1 {
                return Err("a chain of sectors in the file runs in a circle".into());
            }
            let part = self.sector(at).ok_or("the file is cut off")?;
            self.spend(part.len())?;
            out.extend_from_slice(part);
            at = self.fat.get(at as usize).copied().unwrap_or(END);
        }
        match size {
            Some(s) if out.len() < s => return Err("the file is cut off".into()),
            Some(s) => out.truncate(s),
            None => {}
        }
        Ok(out)
    }

    fn mini_chain(&self, start: u32, size: usize) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        let (mut at, mut steps) = (start, 0);
        while at < NO_SECTOR && out.len() < size {
            steps += 1;
            if steps > self.mini.len() / MINI + 1 {
                return Err("a chain of sectors in the file runs in a circle".into());
            }
            let from = at as usize * MINI;
            let part = self.mini.get(from..self.mini.len().min(from + MINI)).filter(|p| !p.is_empty()).ok_or("the file is cut off")?;
            self.spend(part.len())?;
            out.extend_from_slice(part);
            at = self.mini_fat.get(at as usize).copied().unwrap_or(END);
        }
        if out.len() < size {
            return Err("the file is cut off".into());
        }
        out.truncate(size);
        Ok(out)
    }

    fn read_entries(&mut self, start: u32) -> Result<(), String> {
        let table = self.chain(start, None)?;
        // (left, right, first child) of every entry.
        let mut links: Vec<[u32; 3]> = Vec::new();
        for raw in table.as_chunks::<128>().0.iter().take(MAX_ENTRIES) {
            let length = usize::from(u16_at(raw, 64).unwrap_or(0)).min(64);
            let units: Vec<u16> = raw[..length].as_chunks().0.iter().map(|b| u16::from_le_bytes(*b)).take_while(|u| *u != 0).collect();
            let kind = raw[66];
            links.push([u32_at(raw, 68).unwrap_or(FREE), u32_at(raw, 72).unwrap_or(FREE), if kind == 2 { FREE } else { u32_at(raw, 76).unwrap_or(FREE) }]);
            self.entries.push(Entry {
                name: String::from_utf16_lossy(&units),
                folder: kind != 2,
                start: u32_at(raw, 116).unwrap_or(END),
                size: u32_at(raw, 120).unwrap_or(0) as usize,
                children: Vec::new(),
            });
        }
        if self.entries.is_empty() {
            return Err("the file is cut off: it has no table of contents".into());
        }
        // Every entry is taken once, so that a tree that loops back ends.
        let mut taken = vec![false; links.len()];
        taken[0] = true;
        let mut folders = vec![(0usize, 0usize)];
        while let Some((folder, depth)) = folders.pop() {
            let mut stack = vec![links[folder][2]];
            let mut found = Vec::new();
            while let Some(i) = stack.pop() {
                let i = i as usize;
                if i >= links.len() || taken[i] {
                    continue;
                }
                taken[i] = true;
                found.push(i);
                stack.extend([links[i][0], links[i][1]]);
                if self.entries[i].folder && depth + 1 < MAX_DEPTH {
                    folders.push((i, depth + 1));
                }
            }
            // As they are in the file, which is the order Altium wrote them in.
            found.sort_unstable();
            self.entries[folder].children = found;
        }
        Ok(())
    }

    pub fn root(&self) -> Folder {
        Folder(0)
    }

    fn child(&self, folder: Folder, name: &str, is_folder: bool) -> Option<usize> {
        self.entries[folder.0].children.iter().copied().find(|i| {
            let e = &self.entries[*i];
            e.folder == is_folder && (e.name == name || e.name.to_lowercase() == name.to_lowercase())
        })
    }

    /// A folder in a folder, whatever the case of its name.
    pub fn folder(&self, parent: Folder, name: &str) -> Option<Folder> {
        self.child(parent, name, true).map(Folder)
    }

    /// The folders in a folder, by name.
    pub fn folders(&self, parent: Folder) -> impl Iterator<Item = (&str, Folder)> {
        self.entries[parent.0].children.iter().filter(|i| self.entries[**i].folder).map(|i| (self.entries[*i].name.as_str(), Folder(*i)))
    }

    /// The contents of a stream, `None` when there is none of that name.
    pub fn stream(&self, parent: Folder, name: &str) -> Option<Result<Vec<u8>, String>> {
        let e = &self.entries[self.child(parent, name, false)?];
        // A size the file cannot have is a sign of damage, not a reason to look for that many bytes.
        if e.size > self.data.len() {
            return Some(Err(format!("'{name}' is said to be larger than the file it is in")));
        }
        let read = if e.size == 0 {
            Ok(Vec::new())
        } else if e.size < MINI_CUTOFF {
            self.mini_chain(e.start, e.size)
        } else {
            self.chain(e.start, Some(e.size))
        };
        Some(read.map_err(|why| format!("'{name}': {why}")))
    }

    /// `Data` in the folder `name` at the top: how a board keeps its lists.
    pub fn data_of(&self, name: &str) -> Option<Result<Vec<u8>, String>> {
        self.stream(self.folder(self.root(), name)?, "Data")
    }
}

// --- Writing ---------------------------------------------------------------------------------------

/// A compound file to write: streams by their path (`["Board6", "Data"]`).
#[derive(Default)]
pub struct Builder {
    root: Node,
}

#[derive(Default)]
struct Node {
    folders: BTreeMap<Key, Node>,
    streams: BTreeMap<Key, Vec<u8>>,
}

/// Names in the order the specification sorts them: short ones first, then by capital letters.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Key(usize, Vec<u16>, String);

impl Key {
    /// At most 31 characters, and none of the four that are not allowed.
    fn new(name: &str) -> Key {
        let clean: String = name.chars().map(|c| if matches!(c, '/' | '\\' | ':' | '!') { '_' } else { c }).collect();
        let mut units: Vec<u16> = clean.encode_utf16().take(31).collect();
        if units.last().is_some_and(|u| (0xD800..0xDC00).contains(u)) {
            units.pop();
        }
        let name = String::from_utf16_lossy(&units);
        Key(units.len(), name.to_uppercase().encode_utf16().collect(), name)
    }
}

struct Out {
    name: String,
    kind: u8,
    links: [u32; 3],
    red: bool,
    start: u32,
    data: Vec<u8>,
}

impl Builder {
    pub fn add(&mut self, path: &[&str], data: Vec<u8>) {
        let Some((name, folders)) = path.split_last() else { return };
        self.at(folders).streams.insert(Key::new(name), data);
    }

    fn at(&mut self, folders: &[&str]) -> &mut Node {
        folders.iter().fold(&mut self.root, |node, name| node.folders.entry(Key::new(name)).or_default())
    }

    pub fn finish(self) -> Vec<u8> {
        const S: usize = 512;
        let mut entries = vec![Out { name: "Root Entry".into(), kind: 5, links: [FREE; 3], red: false, start: END, data: Vec::new() }];
        list(self.root, 0, &mut entries);
        // The small streams go into one stream of 64-byte pieces.
        let (mut mini, mut mini_fat): (Vec<u8>, Vec<u32>) = Default::default();
        let mut sectors: Vec<u8> = Vec::new();
        let mut fat: Vec<u32> = Vec::new();
        let mut put = |data: &[u8], fat: &mut Vec<u32>| -> u32 {
            if data.is_empty() {
                return END;
            }
            let first = fat.len() as u32;
            let n = data.len().div_ceil(S);
            sectors.extend_from_slice(data);
            sectors.resize((first as usize + n) * S, 0);
            fat.extend((1..n as u32).map(|i| first + i));
            fat.push(END);
            first
        };
        let sizes: Vec<u32> = entries.iter().map(|e| e.data.len() as u32).collect();
        for e in entries.iter_mut().filter(|e| e.kind == 2 && !e.data.is_empty()) {
            if e.data.len() >= MINI_CUTOFF {
                e.start = put(&e.data, &mut fat);
            } else {
                e.start = mini_fat.len() as u32;
                let n = e.data.len().div_ceil(MINI) as u32;
                mini_fat.extend((1..n).map(|i| e.start + i));
                mini_fat.push(END);
                mini.extend_from_slice(&e.data);
                mini.resize(mini_fat.len() * MINI, 0);
            }
        }
        entries[0].start = put(&mini, &mut fat);
        let mini_fat_start = put(&padded(&mini_fat), &mut fat);
        let mini_fat_sectors = (mini_fat.len() * 4).div_ceil(S) as u32;
        let mut table = Vec::new();
        for (i, e) in entries.iter().enumerate() {
            let size = if i == 0 { mini.len() as u32 } else { sizes[i] };
            table.extend(entry(e, size));
        }
        while !table.len().is_multiple_of(S) {
            table.extend(entry(&Out { name: String::new(), kind: 0, links: [FREE; 3], red: false, start: 0, data: Vec::new() }, 0));
        }
        let table_start = put(&table, &mut fat);
        // The table of sectors has to count its own sectors, and those of its list.
        let content = fat.len();
        let (mut n_fat, mut n_list) = (0usize, 0usize);
        loop {
            let need = (content + n_fat + n_list).div_ceil(S / 4);
            let list = need.saturating_sub(109).div_ceil(S / 4 - 1);
            if (need, list) == (n_fat, n_list) {
                break;
            }
            (n_fat, n_list) = (need, list);
        }
        let of_fat: Vec<u32> = (0..n_fat).map(|i| (content + i) as u32).collect();
        fat.extend(std::iter::repeat_n(FAT_SECTOR, n_fat));
        fat.extend(std::iter::repeat_n(0xFFFF_FFFC, n_list));
        sectors.extend(padded(&fat));
        let first_list = (content + n_fat) as u32;
        for (i, part) in of_fat.get(109..).unwrap_or_default().chunks(S / 4 - 1).enumerate() {
            let mut words = part.to_vec();
            words.resize(S / 4 - 1, FREE);
            words.push(if i + 1 < n_list { first_list + i as u32 + 1 } else { END });
            sectors.extend(words.iter().flat_map(|w| w.to_le_bytes()));
        }

        let mut out = Vec::with_capacity(S + sectors.len());
        out.extend(SIGNATURE);
        out.extend([0; 16]);
        for v in [0x3Eu16, 3, 0xFFFE, 9, 6, 0, 0, 0] {
            out.extend(v.to_le_bytes());
        }
        for v in [0, n_fat as u32, table_start, 0, MINI_CUTOFF as u32, mini_fat_start, mini_fat_sectors, if n_list > 0 { first_list } else { END }, n_list as u32] {
            out.extend(v.to_le_bytes());
        }
        for i in 0..109 {
            out.extend(of_fat.get(i).copied().unwrap_or(FREE).to_le_bytes());
        }
        out.extend(sectors);
        out
    }
}

/// Numbers as whole sectors, filled up with "free".
fn padded(words: &[u32]) -> Vec<u8> {
    let mut words = words.to_vec();
    words.resize(words.len().next_multiple_of(128), FREE);
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

fn entry(e: &Out, size: u32) -> Vec<u8> {
    let mut out: Vec<u8> = e.name.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let length = if e.name.is_empty() { 0 } else { out.len() as u16 + 2 };
    out.resize(64, 0);
    out.extend(length.to_le_bytes());
    out.extend([e.kind, u8::from(!e.red)]);
    out.extend(e.links.iter().flat_map(|l| l.to_le_bytes()));
    out.resize(116, 0);
    out.extend(e.start.to_le_bytes());
    out.extend(size.to_le_bytes());
    out.extend([0; 4]);
    out
}

/// Put the contents of a folder in the list of entries and hang them under it as a balanced tree.
fn list(node: Node, at: usize, entries: &mut Vec<Out>) {
    let mut all: Vec<(Key, Result<Node, Vec<u8>>)> = node.folders.into_iter().map(|(k, n)| (k, Ok(n))).collect();
    all.extend(node.streams.into_iter().map(|(k, d)| (k, Err(d))));
    all.sort_by(|a, b| a.0.cmp(&b.0));
    let first = entries.len();
    let mut inner = Vec::new();
    for (i, (key, what)) in all.into_iter().enumerate() {
        let (kind, data) = match what {
            Ok(folder) => {
                inner.push((folder, first + i));
                (1, Vec::new())
            }
            Err(data) => (2, data),
        };
        entries.push(Out { name: key.2, kind, links: [FREE; 3], red: false, start: if kind == 1 { 0 } else { END }, data });
    }
    let n = entries.len() - first;
    // The entries of the last row are red when the row is not full: then every way down has as many
    // black ones.
    let full = (n + 1).ilog2();
    entries[at].links[2] = tree(entries, first, n, 0, full);
    for (folder, at) in inner {
        list(folder, at, entries);
    }
}

fn tree(entries: &mut [Out], first: usize, n: usize, depth: u32, full: u32) -> u32 {
    if n == 0 {
        return FREE;
    }
    let half = n / 2;
    let left = tree(entries, first, half, depth + 1, full);
    let right = tree(entries, first + half + 1, n - half - 1, depth + 1, full);
    let e = &mut entries[first + half];
    (e.links[0], e.links[1], e.red) = (left, right, depth >= full);
    (first + half) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        let mut b = Builder::default();
        b.add(&["FileHeader"], b"hello".to_vec());
        b.add(&["Board6", "Data"], (0..70_000u32).map(|i| i as u8).collect());
        b.add(&["Board6", "Header"], vec![1, 0, 0, 0]);
        b.add(&["Empty", "Data"], Vec::new());
        for i in 0..40 {
            b.add(&[&format!("Part {i}"), "Data"], vec![i; 100 * i as usize]);
        }
        b.finish()
    }

    fn open(bytes: &[u8]) -> Compound<'_> {
        Compound::open(bytes).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn what_is_written_is_read_back() {
        let bytes = sample();
        let c = open(&bytes);
        assert_eq!(c.stream(c.root(), "FileHeader").unwrap().unwrap(), b"hello");
        assert_eq!(c.data_of("board6").unwrap().unwrap().len(), 70_000);
        assert_eq!(c.data_of("Empty").unwrap().unwrap(), Vec::<u8>::new());
        for i in 0..40u8 {
            assert_eq!(c.data_of(&format!("Part {i}")).unwrap().unwrap(), vec![i; 100 * i as usize]);
        }
        assert!(c.data_of("nothing").is_none());
        assert_eq!(c.folders(c.root()).count(), 42);
    }

    #[test]
    fn a_large_file_needs_the_second_list() {
        let mut b = Builder::default();
        let big: Vec<u8> = (0..9_000_000u32).map(|i| (i / 7) as u8).collect();
        b.add(&["Big", "Data"], big.clone());
        let bytes = b.finish();
        let c = open(&bytes);
        assert!(c.data_of("Big").unwrap().unwrap() == big);
    }

    #[test]
    fn loops_and_wild_sizes_end() {
        let bytes = sample();
        // Every sector follows itself: a stream ends at its size, the table of contents never.
        let fat = u32_at(&bytes, 76).unwrap() as usize;
        let mut looped = bytes.clone();
        for i in 0..128 {
            let at = (fat + 1) * 512 + i * 4;
            looped[at..at + 4].copy_from_slice(&(i as u32).to_le_bytes());
        }
        assert!(open(&looped).data_of("Board6").unwrap().is_ok_and(|d| d.len() == 70_000));
        looped[68..72].copy_from_slice(&0u32.to_le_bytes());
        assert!(Compound::open(&looped).is_err_and(|e| e.contains("damaged")));
        let mut looped = bytes.clone();
        let table = u32_at(&bytes, 48).unwrap();
        let at = (u32_at(&bytes, 76 + 4 * (table / 128) as usize).unwrap() as usize + 1) * 512 + 4 * (table % 128) as usize;
        looped[at..at + 4].copy_from_slice(&table.to_le_bytes());
        assert!(Compound::open(&looped).is_err_and(|e| e.contains("circle")));
        // Entries that are their own neighbours, and larger than the file.
        let table = (u32_at(&bytes, 48).unwrap() as usize + 1) * 512;
        let mut wild = bytes.clone();
        for i in 1..4 {
            let at = table + 128 * i;
            wild[at + 68..at + 72].copy_from_slice(&(i as u32).to_le_bytes());
            wild[at + 120..at + 124].copy_from_slice(&0x7FFF_FFFFu32.to_le_bytes());
        }
        let c = open(&wild);
        for (_, f) in c.folders(c.root()) {
            let _ = c.stream(f, "Data");
        }
    }
}
