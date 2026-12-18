#![no_std]
//! Stable C-layout interface shared by the kernel and native applications.
pub const ABI_VERSION: u32 = 1;
pub const APP_BASE: u64 = 0x0200_0000;
pub const APP_SIZE: usize = 2 * 1024 * 1024;
pub const NONE: u32 = 0;
pub const UP: u32 = 1;
pub const DOWN: u32 = 2;
pub const LEFT: u32 = 3;
pub const RIGHT: u32 = 4;
pub const ENTER: u32 = 5;
pub const ESC: u32 = 6;
pub const SPACE: u32 = 7;
pub const RESTART: u32 = 8;

// Host-side tests on ARM use C ABI; executable x86_64 artifacts always use SysV.
#[cfg(target_arch = "x86_64")]
pub type RectFn = extern "sysv64" fn(u32, u32, u32, u32, u32);
#[cfg(not(target_arch = "x86_64"))]
pub type RectFn = extern "C" fn(u32, u32, u32, u32, u32);
#[cfg(target_arch = "x86_64")]
pub type KeyFn = extern "sysv64" fn() -> u32;
#[cfg(not(target_arch = "x86_64"))]
pub type KeyFn = extern "C" fn() -> u32;
#[cfg(target_arch = "x86_64")]
pub type MillisFn = extern "sysv64" fn() -> u64;
#[cfg(not(target_arch = "x86_64"))]
pub type MillisFn = extern "C" fn() -> u64;
#[cfg(target_arch = "x86_64")]
pub type SleepFn = extern "sysv64" fn(u32);
#[cfg(not(target_arch = "x86_64"))]
pub type SleepFn = extern "C" fn(u32);

#[repr(C)]
pub struct Api {
    pub version: u32,
    pub width: u32,
    pub height: u32,
    pub rect: RectFn,
    pub key: KeyFn,
    pub millis: MillisFn,
    pub sleep: SleepFn,
}

pub const BG: u32 = 0x0b1020;
pub const PANEL: u32 = 0x141e35;
pub const TEXT: u32 = 0xe7efff;
pub const MUTED: u32 = 0x8c9fbe;
pub const GREEN: u32 = 0x63e6be;
pub const BLUE: u32 = 0x78a9ff;
pub const RED: u32 = 0xff7c91;

pub struct Canvas<'a>(pub &'a Api);
impl Canvas<'_> {
    pub fn rect(&self, x: u32, y: u32, w: u32, h: u32, c: u32) {
        (self.0.rect)(x, y, w, h, c);
    }
    pub fn clear(&self) {
        self.rect(0, 0, self.0.width, self.0.height, BG);
    }
    pub fn text(&self, x: u32, y: u32, s: &str, scale: u32, c: u32) {
        let mut px = x;
        for b in s.bytes() {
            let rows = glyph(b.to_ascii_uppercase());
            for (dy, row) in rows.iter().enumerate() {
                for dx in 0..5 {
                    if row & (1 << (4 - dx)) != 0 {
                        self.rect(px + dx * scale, y + dy as u32 * scale, scale, scale, c);
                    }
                }
            }
            px += 6 * scale;
        }
    }
    pub fn number(&self, x: u32, y: u32, mut n: u32, scale: u32, c: u32) {
        let mut buf = [b'0'; 10];
        let mut start = 9;
        loop {
            buf[start] = b'0' + (n % 10) as u8;
            n /= 10;
            if n == 0 {
                break;
            }
            start -= 1;
        }
        // SAFETY: every byte is an ASCII digit.
        self.text(
            x,
            y,
            unsafe { core::str::from_utf8_unchecked(&buf[start..]) },
            scale,
            c,
        );
    }
    pub fn header(&self, title: &str, sub: &str) {
        self.clear();
        self.rect(0, 0, self.0.width, 5, GREEN);
        self.text(40, 32, "PIXEL / OS", 2, GREEN);
        self.text(40, 79, title, 4, TEXT);
        self.text(40, 122, sub, 2, MUTED);
    }
}

