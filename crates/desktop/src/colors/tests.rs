use super::*;

#[test]
fn defaults_and_slots_are_independent() {
    let mut colors = Colors::default();
    assert_eq!(colors.get(0), [232, 112, 76, 255]);
    assert_eq!(colors.get(1), [236, 236, 236, 255]);
    colors.set(1, [12, 34, 56, 78]);
    assert_eq!(colors.get(0), [232, 112, 76, 255]);
    assert_eq!(colors.get(1), [12, 34, 56, 78]);
    assert_eq!(colors.hex[1], "0C22384E");
}

#[test]
fn swap_moves_color_and_hex_state_together() {
    let mut colors = Colors::default();
    colors.set(1, [9, 8, 7, 6]);
    colors.swap();
    assert_eq!(colors.get(0), [9, 8, 7, 6]);
    assert_eq!(colors.get(1), [232, 112, 76, 255]);
    assert_eq!(colors.hex, ["09080706", "E8704CFF"]);
}

#[test]
fn hex_accepts_rgb_and_rgba_and_handles_unicode_safely() {
    assert_eq!(parse_hex("#00fF7a"), Some([0, 255, 122, 255]));
    assert_eq!(parse_hex("01020304"), Some([1, 2, 3, 4]));
    assert_eq!(parse_hex(" "), None);
    assert_eq!(parse_hex("blue"), None);
    assert_eq!(parse_hex("１２３４５６"), None);
    assert_eq!(parse_hex("🙂00FF00"), None);
    assert_eq!(parse_hex("#12"), None);
    assert_eq!(parse_hex("1é234"), None);
    assert_eq!(parse_hex("+FFFFF"), None);
}

#[test]
fn picker_preserves_hidden_rgb_and_low_alpha() {
    for alpha in [0, 1, 2, 17, 127, 255] {
        let color = [123, 62, 203, alpha];
        assert_eq!(Picker::new(color).rgba(), color);
        assert_eq!(parse_hex(&encode_hex(color)), Some(color));
    }
}

#[test]
fn presets_leave_custom_swatches_and_selected_colors_intact() {
    let mut colors = Colors::default();
    let initial = colors.slots;
    colors.custom.push([1, 2, 3, 4]);
    for (index, (_, preset)) in PRESETS.iter().enumerate() {
        colors.preset = index;
        let palette = colors.palette();
        assert_eq!(palette[0], [1, 2, 3, 4]);
        assert_eq!(palette[1..], *preset);
        assert_eq!(colors.slots, initial);
    }
}

#[test]
fn secondary_pick_and_alpha_edit_only_change_the_right_slot() {
    use egui::{Event, Modifiers, PointerButton, Shape};

    let mut colors = Colors::default();
    let left = colors.get(0);
    let ctx = egui::Context::default();
    let draw = |colors: &mut Colors, events| {
        ctx.run(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| colors.ui(ui));
            },
        )
    };
    let output = draw(&mut colors, vec![]);
    let swatch = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            Shape::Rect(r) if r.fill == preview(PALETTE[5]) => Some(r.rect.center()),
            _ => None,
        })
        .expect("visible swatch");
    let alpha = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            Shape::Mesh(m) if m.vertices.len() == 4 && m.calc_bounds().height() == 14.0 => {
                Some(m.calc_bounds().center())
            }
            _ => None,
        })
        .expect("alpha rail");
    for (pos, button) in [
        (swatch, PointerButton::Secondary),
        (alpha, PointerButton::Primary),
    ] {
        for pressed in [true, false] {
            draw(
                &mut colors,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
    }
    assert_eq!(colors.get(0), left);
    let mut picked = PALETTE[5];
    picked[3] = 128;
    assert_eq!(colors.get(1), picked);
    assert_eq!(colors.hex[1], encode_hex(picked));
}

#[test]
fn color_panel_stays_compact_with_custom_swatches_and_validation() {
    let mut colors = Colors::default();
    colors.hex[0] = "bad input".into();
    colors.custom.extend((0..80).map(|i| [20, 10, i, 25]));
    let ctx = egui::Context::default();
    crate::panels::theme(&ctx);
    for (width, height, max_height) in [(214., 560., 245.), (232., 780., 355.)] {
        ctx.begin_pass(egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(820., height))),
            ..Default::default()
        });
        egui::CentralPanel::default().show(&ctx, |ui| {
            let rect = ui
                .allocate_ui(vec2(width, max_height), |ui| {
                    ui.set_width(width);
                    ui.scope(|ui| colors.ui(ui)).response.rect
                })
                .inner;
            assert!(
                rect.width() <= width + 0.5 && rect.height() <= max_height,
                "{rect:?}"
            );
        });
        let _ = ctx.end_pass();
    }
}
