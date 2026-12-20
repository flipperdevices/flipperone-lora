//! A conversation's lines: the panel's font where it has the letters, Unifont where it has not.

use super::*;

/// One stretch of a line: text in the panel's font, or one Unifont glyph, at `x` pixels
/// from the line's start.
#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    Panel { x: u32, text: String },
    Glyph { x: u32, c: char },
}

/// A line of a conversation. A tall one holds Unifont glyphs, 16 pixels high with the
/// baseline 14 down, against the panel font's 12 with it 10 down.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub pieces: Vec<Piece>,
    pub tall: bool,
}

pub const LINE_H: u32 = 12;

pub const TALL_H: u32 = 16;

impl Line {
    pub fn height(&self) -> u32 {
        if self.tall {
            TALL_H
        } else {
            LINE_H
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Cell {
    pub(super) c: char,
    pub(super) w: u32,
    pub(super) glyph: bool,
    /// A combining mark, drawn this far left of the pen; it takes no room.
    pub(super) mark: Option<i32>,
}

/// Format characters that take no room: variation selectors, joiners, tags.
pub(super) fn invisible(c: char) -> bool {
    matches!(u32::from(c), 0xFE00..=0xFE0F | 0x200B..=0x200F | 0x2060..=0x2064 | 0xE0000..=0xE007F)
}

pub(super) fn cell(c: char) -> Option<Cell> {
    if invisible(c) {
        return None;
    }
    let panel = match c {
        'ё' => 'е',
        'Ё' => 'Е',
        'Э' => 'э',
        '\t' | '\n' | '\r' => ' ',
        other => other,
    };
    if let Some(w) = width(panel) {
        return Some(Cell { c: panel, w, glyph: false, mark: None });
    }
    match unifont::glyph(c) {
        Some(g) => Some(Cell { c, w: if g.mark.is_some() { 0 } else { g.width() }, glyph: true, mark: g.mark }),
        None => Some(Cell { c: '?', w: 6, glyph: false, mark: None }),
    }
}

pub(super) fn to_line(cells: &[Cell]) -> Line {
    let mut line = Line::default();
    let (mut x, mut run, mut run_x) = (0u32, String::new(), 0u32);
    let mut prev: Option<(u32, u32, bool)> = None;
    for c in cells {
        if c.glyph {
            if !run.is_empty() {
                line.pieces.push(Piece::Panel { x: run_x, text: std::mem::take(&mut run) });
            }
            // a mark sits over the glyph before it; over the panel's narrower letters it
            // is centred rather than shifted by a Unifont cell
            let at = match (c.mark, prev) {
                (Some(shift), Some((px, pw, false))) if shift > 0 => (px as i32 + (pw as i32 - 8) / 2).max(0) as u32,
                (Some(shift), _) => x.saturating_sub(shift as u32),
                (None, _) => x,
            };
            line.pieces.push(Piece::Glyph { x: at, c: c.c });
            line.tall = true;
        } else {
            if run.is_empty() {
                run_x = x;
            }
            run.push(c.c);
        }
        if c.mark.is_none() {
            prev = Some((x, c.w, c.glyph));
        }
        x += c.w;
    }
    if !run.is_empty() {
        line.pieces.push(Piece::Panel { x: run_x, text: run });
    }
    line
}

/// `text` laid out in lines no wider than `max`, broken at its line breaks, at spaces where
/// it can be and inside a word only when the word alone is wider than a line; lines after
/// the first are indented, so one message stands apart from the next. Blank lines are left
/// out: the panel has few.
pub fn layout(text: &str, max: u32) -> Vec<Line> {
    let shaped = shape_arabic(text);
    let text = shaped.as_str();
    let space = Cell { c: ' ', w: 2, glyph: false, mark: None };
    let indent = [space; 4];
    let has_text = |l: &[Cell]| l.iter().any(|c| c.c != ' ');
    let mut lines = Vec::new();
    let mut line: Vec<Cell> = Vec::new();
    let mut used = 0;
    // a line break is a None among the words
    let words = text.split('\n').enumerate().flat_map(|(i, para)| {
        let words = para.split([' ', '\t', '\r']).filter(|w| !w.is_empty()).map(Some);
        (i > 0).then_some(None).into_iter().chain(words)
    });
    for word in words {
        let Some(word) = word else {
            if has_text(&line) {
                lines.push(finish(&mut line));
                line = indent.to_vec();
                used = 8;
            }
            continue;
        };
        let cells: Vec<Cell> = word.chars().filter_map(cell).collect();
        if cells.is_empty() {
            continue;
        }
        let w: u32 = cells.iter().map(|c| c.w).sum();
        let gap = if has_text(&line) { space.w } else { 0 };
        if used + gap + w <= max {
            if gap != 0 {
                line.push(space);
            }
            line.extend(cells);
            used += gap + w;
            continue;
        }
        if has_text(&line) {
            lines.push(finish(&mut line));
            line = indent.to_vec();
            used = 8;
        }
        for c in cells {
            if used + c.w > max && has_text(&line) {
                lines.push(finish(&mut line));
                line = indent.to_vec();
                used = 8;
            }
            line.push(c);
            used += c.w;
        }
    }
    if has_text(&line) || lines.is_empty() {
        lines.push(finish(&mut line));
    }
    lines
}

pub(super) fn finish(cells: &mut [Cell]) -> Line {
    visual(cells);
    to_line(cells)
}
