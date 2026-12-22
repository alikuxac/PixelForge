use super::*;

#[test]
fn every_printable_ascii_character_has_a_glyph() {
    for code in 32..=126u32 {
        let ch = char::from_u32(code).unwrap();
        assert!(glyph(ch).is_some(), "{ch}");
    }
    assert!(glyph('\u{00e9}').is_none());
    assert!(glyph('\n').is_none());
}

#[test]
fn glyphs_use_only_the_five_low_bits() {
    for code in 32..=126u32 {
        let ch = char::from_u32(code).unwrap();
        for row in glyph(ch).unwrap() {
            assert_eq!(row & !0b11111, 0, "{ch}");
        }
    }
}

#[test]
fn a_few_known_shapes_are_exact() {
    assert_eq!(
        glyph('A').unwrap(),
        [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001
        ]
    );
    assert_eq!(
        glyph('1').unwrap(),
        [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110
        ]
    );
    assert_eq!(glyph(' ').unwrap(), [0; 7]);
}
