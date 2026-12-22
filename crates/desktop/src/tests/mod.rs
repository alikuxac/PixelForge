use super::*;
use egui::{
    Event, Modifiers,
    PointerButton::{self, Primary, Secondary},
    Pos2, Rect, Shape, vec2,
};
use pixelforge_engine::BlendMode;

pub(super) fn frame(
    app: &mut PixelForgeApp,
    ctx: &egui::Context,
    size: [f32; 2],
    events: Vec<Event>,
) -> egui::FullOutput {
    ctx.run(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size.into())),
            events,
            ..Default::default()
        },
        |ctx| app.show(ctx),
    )
}

fn pointer(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn key(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

pub(super) fn click(app: &mut PixelForgeApp, ctx: &egui::Context, size: [f32; 2], pos: Pos2) {
    frame(
        app,
        ctx,
        size,
        vec![Event::PointerMoved(pos), pointer(pos, Primary, true)],
    );
    frame(app, ctx, size, vec![pointer(pos, Primary, false)]);
}

pub(super) fn bounds(output: &egui::FullOutput, label: &str) -> Rect {
    output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == label => Some(t.visual_bounding_rect()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("Missing {label}"))
}

fn last_bounds(output: &egui::FullOutput, label: &str) -> Rect {
    output
        .shapes
        .iter()
        .rev()
        .find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == label => Some(t.visual_bounding_rect()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("Missing {label}"))
}

fn canvas_rect(output: &egui::FullOutput) -> Rect {
    output
        .shapes
        .iter()
        .rev()
        .find_map(|s| match &s.shape {
            Shape::Mesh(m) if m.texture_id != egui::TextureId::default() => Some(m.calc_bounds()),
            _ => None,
        })
        .expect("canvas image")
}

fn blend_button_rect(output: &egui::FullOutput) -> Rect {
    let labels = [
        "Normal",
        "blend.normal",
        "Multiply",
        "blend.multiply",
        "Screen",
        "blend.screen",
    ];
    output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Text(t) if labels.contains(&t.galley.text()) => Some(t.visual_bounding_rect()),
            _ => None,
        })
        .expect("blend mode button")
}

mod files_tests;
mod i18n_tests;
mod panels_tests;
mod start_tests;
mod timeline_tests;
mod tools_tests;
