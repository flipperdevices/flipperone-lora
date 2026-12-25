use super::*;

#[test]
fn widths_follow_the_font() {
    assert_eq!(px("il"), 4);
    assert_eq!(px("Mw"), 16);
    assert_eq!(px("тест"), 6 + 5 + 5 + 6);
    // missing glyphs are drawn as stand-ins of their width
    assert_eq!(clean("ёлка Это 😀"), "елка это ?");
}

#[test]
fn labels_leave_out_what_the_font_lacks() {
    assert_eq!(fit("art48 🌋", 200), "art48");
    assert_eq!(fit("AL12 📱 📶 x", 200), "AL12 x");
    assert_eq!(fit("Who?", 200), "Who?");
    // a name of nothing the font has keeps its stand-ins
    assert_eq!(fit("😀😀", 200), "??");
}

#[test]
fn lines_break_at_spaces_and_stay_inside_the_log() {
    let text = "Это длинное сообщение, которое не помещается в одну строку на экране Flipper One";
    let lines = wrap(text, LOG_WIDTH);
    assert!(lines.len() >= 2);
    assert!(lines.iter().all(|l| px(l) <= LOG_WIDTH), "{lines:?}");
    assert!(lines[1].starts_with(INDENT));
    let joined: String = lines.iter().map(|l| l.trim()).collect::<Vec<_>>().join(" ");
    assert_eq!(joined, clean(text));
}

#[test]
fn a_word_longer_than_a_line_is_cut() {
    let lines = wrap(&"w".repeat(60), LOG_WIDTH);
    assert!(lines.len() >= 2 && lines.iter().all(|l| px(l) <= LOG_WIDTH), "{lines:?}");
}

#[test]
fn a_line_break_starts_a_new_line() {
    let words = |l: &Line| {
        l.pieces
            .iter()
            .map(|p| match p {
                Piece::Panel { text, .. } => text.trim().to_string(),
                Piece::Glyph { c, .. } => c.to_string(),
            })
            .collect::<String>()
    };
    let lines = layout("a: 17 -2\r\n18 -1\n\n19 0", LOG_WIDTH);
    assert_eq!(lines.iter().map(words).collect::<Vec<_>>(), ["a: 17 -2", "18 -1", "19 0"]);
}

#[test]
fn other_scripts_come_from_unifont() {
    let lines = layout("Sk: hi 你好 😀 Ωμέγα", LOG_WIDTH);
    assert_eq!(lines.len(), 1);
    let l = &lines[0];
    assert!(l.tall);
    assert_eq!(l.pieces[0], Piece::Panel { x: 0, text: "Sk: hi ".into() });
    let x0 = px("Sk: hi ");
    assert_eq!(l.pieces[1], Piece::Glyph { x: x0, c: '你' });
    assert_eq!(l.pieces[2], Piece::Glyph { x: x0 + 16, c: '好' });
    // a variation selector takes no room and is not drawn
    let heart = layout("a\u{2764}\u{FE0F}b", LOG_WIDTH);
    assert_eq!(heart[0].pieces.len(), 3);
    // Russian stays in the panel's font, on a short line
    let ru = layout("привет, ёжик", LOG_WIDTH);
    assert!(!ru[0].tall);
    assert_eq!(ru[0].pieces, vec![Piece::Panel { x: 0, text: "привет, ежик".into() }]);
}

#[test]
fn arabic_letters_take_their_joined_shapes() {
    // meem ini, reh fin, hah ini, beh med, alef fin
    assert_eq!(shape_arabic("مرحبا"), "\u{FEE3}\u{FEAE}\u{FEA3}\u{FE92}\u{FE8E}");
    // lam-alef is one glyph; a lone hamza stays as it is
    assert_eq!(shape_arabic("لا"), "\u{FEFB}");
    assert_eq!(shape_arabic("سلام"), "\u{FEB3}\u{FEFC}\u{FEE1}");
    assert_eq!(shape_arabic("hi"), "hi");
}

#[test]
fn right_to_left_text_is_turned_round() {
    let glyphs = |l: &Line| -> String {
        l.pieces.iter().filter_map(|p| if let Piece::Glyph { c, .. } = p { Some(*c) } else { None }).collect()
    };
    let line = &layout("a: שלום 123 עולם", LOG_WIDTH)[0];
    assert_eq!(glyphs(line), "םלועםולש");
    // the number keeps its own order inside the turned stretch
    let panel: String = line.pieces.iter().filter_map(|p| if let Piece::Panel { text, .. } = p { Some(text.as_str()) } else { None }).collect();
    assert!(panel.contains("123"), "{panel:?}");
}

#[test]
fn marks_sit_over_the_letter_before_them() {
    // Devanagari: ha + vowel sign i (a mark 16 to the left) + na + virama
    let line = &layout("हिन्", LOG_WIDTH)[0];
    let xs: Vec<u32> = line.pieces.iter().map(|p| if let Piece::Glyph { x, .. } = p { *x } else { 999 }).collect();
    assert_eq!(xs, vec![0, 0, 16, 16]);
}

#[test]
fn rich_lines_stay_inside_the_width() {
    let text = "长".repeat(40) + " and some latin text that goes on";
    for line in layout(&text, LOG_WIDTH) {
        let end = line.pieces.iter().map(|p| match p {
            Piece::Panel { x, text } => x + px(text),
            Piece::Glyph { x, c } => x + unifont::glyph(*c).map_or(0, |g| g.width()),
        });
        assert!(end.max().unwrap_or(0) <= LOG_WIDTH);
    }
}

#[test]
fn short_text_and_clock() {
    assert_eq!(wrap("hi", LOG_WIDTH), vec!["hi".to_string()]);
    assert_eq!(hh_mm(1_797_754_915, 3 * 3600), "11:21");
    assert_eq!(ago(100, 100 + 7200), "2h");
    assert_eq!(fit("Sk_br_MT repeater", 40), "Sk_br_…");
}
