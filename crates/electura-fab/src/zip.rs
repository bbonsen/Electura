//! ZIP archives without compression: a few lines instead of a dependency. Fabrication files are
//! small, and every program that opens a ZIP reads stored files.

fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |mut crc, b| {
        crc ^= u32::from(*b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
        }
        crc
    })
}

/// Date and time as DOS writes them, from `2026-12-30T12:00:00…`; 1980 without one.
fn stamp(date: Option<&str>) -> [u16; 2] {
    let part = |from: usize| date.and_then(|d| d.get(from..from + 2)?.parse::<u16>().ok()).unwrap_or(0);
    match date.and_then(|d| d.get(..4)?.parse::<u16>().ok()) {
        Some(year) if (1980..2107).contains(&year) => [(part(11) << 11) | (part(14) << 5) | (part(17) / 2), ((year - 1980) << 9) | (part(5) << 5) | part(8)],
        _ => [0, 0x21],
    }
}

/// Files by name into one archive.
pub fn write(files: &[(String, Vec<u8>)], date: Option<&str>) -> Vec<u8> {
    let [time, day] = stamp(date);
    let mut out: Vec<u8> = Vec::new();
    let mut directory: Vec<u8> = Vec::new();
    for (name, data) in files {
        let start = out.len() as u32;
        // Version 2.0, UTF-8 names, stored, time, date, checksum, sizes, length of the name.
        let mut common: Vec<u8> = Vec::new();
        for v in [20u16, 0x0800, 0, time, day] {
            common.extend(v.to_le_bytes());
        }
        for v in [crc32(data), data.len() as u32, data.len() as u32] {
            common.extend(v.to_le_bytes());
        }
        common.extend((name.len() as u16).to_le_bytes());
        common.extend([0, 0]);

        out.extend(b"PK\x03\x04");
        out.extend(&common);
        out.extend(name.as_bytes());
        out.extend(data);

        directory.extend(b"PK\x01\x02");
        directory.extend(20u16.to_le_bytes());
        directory.extend(&common);
        directory.extend([0; 10]); // no comment, first disk, no attributes
        directory.extend(start.to_le_bytes());
        directory.extend(name.as_bytes());
    }
    let start = out.len() as u32;
    out.extend(&directory);
    out.extend(b"PK\x05\x06");
    out.extend([0; 4]);
    for v in [files.len() as u16, files.len() as u16] {
        out.extend(v.to_le_bytes());
    }
    out.extend((directory.len() as u32).to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend([0, 0]);
    out
}

/// The files of an archive written by [`write`], read from its directory. An archive with
/// compressed files is an error.
pub fn read(zip: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let broken = || "this is not a complete ZIP archive".to_string();
    let int = |at: usize, n: usize| -> Result<usize, String> {
        let bytes = zip.get(at..at + n).ok_or_else(broken)?;
        Ok(bytes.iter().rev().fold(0, |v, b| (v << 8) | usize::from(*b)))
    };
    let end = zip.windows(4).rposition(|w| w == b"PK\x05\x06").ok_or_else(broken)?;
    let mut at = int(end + 16, 4)?;
    let mut out = Vec::new();
    for _ in 0..int(end + 10, 2)? {
        if zip.get(at..at + 4) != Some(b"PK\x01\x02") {
            return Err(broken());
        }
        let (method, crc, size) = (int(at + 10, 2)?, int(at + 16, 4)?, int(at + 24, 4)?);
        let (name, skip) = (int(at + 28, 2)?, int(at + 30, 2)? + int(at + 32, 2)?);
        let local = int(at + 42, 4)?;
        let text = zip.get(at + 46..at + 46 + name).ok_or_else(broken)?;
        let text = String::from_utf8_lossy(text).into_owned();
        if method != 0 {
            return Err(format!("{text} is compressed; only archives made by Electura can be read"));
        }
        let start = local + 30 + int(local + 26, 2)? + int(local + 28, 2)?;
        let data = zip.get(start..start + size).ok_or_else(broken)?.to_vec();
        if crc32(&data) as usize != crc {
            return Err(format!("{text} is damaged"));
        }
        out.push((text, data));
        at += 46 + name + skip;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_goes_in_comes_out() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926, "the check value of CRC-32");
        assert_eq!(stamp(Some("2026-12-30T13:45:10+01:00")), [(13 << 11) | (45 << 5) | 5, (46 << 9) | (12 << 5) | 30]);
        let files = vec![("a.GTL".to_string(), b"one".to_vec()), ("b.drl".to_string(), vec![]), ("c".to_string(), vec![0, 255, 7])];
        let mut zip = write(&files, None);
        assert_eq!(read(&zip).unwrap(), files);
        zip[35] ^= 1;
        assert!(read(&zip).unwrap_err().contains("damaged"));
        assert!(read(b"PK").is_err());
    }
}
