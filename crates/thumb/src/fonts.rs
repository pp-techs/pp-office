//! The bundled fonts: Arimo, Tinos and Cousine, which have the widths of Arial,
//! Times New Roman and Courier New. Every other family is drawn with whichever
//! of the three is of its kind. Written by `web/scripts/thumb-fonts.ts`.

use std::sync::OnceLock;

use ttf_parser::{Face, GlyphId};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Family {
    Sans,
    Serif,
    Mono,
}

impl Family {
    /// The kind of a family by its name, as the web client guesses it.
    pub fn of(name: &str) -> Family {
        let n = name.to_ascii_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
        if has(&["mono", "courier", "consolas", "code", "cousine", "inconsolata"]) {
            Family::Mono
        } else if !n.contains("sans") && has(&["times", "serif", "cambria", "georgia", "garamond", "book", "roman", "minion", "palatino", "mincho", "song", "ming", "tinos", "lora", "merriweather", "playfair", "caladea"]) {
            Family::Serif
        } else {
            Family::Sans
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Font {
    pub family: Family,
    pub bold: bool,
    /// Drawn by slanting the upright face.
    pub italic: bool,
}

/// One face is three files, each with part of the alphabet.
type Chain = [Face<'static>; 3];

macro_rules! chain {
    ($family:literal, $weight:literal) => {
        [
            parse(include_bytes!(concat!("../fonts/", $family, "-latin-", $weight, ".ttf"))),
            parse(include_bytes!(concat!("../fonts/", $family, "-vietnamese-", $weight, ".ttf"))),
            parse(include_bytes!(concat!("../fonts/", $family, "-latin-ext-", $weight, ".ttf"))),
        ]
    };
}

fn parse(bytes: &'static [u8]) -> Face<'static> {
    Face::parse(bytes, 0).expect("a bundled font")
}

fn chain(font: Font) -> &'static Chain {
    static FACES: OnceLock<[Chain; 6]> = OnceLock::new();
    let faces = FACES.get_or_init(|| {
        [chain!("arimo", "400"), chain!("arimo", "700"), chain!("tinos", "400"), chain!("tinos", "700"), chain!("cousine", "400"), chain!("cousine", "700")]
    });
    let family = match font.family {
        Family::Sans => 0,
        Family::Serif => 1,
        Family::Mono => 2,
    };
    &faces[family * 2 + font.bold as usize]
}

/// The face and glyph that draw `ch`, if any bundled font has it.
pub fn glyph(font: Font, ch: char) -> Option<(&'static Face<'static>, GlyphId)> {
    chain(font).iter().find_map(|face| face.glyph_index(ch).map(|g| (face, g)))
}

/// Characters that take no room and draw nothing.
pub fn invisible(ch: char) -> bool {
    ch.is_control() || matches!(ch, '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}')
}

/// How far `ch` moves the pen at `px` pixels.
pub fn advance(font: Font, ch: char, px: f32) -> f32 {
    if ch == '\t' {
        return 48.0;
    }
    if invisible(ch) {
        return 0.0;
    }
    match glyph(font, ch) {
        Some((face, g)) => face.glyph_hor_advance(g).unwrap_or(0) as f32 * px / face.units_per_em() as f32,
        // A box stands for it: full width for East Asian scripts and emoji.
        None if ch >= '\u{2e80}' => px,
        None => px * 0.6,
    }
}

pub fn width(font: Font, text: &str, px: f32) -> f32 {
    text.chars().map(|c| advance(font, c, px)).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_vietnamese_letter_has_a_glyph_in_every_face() {
        let lower = "aàáảãạăằắẳẵặâầấẩẫậbcdđeèéẻẽẹêềếểễệghiìíỉĩịklmnoòóỏõọôồốổỗộơờớởỡợpqrstuùúủũụưừứửữựvxyỳýỷỹỵ";
        let text = format!("{lower}{}0123456789₫–—“”’…•", lower.to_uppercase());
        for family in [Family::Sans, Family::Serif, Family::Mono] {
            for bold in [false, true] {
                let missing: String = text.chars().filter(|c| glyph(Font { family, bold, italic: false }, *c).is_none()).collect();
                assert_eq!(missing, "", "{family:?} bold={bold}");
            }
        }
    }

    #[test]
    fn families_are_sorted_by_kind() {
        assert_eq!(Family::of("Arial"), Family::Sans);
        assert_eq!(Family::of("Noto Sans"), Family::Sans);
        assert_eq!(Family::of("Times New Roman"), Family::Serif);
        assert_eq!(Family::of("Source Serif 4"), Family::Serif);
        assert_eq!(Family::of("Courier New"), Family::Mono);
        assert_eq!(Family::of("Roboto Mono"), Family::Mono);
    }
}
