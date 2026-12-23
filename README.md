# PixelForge 0.0.1

Pixel-art editor for Windows and macOS. Draw, animate, save layered `.pxf` projects and export PNG, sprite sheets, animated GIFs and animated PNGs (APNG) — offline, no install of Rust or sign-in required. Connect an external AI assistant through MCP sharing when you choose to share a document.

**Heads up: every `0.x.x` release is beta.** Features can break between versions with no warning. Nothing is stable until `1.0.0`.

[![MIT License](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![dev: 0.0.1 beta](https://img.shields.io/badge/dev-0.0.1%20beta-blue)](https://github.com/alikuxac/PixelForge/tree/dev)
[![master: 0.0.1 stable](https://img.shields.io/badge/master-0.0.1%20stable-green)](https://github.com/alikuxac/PixelForge/tree/master)

## Install

Download from the [Releases page](https://github.com/alikuxac/PixelForge/releases):

| Platform | Installer | Portable |
|---|---|---|
| Windows 64-bit | `.msi` | `.zip` |
| Windows 32-bit | `.msi` | `.zip` |
| macOS Apple silicon | `.pkg` | `.zip` |
| macOS Intel | `.pkg` | `.zip` |

Development packages add `-development` to the filename and install as **PixelForge Development** alongside stable **PixelForge**.

On Windows, run the MSI to install for all users, or extract the ZIP and open `pixelforge.exe`. On macOS, the PKG installs to `/Applications`; extract the ZIP for a portable copy.

Installers are unsigned. Verify the SHA-256 digest against the release checksum before installing.

### Installer vs portable

**Installer (`.msi` / `.pkg`)** — installs the app system-wide with a Start menu entry (Windows) or `/Applications` (macOS). Good if you want PixelForge to feel like a normal installed app. Windows MSI upgrades keep your channel identity and accept successive builds at the same app version without uninstalling.

**Portable ZIP** — extract anywhere (a folder, a USB drive) and run `pixelforge.exe` directly. No installation, no system changes. Good for testing, trying both channels side by side, or running from a removable drive. Windows portable updates replace app files in place and roll back if a replacement fails.

**Development vs stable** — Dev packages carry `-development` in the filename and install as **PixelForge Development**, so they can sit next to stable **PixelForge** without conflict. Stable packages use the plain name and install as **PixelForge**.

Installers are unsigned. Verify the SHA-256 digest against the release checksum before installing.

## Start drawing

Tool icons and selection controls are on the left, colors and layers on the right. Grid, mirror and zoom controls sit above the canvas; the timeline is below it.

| Action | Controls |
|---|---|
| Start screen | Opens at launch: new project, open project, or a recent project (File > Start screen reopens it) |
| Language | **Language** menu: English, Tiếng Việt, 简体中文, 日本語, 한국어, Español, Français, Deutsch, Português, Русский. Starts in English each launch; the choice lasts for the session |
| Draw / erase / fill | `P` Pencil, `E` Eraser, `B` Bucket. Brush size (1-64 px) and fill/wand tolerance (0-255) are in the Tools panel |
| Draw a shape | Drag with `L` Line, `R` Rectangle, `O` Ellipse, `N` Gradient (left color to right color, Dither toggle in Tools) |
| Text | `U` Text, then type in the dialog and pick a scale 1-16 |
| Curve | `D` Curve: click the start and end of the chord, then click once more to bend it toward the pointer. Esc cancels |
| Polygon select | `H` Polygon select: click each vertex, then click the first vertex again or press Enter to close. Esc cancels |
| Paint select | `J` Paint select: drag to paint a selection mask with the current brush size |
| Crop canvas | Drag with `C` Crop, then `Enter` to apply or `Esc` to cancel |
| Mirror strokes | `Mirror X`, `Mirror Y` (both for four-way symmetry) |
| Tile mode | `T` repeats the canvas and wraps strokes across edges for seamless tiles |
| Reference image | File > Load reference image… shows a tracing overlay behind the artwork |
| Sample / swap colors | `I` Picker, `X` swap |
| Zoom / pan | Wheel or `+` / `−`; middle-drag or `Space` + left-drag; `Home` fits canvas |
| Undo / redo | `Ctrl+Z` / `Ctrl+Y` |
| Select all / deselect | `Ctrl+A` / `Ctrl+D` |
| Selection shapes | Drag with `M` Select, `Q` Ellipse select, `S` Lasso, or click with `W` Wand, `K` Color select |
| Selection combine | Panel buttons: replace, add (+), subtract (−), intersect (∩); Invert selection flips the mask over the canvas |
| Outline / replace color | Edit > Outline selection, Edit > Replace color |
| Image effects | Edit > Effects…: invert, desaturate, posterize, threshold, blur, sharpen, noise |
| Canvas size | Edit > Resize canvas… (anchor top-left, center or bottom-right) and Edit > Scale canvas… (integer factor 2-16) |
| Guides | View > Add vertical / horizontal guide; Clear guides removes them. Guides are display-only and never saved |
| Palette files | Palette menu ⋯: Import / Export palette (.gpl, .hex, .pal) |
| Cut / copy / paste | `Ctrl+X` / `Ctrl+C` / `Ctrl+V` |
| Add layer / frame | `Ctrl+Shift+N` / `F`; Layers also creates retained 3D and tilemap layers |
| 3D shape edit | `F5`: create a 3D layer, add cube/sphere/cylinder/plane objects, select and move/rotate/scale them |
| Tile properties | `F6`: create/convert a tilemap, choose/import tiles, paint center/peering terrain properties; Pencil places tiles, Eraser clears cells |
| Save / save as | `Ctrl+S` / `Ctrl+Shift+S` |
| Export PNG | `Ctrl+E` |
| Export animated PNG | File > Export animated PNG… (lossless, full alpha, per-frame delay) |
| Layer blend modes | Layers panel button cycles Normal, Multiply, Screen, Overlay, Darken, Lighten, Color Dodge, Color Burn, Difference, Exclusion |
| Clipping mask | Layers panel `clip` button clips the layer to the alpha of the layer below |
| Hide / restore panels | `F4` |

On macOS, use `Cmd` where this guide shows `Ctrl`.

## MCP sharing

Open **MCP** and click **Share this document** to let local MCP clients inspect the current document and propose edits. Sharing starts off and is opt-in. Clients can propose edits, but only you can Accept or Reject them in the MCP panel — unless you enable **Auto-accept proposals** for AI agent drawing sessions.

### Streamable HTTP

Leave **Stdio bridge only** unchecked. PixelForge starts a localhost-only HTTP server on a free port (default `4417`) with a per-session bearer token. Copy the URL and token into a trusted local MCP client.

### Stdio bridge

Check **Stdio bridge only** to use the local named pipe / Unix socket instead. `pixelforge-mcp.exe` ships next to the editor (inside `PixelForge.app/Contents/MacOS/` on macOS).

```
codex mcp add pixelforge -- "C:\path\to\pixelforge-mcp.exe"
```

## Recover unsaved work

PixelForge snapshots unsaved edits every 15 seconds to a local recovery folder. After an interruption, relaunch and choose **Recover** to open an untitled copy, or **Discard recovery file** to remove it.

## File formats

PixelForge opens and imports Pixelorama `.pxo` projects (PXO versions 7 and 8), preserving editable RGBA layers, animation timing and off-canvas pixels. Structured Pixelorama 3D/tilemap layers are not imported. It saves projects natively as `.pxf` and exports PNG, sprite sheets, animated GIF and animated PNG (APNG). Native PXF version 2 preserves retained scenes, tilemaps, terrain metadata and validated RGBA render caches; raster-only projects still use version 1. Existing version 1 projects remain readable.

## Build from source

Requires Rust 1.89+ and the workspace `Cargo.lock`:

```powershell
cargo run --locked -p pixelforge
```

Run checks:

```powershell
cargo fmt --all -- --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo build --workspace --locked
```

Packaging scripts are in `scripts/`. Use `-Channel development` for beta builds and `-Channel stable` for stable releases:

```powershell
.\scripts\Package-Windows.ps1 -Architecture both -Channel development
```

## Branches and releases

- **`dev`** — beta builds. Every green push publishes an immutable Beta (Dev) prerelease tagged `beta-<commit-SHA>`.
- **`master`** — stable builds. Matching `v*` tags publish stable releases.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for the development setup, branch model and release process. See [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) for community standards and [SECURITY.md](SECURITY.md) for vulnerability reporting.

## Drawing and navigation tools

The toolbox includes all 25 tools listed by Pixelorama v1.2.5: drawing, shapes,
text, seven selection tools, shading, isometric boxes, dedicated zoom and pan,
3D shape edit, and tile properties. Left and right mouse buttons can be assigned
independently. Shading preserves alpha; isometric boxes support outlines or shaded
faces. Drawing previews and accepted strokes use the command engine and remain
undoable.

Retained 3D layers support four CPU-rendered orthographic primitives, object
transforms, colors, visibility and camera controls. Tilemap layers support square
and rectangular grids, PNG tilesets, shared tile artwork and center/peering terrain
properties. Property drags preview before release, and strokes undo in one step.
Use **Rasterize layer** before raster effects, merge or canvas transforms; this
converts every frame and can itself be undone. Imported 3D meshes, custom
materials/lights, hexagonal tile grids and automatic terrain matching are outside
the current implementation.

See [the Pixelorama v1.2.5 tool comparison](docs/pixelorama-tool-parity.md) for
coverage, interaction differences, retained-layer behavior and implementation limits.

## Built-in AI assistant

The built-in AI assistant is included in default builds and starts disabled until the artist enables it. It supports the Codex app server, OpenAI-compatible APIs, installed ACP agents, and explicit CLI agents. MCP sharing works independently of the assistant.

Use **Load models** in the assistant or its settings to fetch the selected
provider's catalog, then choose a model and reasoning effort. Codex advertises
the effort levels supported by each model. ACP agents can advertise model and
thinking controls through session configuration. Catalog requests send no
artwork or editing prompt. Model and effort controls are also available beside
the conversation, and **Save settings** remembers the selection locally.

For compatible APIs that do not offer a catalog, enter a model name manually.
Generic CLI agents use their own documented arguments; insert `{model}` and
`{effort}` in separate argument entries to pass selections without a shell.
**Provider default** uses the installed agent's configured model. Selecting an
unsupported ACP option reports an error before an edit request is sent.

Artists can request natural-language edits such as:

- "Draw a 16×16 healing potion using my current palette."
- "Create four frames of a flickering campfire."
- "Add a one-pixel dark outline around the selected sprite."
- "Replace the blue colors with a sunset palette."

Proposed edits are validated before applying and each accepted batch applies as one undoable edit. Installed-agent mode uses the agent's own login through ACP or sends the bounded prompt to an explicitly configured CLI process. PixelForge never imports agent secrets or invokes commands through a shell. API credentials remain in the system credential store and can be forgotten at any time.

## Technical notes

- **Language:** Rust 2024 edition
- **Desktop interface:** egui and eframe
- **Rendering:** wgpu (DirectX 12 on Windows, Metal on macOS), nearest-neighbor sampling
- **Pixel engine:** custom Rust RGBA buffers and integer drawing algorithms
- **Async:** Tokio
- **MCP:** official Rust MCP SDK (`rmcp`), same seven tools over Streamable HTTP (localhost, default port `4417`) or stdio bridge
- **Project storage:** versioned ZIP archive with JSON metadata and lossless pixel data

External MCP clients manage their own providers and can forward shared artwork. PixelForge warns the artist before sharing; the deferred assistant keeps its own credential storage separate.

## Packaging and releases

- **`dev`** — beta builds. Every green push publishes an immutable Beta (Dev) prerelease tagged `beta-<commit-SHA>`.
- **`master`** — stable builds. Matching `v*` tags publish stable releases.
- **Windows:** `scripts/Package-Windows.ps1 -Architecture both` builds x64 and x86 portable ZIPs, unsigned MSI installers and a source ZIP. Dev packages install as **PixelForge Development** alongside stable **PixelForge**.
- **macOS:** `scripts/Package-macOS.ps1` builds a portable ZIP and an unsigned PKG for the host architecture. Developer ID signing and notarization are pending.
- **Updates:** **Help → Check for Updates…** remembers Stable or Beta (Dev), checks GitHub on request, verifies SHA-256, and offers to download, save artwork, apply after exit and relaunch.

Packaging runs manually and on version tags. Installers are unsigned — verify the SHA-256 digest against the release checksum before installing.

## Roadmap

PixelForge is at `0.0.1`. Everything here is subject to change before `1.0.0`.

| Area | Planned |
|---|---|
| Core editor | Start screen with recent projects, 10 UI languages, drawing, eraser, bucket, eyedropper, lines/shapes, zoom/pan/grid/mirror, selections (rectangle, ellipse, lasso, wand), crop, cut/copy/paste, tile mode, reference image, layers, animation frames/timing/tags, HSV/RGBA colors, brightness/contrast, color balance, undo/redo, recovery |
| Import / export | PXO import, PNG import, PNG/sprite sheet/GIF/APNG export, native `.pxf` save |
| Custom export | Output size/scale, canvas crop, background color, frame range and naming for PNG, sprite sheet and GIF (like Pixelorama) |
| Animation | Multiple frames, per-frame duration (ms), onion skin preview, tags/loops, playback controls, sprite sheet, GIF and APNG export |
| MCP sharing | Streamable HTTP (localhost, default `4417`) + stdio bridge, seven tools (including `export_custom`), opt-in per document, proposals wait for review |
| Auto-accept proposals | Apply AI/agent edits without manual Accept/Reject (toggle in MCP panel) |
| Deferred / not yet | Native image generation, Linux packaging and provider-specific tool extensions |

The full roadmap with acceptance checks lives in [PLAN.md](PLAN.md).

## License

MIT. See [LICENSE](LICENSE).
