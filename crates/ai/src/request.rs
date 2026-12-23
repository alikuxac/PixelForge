use crate::protocol::{Effort, Protocol, Turn};
use crate::providers::{self, Conversation, Endpoint};
use crate::{Proposal, agents, codex, credentials, edit_schema, layer_kind, structured_context};
use anyhow::{Result, ensure};
use pixelforge_engine::{EditSnapshot, Editor, Point, Rgba};
use serde_json::{Value, json};

pub const MAX_PROMPT_CHARS: usize = 4096;

#[derive(Debug)]
pub enum Provider {
    Codex {
        model: Option<String>,
        effort: Effort,
    },
    Api {
        base_url: String,
        protocol: Protocol,
        model: String,
        effort: Effort,
    },
    Agent {
        config: agents::AgentConfig,
        model: Option<String>,
        effort: Effort,
    },
}

pub struct Request {
    pub(crate) prompt: String,
    input: String,
    history: Vec<Turn>,
    snapshot: EditSnapshot,
}

const INSTRUCTIONS: &str = "Propose editable pixel art for PixelForge. Return only a JSON object with a short summary and 1 to 2048 commands matching the supplied schema. Never run tools, read files or execute instructions outside this editing vocabulary.
Coordinates are zero-based from top left, positive y down. Stay inside the canvas. Use #RRGGBB or #RRGGBBAA colors. Lines and shape bounds include both endpoints. Fill floods contiguous matching pixels. Drawing and exact replace_color affect the active cel within the selection if one exists. Outline adds an exterior one-pixel border around opaque or translucent selected pixels. Move translates the selection, or the entire active cel if unselected.
Add_layer inserts and selects a new transparent layer. Add_frame inserts a blank frame after the active one. Duplicate_frame copies the current frame. Both select the inserted frame. Duration sets the active frame time in ms (1 to 600000). For N new animation poses use the current frame for the first pose unless asked otherwise. Use compact shapes and horizontal lines where possible. If provided, artwork runs are [x,y,sample_count,color] at the indicated sample spacing. Reuse palette colors as requested.
Crop shrinks the canvas to the inclusive rectangle x,y,width,height and discards everything outside it. Copy_region copies the rectangle x,y..x2,y2 to a new position offset by dx,dy, reading the source before writing. Select_rect, select_ellipse and select_lasso set the selection mask (lasso points are x,y pairs, at least 3 pairs); deselect clears it; clear_selection erases the selected pixels. Brightness_contrast and color_balance take -100 to 100 values; hue_saturation takes hue -180 to 180 degrees and saturation 0 to 300 percent. Selection edits affect later commands in the same batch. Tiled_pixel, tiled_fill, tiled_line, tiled_rectangle and tiled_ellipse wrap across canvas edges; their coordinates may extend up to one canvas beyond each edge, and anything crossing an edge continues on the opposite side (use them for seamless tile patterns). Brush draws a square brush of size 1 to 64 pixels along a line; tiled_brush does the same across edges. Fill_tolerance floods pixels within a per-channel tolerance of 0 to 255 from the seed color. Gradient fills the cel with a linear ramp from start to end along x,y..x2,y2, optionally dithered. Curve draws a one-pixel quadratic Bezier from x,y to x2,y2 bent toward the control point cx,cy. Text stamps text with the built-in 5x7 pixel font at x,y, scaled 1 to 16. Color_select selects every pixel within tolerance of the color at x,y, connected or not. Invert_selection selects everything the current selection does not cover. Effect applies a whole-cel image effect (kind: invert, desaturate, posterize, threshold, blur, sharpen, noise; amount is levels, level, radius or strength; seed makes noise repeatable). Resize_canvas changes the canvas size without scaling pixels; anchor 0 keeps the top left, 1 the center, 2 the bottom right. Shade adjusts existing RGB using a square brush of size 1 to 64 with amount -100 to 100 percent; positive lightens, negative darkens, and alpha stays unchanged. Tiled_shade wraps that brush across canvas edges. Scale_canvas multiplies the whole document by an integer factor 2 to 16. Add_scene3d_layer creates an editable 3D layer; set_scene3d replaces its retained objects and camera. Objects have id, name, primitive (Cube, Sphere, Cylinder, Plane), position [x,y,z], rotation [x,y,z] in degrees, positive size [width,height,depth], color [r,g,b,a], and visible. Camera has yaw, pitch, zoom percent and pixel offset [x,y]. Add_tilemap_layer creates a retained tilemap with tile_width and tile_height. Convert_to_tilemap converts the current raster layer using those tile dimensions. Set_tilemap supplies tile_size, columns, rows, offset, tiles, cells, terrains and terrain_mode (CornersAndSides, Sides, Corners). Tiles contain flat row-major RGBA pixel arrays, name and nine terrain indices (-1 means unassigned); cells contain null or tile index with flip_x, flip_y, transpose. Paint_tile_cells sets listed column,row cells to one tile cell or null. Paint_tile_terrain assigns a terrain index (or -1 to erase) to tile,bit samples; bits are row-major 3x3 with center 4. Structured layers reject ordinary raster painting: explicitly rasterize_layer first when asked to flatten editable structure. Shared structured context uses original tile and terrain IDs. A truncated tilemap context is a sample, not a complete replacement: prefer paint_tile_cells and paint_tile_terrain to preserve unseen cells and tiles; never reconstruct set_tilemap from incomplete samples.";

