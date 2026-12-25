//! Text as the panel draws it: the log's font is HaxrCorp 4090 at 16px, a pixel font
//! whose glyphs are 2 to 12 pixels wide, so lines are broken by pixels, not by characters.
//! A conversation also draws what that font lacks - other scripts, CJK, emoji - in GNU
//! Unifont, so its lines mix the two.

use crate::unifont;

mod layout;
mod scripts;

pub use layout::*;
pub use scripts::*;

/// From the log's left margin to its scrollbar, less a gap before it.
pub const LOG_WIDTH: u32 = 240;

const INDENT: &str = "    ";

/// A character the font lacks, swapped for one it has.
fn drawable(c: char) -> char {
    match c {
        'ё' => 'е',
        'Ё' => 'Е',
        'Э' => 'э',
        '\t' | '\n' | '\r' => ' ',
        _ if width(c).is_some() => c,
        _ => '?',
    }
}

fn width(c: char) -> Option<u32> {
    let w = match c {
        ' ' | '!' | '\'' | '.' | ':' | 'i' | 'l' | '|' => 2,
        ',' | '1' | ';' | 'f' | 'j' | '‘' | '’' => 3,
        '"' | '(' | ')' | '<' | '>' | 'I' | '[' | ']' | '`' | 'r' | 's' | 't' | '{' | '}' | '·' => 4,
        '/' | '\\' | 'a'..='e' | 'g' | 'h' | 'k' | 'n'..='q' | 'u'..='v' | 'x'..='z' | '°' => 5,
        'а' | 'б' | 'в' | 'г' | 'е' | 'з' | 'к' | 'л' | 'н' | 'о' | 'п' | 'р' | 'с' | 'у' | 'х' | 'ч' | 'ь' | 'я' => 5,
        '#' | '$' | '*' | '+' | '-' | '0' | '2'..='9' | '=' | '?' | 'A'..='H' | 'J'..='L' | 'N'..='V' | 'X'..='Z' => 6,
        '^' | '_' | '§' | '±' | 'µ' | '×' | '÷' | '“' | '”' | '…' | '↑' | '↓' => 6,
        'А' | 'Б' | 'В' | 'Г' | 'Е' | 'З' | 'И' | 'Й' | 'К' | 'Л' | 'Н' | 'О' | 'П' | 'Р' | 'С' | 'Т' | 'У' | 'Х' | 'Ч' | 'Ь' | 'Я' => 6,
        'и' | 'й' | 'м' | 'т' | 'ц' | 'ъ' | 'э' => 6,
        '&' | '~' | 'Ц' | 'д' | 'ы' | 'ю' | '–' => 7,
        '%' | 'M' | 'W' | 'm' | 'w' | 'Д' | 'Ж' | 'М' | 'Ф' | 'Ш' | 'Ъ' | 'Ы' | 'ж' | 'ф' | 'ш' | '—' | '←' | '→' | '√' => 8,
        '@' | 'Щ' | 'Ю' | 'щ' => 9,
        '©' | '®' | '™' => 10,
        '№' => 11,
        _ => return None,
    };
    Some(w)
}

pub fn px(s: &str) -> u32 {
    s.chars().map(|c| width(drawable(c)).unwrap_or(6)).sum()
}

/// What the panel can draw of `s`.
pub fn clean(s: &str) -> String {
    s.chars().map(drawable).collect()
}

/// `text` broken into lines no wider than `max` pixels, at spaces where it can be and
/// inside a word only when the word alone is wider than a line. Lines after the first
/// are indented, so one message stands apart from the next.
pub fn wrap(text: &str, max: u32) -> Vec<String> {
    let indent = px(INDENT);
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut used = 0;
    for word in clean(text).split(' ').filter(|w| !w.is_empty()) {
        let w = px(word);
        let gap = if line.trim().is_empty() { 0 } else { 2 };
        if used + gap + w <= max {
            if gap != 0 {
                line.push(' ');
            }
            line.push_str(word);
            used += gap + w;
            continue;
        }
        if !line.trim().is_empty() {
            lines.push(std::mem::take(&mut line));
            line.push_str(INDENT);
            used = indent;
        }
        for c in word.chars() {
            let cw = px(c.encode_utf8(&mut [0; 4]));
            if used + cw > max && !line.trim().is_empty() {
                lines.push(std::mem::take(&mut line));
                line.push_str(INDENT);
                used = indent;
            }
            line.push(c);
            used += cw;
        }
    }
    if !line.trim().is_empty() || lines.is_empty() {
        lines.push(line);
    }
    lines
}

/// What the panel can draw of a name or a title: what the font has no glyph for (emoji,
/// other scripts) left out rather than shown as `?`, unless nothing else is left.
pub fn label(s: &str) -> String {
    let kept: String = s.chars().filter(|c| *c == '?' || drawable(*c) != '?').map(drawable).collect();
    let kept = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    if kept.is_empty() {
        clean(s)
    } else {
        kept
    }
}

/// `s` as a label (see `label`) cut to `max` pixels, with an ellipsis when it had to be.
pub fn fit(s: &str, max: u32) -> String {
    let s = label(s);
    if px(&s) <= max {
        return s;
    }
    let mut out = String::new();
    let mut used = px("…");
    for c in s.chars() {
        let cw = px(c.encode_utf8(&mut [0; 4]));
        if used + cw > max {
            break;
        }
        out.push(c);
        used += cw;
    }
    out.push('…');
    out
}

/// `HH:MM` of a Unix time moved by `offset` seconds east of UTC.
pub fn hh_mm(ts: u32, offset: i64) -> String {
    let t = (i64::from(ts) + offset).rem_euclid(86_400);
    format!("{:02}:{:02}", t / 3600, t / 60 % 60)
}

/// How long ago, roughly: "now", "5m", "3h", "2d".
pub fn ago(then: u32, now: u32) -> String {
    let s = now.saturating_sub(then);
    match s {
        0..=59 => "now".into(),
        60..=3599 => format!("{}m", s / 60),
        3600..=86_399 => format!("{}h", s / 3600),
        _ => format!("{}d", s / 86_400),
    }
}

#[cfg(test)]
mod tests;
