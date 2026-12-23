//! Compact monochrome subset of Noto Sans SC for the shell. See assets/OFL.txt.
use pixel_platform::Canvas;

const ROWS: usize = 24;
const STRIDE: usize = 3 + ROWS * 3;
const FONT: &[u8] = include_bytes!("../assets/ui-font.bin");

fn glyph(ch: char) -> Option<&'static [u8]> {
    let code = u16::try_from(u32::from(ch)).ok()?;
    let (mut low, mut high) = (0, FONT.len() / STRIDE);
    while low < high {
        let middle = (low + high) / 2;
        let item = &FONT[middle * STRIDE..(middle + 1) * STRIDE];
        match u16::from_le_bytes([item[0], item[1]]).cmp(&code) {
            core::cmp::Ordering::Less => low = middle + 1,
            core::cmp::Ordering::Greater => high = middle,
            core::cmp::Ordering::Equal => return Some(item),
        }
    }
    None
}

fn bitmap(ch: char) -> &'static [u8] {
    glyph(ch)
        .or_else(|| glyph('?'))
        .expect("font missing fallback")
}

pub fn width(text: &str, scale: u32) -> u32 {
    text.chars().map(|ch| advance(bitmap(ch), scale)).sum()
}

fn advance(item: &[u8], scale: u32) -> u32 {
    u32::from(item[2]) * scale / 2
}

pub fn text(c: &Canvas, mut x: u32, y: u32, text: &str, scale: u32, ink: u32) {
    for ch in text.chars() {
        let item = bitmap(ch);
        for (row, bytes) in item[3..].as_chunks::<3>().0.iter().enumerate() {
            let bits = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], 0]);
            let mut start = 0;
            while start < 24 {
                let first = start + (bits >> start).trailing_zeros();
                if first >= 24 {
                    break;
                }
                let end = first + (bits >> first).trailing_ones();
                let left = first * scale / 2;
                let right = end * scale / 2;
                let top = row as u32 * scale / 2;
                let bottom = (row as u32 + 1) * scale / 2;
                c.rect(x + left, y + top, right - left, bottom - top, ink);
                start = end;
            }
        }
        x += advance(item, scale);
    }
}