fn glyph(b: u8) -> [u8; 7] {
    match b {
        b'A' => [14, 17, 17, 31, 17, 17, 17],
        b'B' => [30, 17, 17, 30, 17, 17, 30],
        b'C' => [14, 17, 16, 16, 16, 17, 14],
        b'D' => [30, 17, 17, 17, 17, 17, 30],
        b'E' => [31, 16, 16, 30, 16, 16, 31],
        b'F' => [31, 16, 16, 30, 16, 16, 16],
        b'G' => [14, 17, 16, 23, 17, 17, 15],
        b'H' => [17, 17, 17, 31, 17, 17, 17],
        b'I' => [31, 4, 4, 4, 4, 4, 31],
        b'J' => [7, 2, 2, 2, 18, 18, 12],
        b'K' => [17, 18, 20, 24, 20, 18, 17],
        b'L' => [16, 16, 16, 16, 16, 16, 31],
        b'M' => [17, 27, 21, 21, 17, 17, 17],
        b'N' => [17, 25, 21, 19, 17, 17, 17],
        b'O' => [14, 17, 17, 17, 17, 17, 14],
        b'P' => [30, 17, 17, 30, 16, 16, 16],
        b'Q' => [14, 17, 17, 17, 21, 18, 13],
        b'R' => [30, 17, 17, 30, 20, 18, 17],
        b'S' => [15, 16, 16, 14, 1, 1, 30],
        b'T' => [31, 4, 4, 4, 4, 4, 4],
        b'U' => [17, 17, 17, 17, 17, 17, 14],
        b'V' => [17, 17, 17, 17, 17, 10, 4],
        b'W' => [17, 17, 17, 21, 21, 21, 10],
        b'X' => [17, 17, 10, 4, 10, 17, 17],
        b'Y' => [17, 17, 10, 4, 4, 4, 4],
        b'Z' => [31, 1, 2, 4, 8, 16, 31],
        b'0' => [14, 17, 19, 21, 25, 17, 14],
        b'1' => [4, 12, 4, 4, 4, 4, 14],
        b'2' => [14, 17, 1, 2, 4, 8, 31],
        b'3' => [30, 1, 1, 14, 1, 1, 30],
        b'4' => [2, 6, 10, 18, 31, 2, 2],
        b'5' => [31, 16, 16, 30, 1, 1, 30],
        b'6' => [14, 16, 16, 30, 17, 17, 14],
        b'7' => [31, 1, 2, 4, 8, 8, 8],
        b'8' => [14, 17, 17, 14, 17, 17, 14],
        b'9' => [14, 17, 17, 15, 1, 1, 14],
        b'/' => [1, 2, 2, 4, 8, 8, 16],
        b'-' => [0, 0, 0, 31, 0, 0, 0],
        b'.' => [0, 0, 0, 0, 0, 12, 12],
        b':' => [0, 12, 12, 0, 12, 12, 0],
        b'!' => [4, 4, 4, 4, 4, 0, 4],
        b'>' => [16, 8, 4, 2, 4, 8, 16],
        b'[' => [14, 8, 8, 8, 8, 8, 14],
        b']' => [14, 2, 2, 2, 2, 2, 14],
        _ => [0; 7],
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum ElfError {
    Header,
    Segment,
    Entry,
    Overlap,
}
#[derive(Clone, Copy, Debug)]
pub struct Segment {
    pub offset: usize,
    pub address: usize,
    pub file_size: usize,
    pub memory_size: usize,
}
pub struct Elf<'a> {
    bytes: &'a [u8],
    count: usize,
    table: usize,
    pub entry: usize,
}
fn u16at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes(b[i..i + 2].try_into().unwrap())
}
fn u32at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(b[i..i + 4].try_into().unwrap())
}
fn u64at(b: &[u8], i: usize) -> u64 {
    u64::from_le_bytes(b[i..i + 8].try_into().unwrap())
}
impl<'a> Elf<'a> {
    pub fn parse(b: &'a [u8]) -> Result<Self, ElfError> {
        if b.len() < 64
            || &b[..7] != b"\x7fELF\x02\x01\x01"
            || u16at(b, 16) != 2
            || u16at(b, 18) != 62
            || u32at(b, 20) != 1
            || u16at(b, 52) != 64
            || u16at(b, 54) != 56
        {
            return Err(ElfError::Header);
        }
        let table = usize::try_from(u64at(b, 32)).map_err(|_| ElfError::Header)?;
        let count = u16at(b, 56) as usize;
        if count == 0
            || count > 32
            || table
                .checked_add(count * 56)
                .is_none_or(|end| end > b.len())
        {
            return Err(ElfError::Header);
        }
        let elf = Self {
            bytes: b,
            count,
            table,
            entry: u64at(b, 24) as usize,
        };
        let mut executable = false;
        for i in 0..count {
            if let Some(s) = elf.segment(i) {
                if s.file_size > s.memory_size
                    || s.offset
                        .checked_add(s.file_size)
                        .is_none_or(|end| end > b.len())
                    || s.address < (APP_BASE as usize)
                    || s.address
                        .checked_add(s.memory_size)
                        .is_none_or(|end| end > APP_BASE as usize + APP_SIZE)
                {
                    return Err(ElfError::Segment);
                }
                let flags = u32at(b, table + i * 56 + 4);
                if flags & 1 != 0 && elf.entry >= s.address && elf.entry < s.address + s.memory_size
                {
                    executable = true
                }
                for j in 0..i {
                    if let Some(p) = elf.segment(j)
                        && s.memory_size > 0
                        && p.memory_size > 0
                        && s.address < p.address + p.memory_size
                        && p.address < s.address + s.memory_size
                    {
                        return Err(ElfError::Overlap);
                    }
                }
            }
        }
        if !executable {
            return Err(ElfError::Entry);
        }
        Ok(elf)
    }
    pub fn segment(&self, i: usize) -> Option<Segment> {
        if i >= self.count {
            return None;
        }
        let p = self.table + i * 56;
        if u32at(self.bytes, p) != 1 {
            return None;
        }
        Some(Segment {
            offset: u64at(self.bytes, p + 8) as usize,
            address: u64at(self.bytes, p + 16) as usize,
            file_size: u64at(self.bytes, p + 32) as usize,
            memory_size: u64at(self.bytes, p + 40) as usize,
        })
    }
    pub fn segments(&self) -> impl Iterator<Item = Segment> + '_ {
        (0..self.count).filter_map(|i| self.segment(i))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn image() -> [u8; 128] {
        let mut b = [0; 128];
        b[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
        b[16..18].copy_from_slice(&2u16.to_le_bytes());
        b[18..20].copy_from_slice(&62u16.to_le_bytes());
        b[20] = 1;
        b[24..32].copy_from_slice(&APP_BASE.to_le_bytes());
        b[32] = 64;
        b[52] = 64;
        b[54] = 56;
        b[56] = 1;
        b[64] = 1;
        b[68] = 5;
        b[72] = 120;
        b[80..88].copy_from_slice(&APP_BASE.to_le_bytes());
        b[96] = 8;
        b[104] = 16;
        b
    }
    #[test]
    fn valid_image() {
        assert_eq!(Elf::parse(&image()).unwrap().entry, APP_BASE as usize);
    }
    #[test]
    fn truncated_header() {
        assert!(Elf::parse(&[0; 10]).is_err());
    }
    #[test]
    fn outside_reserved_memory() {
        let mut b = image();
        b[80..88].copy_from_slice(&0u64.to_le_bytes());
        assert!(matches!(Elf::parse(&b), Err(ElfError::Segment)));
    }
    #[test]
    fn file_larger_than_memory() {
        let mut b = image();
        b[104] = 1;
        assert!(matches!(Elf::parse(&b), Err(ElfError::Segment)));
    }
    #[test]
    fn non_executable_entry() {
        let mut b = image();
        b[68] = 4;
        assert!(matches!(Elf::parse(&b), Err(ElfError::Entry)));
    }
    #[test]
    fn truncated_segment() {
        let mut b = image();
        b[72] = 127;
        assert!(matches!(Elf::parse(&b), Err(ElfError::Segment)));
    }
    #[test]
    fn overflowing_table() {
        let mut b = image();
        b[32..40].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(Elf::parse(&b).is_err());
    }
    #[test]
    fn malformed_inputs_never_panic() {
        let mut b = [0u8; 256];
        let mut seed = 42u32;
        for _ in 0..2000 {
            for v in &mut b {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                *v = (seed >> 24) as u8;
            }
            let _ = Elf::parse(&b);
        }
    }
}
