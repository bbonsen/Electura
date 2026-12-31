//! Unpacking what is packed with zlib (RFC 1950 and 1951): the fractions and the wide texts of the
//! pins of a library. Written from the two RFCs; the size of the result is limited.

struct Bits<'a> {
    data: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn take(&mut self, n: usize) -> Option<usize> {
        let mut v = 0;
        for i in 0..n {
            let byte = self.data.get(self.at / 8)?;
            v |= usize::from(byte >> (self.at % 8) & 1) << i;
            self.at += 1;
        }
        Some(v)
    }
}

/// A code as counts per length and the symbols in order.
struct Code {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl Code {
    fn new(lengths: &[u8]) -> Code {
        let mut counts = [0u16; 16];
        lengths.iter().for_each(|l| counts[usize::from(*l)] += 1);
        counts[0] = 0;
        let mut symbols: Vec<u16> = (0..lengths.len() as u16).filter(|s| lengths[usize::from(*s)] > 0).collect();
        symbols.sort_by_key(|s| lengths[usize::from(*s)]);
        Code { counts, symbols }
    }

    fn read(&self, bits: &mut Bits) -> Option<usize> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for n in &self.counts[1..] {
            code |= bits.take(1)? as i32;
            let n = i32::from(*n);
            if code - first < n {
                return self.symbols.get((index + code - first) as usize).map(|s| usize::from(*s));
            }
            index += n;
            first = (first + n) << 1;
            code <<= 1;
        }
        None
    }
}

/// Unpack at most `limit` bytes. `None`: this is not zlib, it is damaged, or it is larger.
pub fn unpack(data: &[u8], limit: usize) -> Option<Vec<u8>> {
    if data.len() < 2 || data[0] & 15 != 8 || !(usize::from(data[0]) * 256 + usize::from(data[1])).is_multiple_of(31) || data[1] & 32 != 0 {
        return None;
    }
    let mut bits = Bits { data: &data[2..], at: 0 };
    let mut out: Vec<u8> = Vec::new();
    loop {
        let last = bits.take(1)? == 1;
        match bits.take(2)? {
            0 => {
                bits.at = bits.at.next_multiple_of(8);
                let n = bits.take(16)?;
                bits.take(16)?;
                let from = bits.at / 8;
                let part = bits.data.get(from..from + n)?;
                if out.len() + n > limit {
                    return None;
                }
                out.extend_from_slice(part);
                bits.at += n * 8;
            }
            1 => {
                let lengths: Vec<u8> = (0..288).map(|i| if i < 144 { 8 } else if i < 256 { 9 } else if i < 280 { 7 } else { 8 }).collect();
                block(&mut bits, &Code::new(&lengths), &Code::new(&[5; 30]), &mut out, limit)?;
            }
            2 => {
                let (n_text, n_back, n_code) = (bits.take(5)? + 257, bits.take(5)? + 1, bits.take(4)? + 4);
                let mut lengths = [0u8; 19];
                for i in [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15].into_iter().take(n_code) {
                    lengths[i] = bits.take(3)? as u8;
                }
                let code = Code::new(&lengths);
                let mut all: Vec<u8> = Vec::new();
                while all.len() < n_text + n_back {
                    let (value, times) = match code.read(&mut bits)? {
                        16 => (*all.last()?, bits.take(2)? + 3),
                        17 => (0, bits.take(3)? + 3),
                        18 => (0, bits.take(7)? + 11),
                        n => (n as u8, 1),
                    };
                    all.extend(std::iter::repeat_n(value, times));
                }
                block(&mut bits, &Code::new(&all[..n_text]), &Code::new(all.get(n_text..n_text + n_back)?), &mut out, limit)?;
            }
            _ => return None,
        }
        if last {
            return Some(out);
        }
    }
}

