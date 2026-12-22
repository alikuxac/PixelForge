use super::*;

#[test]
fn gpl_round_trips_and_ignores_headers_and_comments() {
    let text = "GIMP Palette\nName: Test\nColumns: 4\n#\n255 0 0\tRed\n  0 128 255 Blue\n";
    let colors = import_palette(text, "gpl").unwrap();
    assert_eq!(colors, vec![[255, 0, 0, 255], [0, 128, 255, 255]]);
    let exported = export_palette(&colors, "gpl").unwrap();
    assert_eq!(import_palette(&exported, "gpl").unwrap(), colors);
}

#[test]
fn hex_accepts_three_six_and_eight_digits() {
    let colors = import_palette("f00\n00ff00\n0000ff80\n", "hex").unwrap();
    assert_eq!(
        colors,
        vec![[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 128]]
    );
}

#[test]
fn pal_round_trips() {
    let colors = vec![[1, 2, 3, 255], [4, 5, 6, 255]];
    let text = export_palette(&colors, "pal").unwrap();
    assert_eq!(import_palette(&text, "pal").unwrap(), colors);
}

#[test]
fn duplicates_are_dropped_and_bad_input_is_rejected() {
    let colors = import_palette("ff0000\nff0000\n00ff00\n", "hex").unwrap();
    assert_eq!(colors.len(), 2);
    assert!(import_palette("nope", "hex").is_err());
    assert!(import_palette("JASC-PAL\n0100\n1\n", "pal").is_err());
    assert!(import_palette("GIMP Palette\n999 0 0\n", "gpl").is_err());
    assert!(import_palette("", "gpl").is_err());
    assert!(import_palette("x", "unknown").is_err());
}

#[test]
fn a_palette_over_the_limit_is_rejected() {
    let text = (0..=MAX_PALETTE_COLORS)
        .map(|i| format!("{:06x}\n", i * 7))
        .collect::<String>();
    assert!(import_palette(&text, "hex").is_err());
}
