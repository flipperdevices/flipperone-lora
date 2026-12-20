//! GNU Unifont glyphs for the characters the panel's own fonts lack: other scripts, CJK,
//! symbols and emoji. Packed by scripts/pack_unifont.py; licence in
//! assets/UNIFONT-LICENSE.txt.

static DATA: &[u8] = include_bytes!("../assets/unifont.bin");

/// A glyph: 16 rows, one byte each when 8 pixels wide, two when 16.
pub struct Glyph {
    pub wide: bool,
    pub rows: &'static [u8],
    /// A combining mark: it takes no room and is drawn this many pixels left of the pen.
    pub mark: Option<i32>,
}

impl Glyph {
    pub fn width(&self) -> u32 {
        if self.wide {
            16
        } else {
            8
        }
    }

    /// Every set pixel, as (column, row) from the glyph's top left.
    pub fn for_each_pixel(&self, mut plot: impl FnMut(i32, i32)) {
        let per_row = if self.wide { 2 } else { 1 };
        for (row, bytes) in self.rows.chunks(per_row).enumerate() {
            for (b, byte) in bytes.iter().enumerate() {
                for bit in 0..8 {
                    if byte & (0x80 >> bit) != 0 {
                        plot((b * 8 + bit) as i32, row as i32);
                    }
                }
            }
        }
    }
}

fn u32_at(i: usize) -> u32 {
    u32::from_le_bytes([DATA[i], DATA[i + 1], DATA[i + 2], DATA[i + 3]])
}

pub fn glyph(c: char) -> Option<Glyph> {
    if DATA.len() < 8 || &DATA[..4] != b"UNIF" {
        return None;
    }
    let n = u32_at(4) as usize;
    let want = u32::from(c);
    let (mut lo, mut hi) = (0, n);
    while lo < hi {
        let mid = (lo + hi) / 2;
        let entry = u32_at(8 + 4 * mid);
        match (entry & 0x1F_FFFF).cmp(&want) {
            std::cmp::Ordering::Less => lo = mid + 1,
            std::cmp::Ordering::Greater => hi = mid,
            std::cmp::Ordering::Equal => {
                let wide = entry & 0x8000_0000 != 0;
                let start = 8 + 8 * n + u32_at(8 + 4 * n + 4 * mid) as usize;
                let len = if wide { 32 } else { 16 };
                let mark = match (entry >> 24) & 7 {
                    0 => None,
                    shift => Some(4 * (shift as i32 - 1)),
                };
                return DATA.get(start..start + len).map(|rows| Glyph { wide, rows, mark });
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_and_emoji_are_there() {
        for (c, wide) in [('Ω', false), ('ё', false), ('中', true), ('한', true), ('😀', true), ('א', false)] {
            let g = glyph(c).unwrap_or_else(|| panic!("{c} missing"));
            assert_eq!(g.wide, wide, "{c}");
            let mut lit = 0;
            g.for_each_pixel(|_, _| lit += 1);
            assert!(lit > 4, "{c} is blank");
        }
        assert!(glyph('\u{E000}').is_none());
        assert_eq!(glyph('\u{0301}').and_then(|g| g.mark), Some(8));
        assert_eq!(glyph('\u{094D}').and_then(|g| g.mark), Some(16));
        assert_eq!(glyph('a').map(|g| g.mark), None);
    }
}