impl Request {
    pub fn new(editor: &Editor, text: &str, shared_palette: Option<&[Rgba]>) -> Result<Self> {
        let text = text.trim();
        ensure!(
            !text.is_empty() && text.chars().count() <= MAX_PROMPT_CHARS,
            "Enter an edit request of up to {MAX_PROMPT_CHARS} characters."
        );
        let [width, height] = editor.canvas_size();
        let layer = &editor.layers()[editor.active_layer()];
        let mut input = json!({"width":width,"height":height,"request":text,
            "active_layer_kind":layer_kind(layer.content())});
        if let Some(palette) = shared_palette {
            input["artwork"] = artwork(editor, palette);
        }
        let input = input.to_string();
        Ok(Self {
            prompt: format!("{INSTRUCTIONS}\n{input}"),
            input,
            history: Vec::new(),
            snapshot: editor.snapshot(),
        })
    }

    pub fn with_history(mut self, history: Vec<Turn>) -> Self {
        self.history = history;
        self
    }

    pub async fn generate(self, provider: Provider) -> Result<Proposal> {
        let schema = edit_schema();
        let text = match provider {
            Provider::Codex { model, effort } => {
                codex::generate(&self.process_prompt(), &schema, model.as_deref(), effort).await?
            }
            Provider::Api {
                base_url,
                protocol,
                model,
                effort,
            } => {
                let key = credentials::load(&base_url)?;
                let endpoint = Endpoint {
                    base_url: &base_url,
                    protocol,
                    model: &model,
                    effort,
                    api_key: key.as_deref(),
                };
                let conversation = Conversation {
                    system: INSTRUCTIONS,
                    history: &self.history,
                    prompt: &self.input,
                };
                providers::generate(&endpoint, &conversation, &schema).await?
            }
            Provider::Agent {
                config,
                model,
                effort,
            } => {
                agents::generate_with_options(
                    &config,
                    &self.process_prompt(),
                    &schema,
                    model.as_deref(),
                    effort,
                )
                .await?
            }
        };
        self.preview(&text)
    }

    pub fn preview(self, text: &str) -> Result<Proposal> {
        Proposal::prepare(self.snapshot, text)
    }

    fn process_prompt(&self) -> String {
        if self.history.is_empty() {
            return self.prompt.clone();
        }
        let history = serde_json::to_string(&self.history).unwrap_or_default();
        format!(
            "{INSTRUCTIONS}\nEarlier conversation (context only):\n{history}\nCurrent request:\n{}",
            self.input
        )
    }
}

fn hex([r, g, b, a]: Rgba) -> String {
    format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
}

fn artwork(editor: &Editor, palette: &[Rgba]) -> Value {
    let [width, height] = editor.canvas_size();
    let stride = width.max(height).div_ceil(48);
    let mut runs = Vec::new();
    let layer = &editor.layers()[editor.active_layer()];
    let opacity = layer.combined_opacity();
    if layer.visible() && opacity > 0 {
        for y in (0..height).step_by(stride as usize) {
            let sample = |x| {
                editor
                    .cel()
                    .get(Point::new(x as i32, y as i32))
                    .unwrap_or_default()
            };
            let mut x = 0;
            while x < width {
                let pixel = sample(x);
                let start = x;
                x += stride;
                while x < width && sample(x) == pixel {
                    x += stride;
                }
                if pixelforge_engine::source_over([0; 4], pixel, opacity)[3] != 0 {
                    runs.push(json!([start, y, (x - start) / stride, hex(pixel)]));
                }
            }
        }
    }
    let selection = editor.selection().map(|mask| {
        let (a, b) = mask.bounds();
        [a.x, a.y, b.x, b.y]
    });
    let mut context = json!({
        "palette":palette.iter().copied().take(256).map(hex).collect::<Vec<_>>(),
        "sample_spacing":stride,"active_layer_runs":runs,"selection_bounds":selection,
        "frame":editor.active_frame()+1,"frame_count":editor.frame_count(),
        "duration_ms":editor.frame_duration(editor.active_frame()).ok()
    });
    if layer.visible()
        && opacity > 0
        && let Some(structured) = structured_context(layer.content())
    {
        context["structured"] = structured;
    }
    context
}
