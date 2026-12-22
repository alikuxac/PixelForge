use crate::protocol::{Effort, Protocol, Turn};
use crate::providers::{self, Conversation, Endpoint};
use crate::{Proposal, agents, codex, credentials, edit_schema};
use anyhow::{Result, ensure};
use pixelforge_engine::{EditSnapshot, Editor, Point, Rgba};
use serde_json::{Value, json};

pub const MAX_PROMPT_CHARS: usize = 4096;

#[derive(Debug)]
pub enum Provider {
    Codex {
        effort: Effort,
    },
    Api {
        base_url: String,
        protocol: Protocol,
        model: String,
        effort: Effort,
    },
    Agent(agents::AgentConfig),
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
Crop shrinks the canvas to the inclusive rectangle x,y,width,height and discards everything outside it. Copy_region copies the rectangle x,y..x2,y2 to a new position offset by dx,dy, reading the source before writing. Select_rect, select_ellipse and select_lasso set the selection mask (lasso points are x,y pairs, at least 3 pairs); deselect clears it; clear_selection erases the selected pixels. Brightness_contrast and color_balance take -100 to 100 values; hue_saturation takes hue -180 to 180 degrees and saturation 0 to 300 percent. Selection edits affect later commands in the same batch. Tiled_pixel, tiled_fill, tiled_line, tiled_rectangle and tiled_ellipse wrap across canvas edges; their coordinates may extend up to one canvas beyond each edge, and anything crossing an edge continues on the opposite side (use them for seamless tile patterns). Brush draws a square brush of size 1 to 64 pixels along a line; tiled_brush does the same across edges. Fill_tolerance floods pixels within a per-channel tolerance of 0 to 255 from the seed color. Gradient fills the cel with a linear ramp from start to end along x,y..x2,y2, optionally dithered. Curve draws a one-pixel quadratic Bezier from x,y to x2,y2 bent toward the control point cx,cy. Text stamps text with the built-in 5x7 pixel font at x,y, scaled 1 to 16. Color_select selects every pixel within tolerance of the color at x,y, connected or not. Invert_selection selects everything the current selection does not cover. Effect applies a whole-cel image effect (kind: invert, desaturate, posterize, threshold, blur, sharpen, noise; amount is levels, level, radius or strength; seed makes noise repeatable). Resize_canvas changes the canvas size without scaling pixels; anchor 0 keeps the top left, 1 the center, 2 the bottom right. Scale_canvas multiplies the whole document by an integer factor 2 to 16.";

impl Request {
    pub fn new(editor: &Editor, text: &str, shared_palette: Option<&[Rgba]>) -> Result<Self> {
        let text = text.trim();
        ensure!(
            !text.is_empty() && text.chars().count() <= MAX_PROMPT_CHARS,
            "Enter an edit request of up to {MAX_PROMPT_CHARS} characters."
        );
        let [width, height] = editor.canvas_size();
        let mut input = json!({"width":width,"height":height,"request":text});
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
            Provider::Codex { effort } => codex::generate(&self.prompt, &schema, effort).await?,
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
            Provider::Agent(config) => agents::generate(&config, &self.prompt, &schema).await?,
        };
        self.preview(&text)
    }

    pub fn preview(self, text: &str) -> Result<Proposal> {
        Proposal::prepare(self.snapshot, text)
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
    json!({
        "palette":palette.iter().copied().take(256).map(hex).collect::<Vec<_>>(),
        "sample_spacing":stride,"active_layer_runs":runs,"selection_bounds":selection,
        "frame":editor.active_frame()+1,"frame_count":editor.frame_count(),
        "duration_ms":editor.frame_duration(editor.active_frame()).ok()
    })
}