fn block(bits: &mut Bits, text: &Code, back: &Code, out: &mut Vec<u8>, limit: usize) -> Option<()> {
    const LENGTH: [(usize, usize); 29] = [
        (3, 0), (4, 0), (5, 0), (6, 0), (7, 0), (8, 0), (9, 0), (10, 0), (11, 1), (13, 1), (15, 1), (17, 1), (19, 2), (23, 2), (27, 2), (31, 2),
        (35, 3), (43, 3), (51, 3), (59, 3), (67, 4), (83, 4), (99, 4), (115, 4), (131, 5), (163, 5), (195, 5), (227, 5), (258, 0),
    ];
    loop {
        match text.read(bits)? {
            n if n < 256 => out.push(n as u8),
            256 => return Some(()),
            n => {
                let (base, extra) = *LENGTH.get(n - 257)?;
                let length = base + bits.take(extra)?;
                let d = back.read(bits)?;
                let distance = match d {
                    0..=3 => d + 1,
                    4..=29 => {
                        let extra = d / 2 - 1;
                        ((2 + d % 2) << extra) + 1 + bits.take(extra)?
                    }
                    _ => return None,
                };
                let from = out.len().checked_sub(distance)?;
                (0..length).for_each(|i| out.push(out[from + i]));
            }
        }
        if out.len() > limit {
            return None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpacks_all_three_kinds_of_block() {
        // Made with Python's zlib: stored, fixed and own codes.
        let stored = [0x78, 0x01, 0x01, 0x03, 0x00, 0xfc, 0xff, 0x61, 0x62, 0x63, 0x02, 0x4d, 0x01, 0x27];
        assert_eq!(unpack(&stored, 100).unwrap(), b"abc");
        let own: Vec<u8> = (0..OWN.len() / 2).map(|i| u8::from_str_radix(&OWN[2 * i..2 * i + 2], 16).unwrap()).collect();
        assert_eq!(String::from_utf8(unpack(&own, 1000).unwrap()).unwrap(), OWN_TEXT);
        let fixed = [0x78, 0x9c, 0x4b, 0x4c, 0x4a, 0x4e, 0x44, 0x42, 0x00, 0x2c, 0x27, 0x06, 0xe4];
        assert_eq!(String::from_utf8(unpack(&fixed, 100).unwrap()).unwrap(), FIXED);
        assert_eq!(unpack(&fixed, 5), None);
        for end in 0..fixed.len() - 5 {
            assert_eq!(unpack(&fixed[..end], 100), None);
        }
    }

    const FIXED: &str = "abcabcabcabcabc";
    const OWN: &str = "78da1d90491644210803af92ab21449cf5feabceefe7c201485212f41e8ff771673cdb87a4f17636c43433c236f3d0d0d484b61a751876c0a8e4084e12bae51878d828af512a75414a5c7e8960c55e8ff6ca5033366b453326d0361696ecd42d237c2b4f790b489cb7ce32a8342fad4905d5d10bdded1ad95b97f41a5e6b4765579ccbf95ed8d8f3640fc9268f3529175625e11106711bfe6e8a7e0a07b30cf731580fba488bbcafe088b273457e63f9825b8436b559cd097e160c01108f68cee21f981e27d1d79c316446d5f457b31cdf020962bbb8e17d0d206e8f32c4627ea264fb01751e9072";
    const OWN_TEXT: &str = "e ecidpeopemgdpamneeeaeoieh dkaaae amegnea heop hlheheojan edfeejdekee n egjj p m bphemnefl eeeelcoe def mlpeapbjee  meff haeg  hm l loie eeame e e gnbpl  g nplnla  eekoeahef  fc ibeccaoaeeihidefljcffi feieejoekppdajmkngidie genahamebefoe en hee oh eame keenbejegbjccjjefn iea b g ofeee bmgldg en gpdemj pakemjafgk ekngiedm le pe hcebceff gieke ilkkdjheeepe  edkbncmeekde mc  h cilj  doidbjaeeacndbgh";
}
