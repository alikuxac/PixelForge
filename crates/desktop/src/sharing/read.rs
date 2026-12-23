use super::SharedDocument;
use crate::{PixelForgeApp, colors::encode_hex};
use base64::{Engine, engine::general_purpose::STANDARD};
use pixelforge_engine::{EditSnapshot, Editor, Point, Rgba};
use pixelforge_mcp::Response;
use serde_json::{Value, json};

fn hex(pixel: Rgba) -> String {
    format!("#{}", encode_hex(pixel))
}

impl SharedDocument {
    pub(super) fn inspect(&self, app: &PixelForgeApp) -> Response {
        let editor = &app.editor;
        let [width, height] = editor.canvas_size();
        let layers = editor
            .layers()
            .iter()
            .enumerate()
            .map(|(i, layer)| {
                let cel = layer.cel();
                json!({
                    "index":i, "name":layer.name(), "visible":layer.visible(),
                    "kind":pixelforge_ai::layer_kind(layer.content()),
                    "locked":layer.locked(), "opacity":layer.opacity(),
                    "cel":{"x":cel.offset().x,"y":cel.offset().y,"width":cel.width(),
                           "height":cel.height(),"opacity":layer.cel_opacity()}
                })
            })
            .collect::<Vec<_>>();
        let frames = (0..editor.frame_count()).map(|i| {
            json!({"index":i, "duration_ms":editor.frame_duration(i).expect("valid frame")})
        }).collect::<Vec<_>>();
        let tags = editor
            .tags()
            .iter()
            .map(|t| json!({"name":t.name,"from":t.from,"to":t.to}))
            .collect::<Vec<_>>();
        let palette = app.colors.palette();
        let palette_total = app.colors.palette_len();
        Response::Json(json!({
            "document_id":self.id, "revision":self.revision,
            "width":width, "height":height, "layers":layers, "frames":frames, "tags":tags,
            "active_layer":editor.active_layer(), "active_frame":editor.active_frame(),
            "active_layer_kind":pixelforge_ai::layer_kind(editor.layers()[editor.active_layer()].content()),
            "active_layer_content":pixelforge_ai::structured_context(editor.layers()[editor.active_layer()].content()),
            "palette":palette.into_iter().map(hex).collect::<Vec<_>>(),
            "palette_total":palette_total, "palette_truncated":palette_total > 256,
            "selection":bounds(editor), "unsaved":app.dirty()
        }))
    }

    pub(super) fn selection(&self, editor: &Editor, offset: usize) -> Response {
        let mut pixels = Vec::new();
        let mut next = None;
        if let Some(mask) = editor.selection() {
            if offset >= mask.mask().len() {
                return Response::Error("Selection offset is out of range.".into());
            }
            let width = mask.width() as usize;
            let origin = mask.origin();
            for (i, &selected) in mask.mask().iter().enumerate().skip(offset) {
                if !selected {
                    continue;
                }
                if pixels.len() == 2048 {
                    next = Some(i);
                    break;
                }
                let x = origin.x + (i % width) as i32;
                let y = origin.y + (i / width) as i32;
                let rgba = editor.cel().get(Point::new(x, y)).unwrap_or_default();
                pixels.push((x, y, hex(rgba)));
            }
        } else if offset != 0 {
            return Response::Error("There is no selection to page through.".into());
        }
        Response::Json(json!({
            "document_id":self.id, "revision":self.revision,
            "active_layer":editor.active_layer(), "active_frame":editor.active_frame(),
            "selection":bounds(editor), "pixels":pixels, "next_offset":next
        }))
    }
}

fn bounds(editor: &Editor) -> Option<Value> {
    editor.selection().map(|mask| {
        let origin = mask.origin();
        json!({"x":origin.x,"y":origin.y,"width":mask.width(),"height":mask.height()})
    })
}

pub(super) fn preview(
    snapshot: EditSnapshot,
    revision: u64,
    frame: usize,
) -> Result<Response, String> {
    let canvas = snapshot.thumbnail(frame, 1024).map_err(|e| e.to_string())?;
    let mut png = Vec::new();
    pixelforge_formats::write_png(&canvas, &mut png).map_err(|e| e.to_string())?;
    Ok(Response::Preview {
        metadata: json!({"frame":frame,"revision":revision,"width":canvas.width(),"height":canvas.height()}),
        png_base64: STANDARD.encode(png),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelforge_engine::{Edit, Primitive3d, Scene3d, Shape3d};

    #[test]
    fn opted_in_inspection_exposes_editable_objects_without_changing_the_document() {
        let mut app = PixelForgeApp::new([16, 16]);
        app.apply(Edit::AddScene3dLayer);
        let scene = Scene3d {
            objects: vec![Shape3d {
                id: 9,
                name: "Cube".into(),
                primitive: Primitive3d::Cube,
                position: [0; 3],
                rotation: [0; 3],
                size: [4; 3],
                color: [255, 0, 0, 255],
                visible: true,
            }],
            ..Scene3d::default()
        };
        app.apply(Edit::SetScene3d(scene.clone()));
        assert!(app.sharing.session.is_none());
        let before = app.editor.project();
        let document = SharedDocument::new(&app);
        let Response::Json(value) = document.inspect(&app) else {
            panic!("expected inspection")
        };
        assert_eq!(value["layers"][1]["kind"], "scene3d");
        assert_eq!(value["active_layer_kind"], "scene3d");
        assert_eq!(value["active_layer_content"]["scene"], json!(scene));
        assert!(
            value["active_layer_content"].to_string().len()
                <= pixelforge_ai::MAX_STRUCTURED_CONTEXT_BYTES
        );
        assert_eq!(app.editor.project(), before);
    }
}
