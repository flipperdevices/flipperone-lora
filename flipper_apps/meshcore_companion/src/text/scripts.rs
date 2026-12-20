//! Scripts the panel does not write by itself: Arabic shapes, and right-to-left order.

use super::*;

/// Hebrew, Arabic, Syriac and their presentation forms: written right to left.
pub(super) fn rtl(c: char) -> bool {
    matches!(u32::from(c), 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF)
}

/// Arabic letters as (letter, isolated form, dual-joining). A dual-joining letter's final,
/// initial and medial forms follow its isolated one; a right-joining letter has only a
/// final form after it.
pub(super) const ARABIC: &[(u32, u32, bool)] = &[
    (0x0621, 0xFE80, false),
    (0x0622, 0xFE81, false),
    (0x0623, 0xFE83, false),
    (0x0624, 0xFE85, false),
    (0x0625, 0xFE87, false),
    (0x0626, 0xFE89, true),
    (0x0627, 0xFE8D, false),
    (0x0628, 0xFE8F, true),
    (0x0629, 0xFE93, false),
    (0x062A, 0xFE95, true),
    (0x062B, 0xFE99, true),
    (0x062C, 0xFE9D, true),
    (0x062D, 0xFEA1, true),
    (0x062E, 0xFEA5, true),
    (0x062F, 0xFEA9, false),
    (0x0630, 0xFEAB, false),
    (0x0631, 0xFEAD, false),
    (0x0632, 0xFEAF, false),
    (0x0633, 0xFEB1, true),
    (0x0634, 0xFEB5, true),
    (0x0635, 0xFEB9, true),
    (0x0636, 0xFEBD, true),
    (0x0637, 0xFEC1, true),
    (0x0638, 0xFEC5, true),
    (0x0639, 0xFEC9, true),
    (0x063A, 0xFECD, true),
    (0x0641, 0xFED1, true),
    (0x0642, 0xFED5, true),
    (0x0643, 0xFED9, true),
    (0x0644, 0xFEDD, true),
    (0x0645, 0xFEE1, true),
    (0x0646, 0xFEE5, true),
    (0x0647, 0xFEE9, true),
    (0x0648, 0xFEED, false),
    (0x0649, 0xFEEF, false),
    (0x064A, 0xFEF1, true),
    (0x067E, 0xFB56, true),
    (0x0686, 0xFB7A, true),
    (0x0698, 0xFB8A, false),
    (0x06A9, 0xFB8E, true),
    (0x06AF, 0xFB92, true),
    (0x06CC, 0xFBFC, true),
];

pub(super) const TATWEEL: char = '\u{0640}';

pub(super) const LAM: char = '\u{0644}';

pub(super) fn arabic(c: char) -> Option<(u32, bool)> {
    let code = u32::from(c);
    ARABIC.iter().find(|a| a.0 == code).map(|a| (a.1, a.2))
}

/// Arabic vowel marks and the like, which a letter's joining looks through.
pub(super) fn transparent(c: char) -> bool {
    matches!(u32::from(c), 0x064B..=0x065F | 0x0670 | 0x06D6..=0x06ED)
}

/// Whether `c` reaches out to the letter after it.
pub(super) fn joins_on(c: char) -> bool {
    c == TATWEEL || arabic(c).is_some_and(|(_, dual)| dual)
}

/// Whether `c` takes a join from the letter before it.
pub(super) fn joins_back(c: char) -> bool {
    c == TATWEEL || arabic(c).is_some_and(|(iso, _)| iso != 0xFE80)
}

/// Arabic letters in the shapes their neighbours call for: Unifont draws each form as
/// its own glyph, so a word only joins up once its letters are swapped for them.
pub fn shape_arabic(text: &str) -> String {
    if !text.chars().any(|c| arabic(c).is_some()) {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let neighbour = |from: usize, step: isize| {
        let mut i = from as isize + step;
        while i >= 0 && (i as usize) < chars.len() && transparent(chars[i as usize]) {
            i += step;
        }
        (i >= 0 && (i as usize) < chars.len()).then(|| i as usize)
    };
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let Some((iso, dual)) = arabic(c) else {
            out.push(c);
            i += 1;
            continue;
        };
        let prev = neighbour(i, -1).map(|p| chars[p]);
        let joined = prev.is_some_and(joins_on) && joins_back(c);
        // lam and alef make one glyph
        if c == LAM {
            if let Some(n) = neighbour(i, 1) {
                let lig = match chars[n] {
                    '\u{0622}' => Some(0xFEF5),
                    '\u{0623}' => Some(0xFEF7),
                    '\u{0625}' => Some(0xFEF9),
                    '\u{0627}' => Some(0xFEFB),
                    _ => None,
                };
                if let Some(lig) = lig {
                    out.extend(char::from_u32(lig + u32::from(joined)));
                    out.extend(&chars[i + 1..n]);
                    i = n + 1;
                    continue;
                }
            }
        }
        let onward = dual && neighbour(i, 1).is_some_and(|n| joins_back(chars[n]));
        let form = match (joined, onward) {
            (true, true) => iso + 3,
            (false, true) => iso + 2,
            (true, false) => iso + 1,
            (false, false) => iso,
        };
        out.extend(char::from_u32(form));
        i += 1;
    }
    out
}

/// A line in the order it is drawn: each stretch of right-to-left text turned round, the
/// numbers inside it kept as they are.
pub(super) fn visual(cells: &mut [Cell]) {
    let strong_ltr = |c: &Cell| c.c.is_alphabetic() && !rtl(c.c);
    let mut i = 0;
    while i < cells.len() {
        if !rtl(cells[i].c) {
            i += 1;
            continue;
        }
        // the stretch runs to the last right-to-left letter before a left-to-right one
        let mut end = i;
        let mut j = i;
        while j < cells.len() && !strong_ltr(&cells[j]) {
            if rtl(cells[j].c) {
                end = j;
            }
            j += 1;
        }
        let run = &mut cells[i..=end];
        run.reverse();
        let mut k = 0;
        while k < run.len() {
            if run[k].c.is_ascii_digit() {
                let start = k;
                while k < run.len() && (run[k].c.is_ascii_digit() || matches!(run[k].c, '.' | ',' | ':')) {
                    k += 1;
                }
                run[start..k].reverse();
            } else {
                k += 1;
            }
        }
        i = end + 1;
    }
}
