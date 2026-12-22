# PixelForge 0.0.1 roadmap

## Overview

PixelForge is a Rust pixel-art editor for Windows x64, Windows x86 (32-bit), and macOS on Apple silicon and Intel. Manual editing works offline. External AI assistants connect through opt-in Model Context Protocol (MCP) sharing. The built-in assistant can also connect to installed agents through ACP or an explicit CLI command.

## 1. Core editor

The dark workspace places custom tool icons and selection transforms on the left, colors and layers on the right, and a frame timeline below the canvas. The status bar shows coordinates, left and right tool assignments and save state. **F4** toggles panels and timeline. **F1** opens shortcuts. macOS uses **Cmd** where this guide says **Ctrl**.

| Feature | 0.0.1 |
|---|---|
| Drawing | Pencil, eraser, paint bucket, eyedropper, lines and shapes |
| Canvas | Pixel-perfect zoom, pan, grid, symmetry and transparency |
| Selection | Rectangle, magic wand, move, resize, rotate and flip |
| Layers | Create, duplicate, reorder, merge, lock, change visibility and adjust opacity |
| Animation | Frames, playback, onion skinning, frame durations and tags |
| Colors | Independent mouse colors, HSV picker, alpha controls, RGB/RGBA hex input, Studio, Lagoon and Ember presets, project swatches |
| History | Undo, redo and automatic recovery |
| Controls | Independent left and right mouse button tools and familiar shortcuts |
| Export | PNG, sprite sheets and animated GIF |
| Help | Keyboard shortcuts, About with version and architecture, manual GitHub release checks |

Import `.pxo` projects from [Pixelorama](https://github.com/Orama-Interactive/Pixelorama) (PXO versions 7 and 8). PixelForge preserves editable RGBA layers, animation timing and off-canvas pixels. It keeps each cel's dimensions and signed offset so artwork outside the canvas stays editable. It identifies unsupported features during import and leaves the original file intact. Saved projects use the native `.pxf` format.

## 2. Built-in AI assistant

The assistant is enabled in default builds but starts disabled in the panel. It supports the Codex app server, API-compatible HTTP endpoints, ACP agents and explicit CLI agents. MCP uses the shared command schema and proposal validator independently.

A collapsible chat panel handles natural-language edits. Artists can request:

- "Draw a 16×16 healing potion using my current palette."
- "Create four frames of a flickering campfire."
- "Add a one-pixel dark outline around the selected sprite."
- "Replace the blue colors with a sunset palette."
- "Duplicate this frame and move the character two pixels upward."

### Providers

- Use the [Codex CLI app server](https://developers.openai.com/codex/app-server/) with the user's existing sign-in and a structured output schema for editing commands.
- Support OpenAI-compatible Chat Completions endpoints, including local models. **Connect** and **Refresh** request the model list without sharing artwork. Users can filter long lists by model ID or type an ID when listing fails.
- Accept compatible API URLs without a predefined model, including older Kilo Code exports with an `apiConfigs` map. Users connect and choose the model later.
- **Detect agents** checks known settings paths for Kilo Code, OpenCode, Codex, Pi, Continue, Claude Code and Gemini CLI. **Import file…** previews one JSON, JSONC or TOML file. Import only compatible provider metadata. Keys, commands and variable references stay untouched. The tool explains unsupported native protocols and keeps Codex on its active CLI defaults.
- **Remember** saves one API URL and model for next time. **Forget** removes the saved connection. **Save key** and **Forget key** manage credentials separately.

Providers return structured commands to the shared editing engine. PixelForge validates commands and renders a preview before modifying the document. It shows **Accept** and **Reject** controls. An accepted batch applies as one undoable edit. The editor stays fully usable offline with AI disabled.

## 3. MCP integration

PixelForge owns live documents and undo history. Both transports use the [official Rust MCP SDK](https://github.com/modelcontextprotocol/rust-sdk) and expose the same six tools after the artist shares a document.

- **Streamable HTTP** runs on a free localhost port alongside the bridge by default (default `4417`, ephemeral fallback if taken). **Copy URL** and **Copy token** give the session address and the value for `Authorization: Bearer <token>`. Stopping sharing closes the endpoint and invalidates the token.
- **Stdio bridge only** keeps the HTTP port closed. Clients launch `pixelforge-mcp.exe` on Windows or `pixelforge-mcp` inside the macOS app bundle. The bridge uses a local Windows named pipe or a private per-user Unix socket on macOS.
- **Hide window** pauses playback while sharing and recovery continue. Click the Windows tray or macOS menu bar icon to return. Proposals wait for the artist's review, even while hidden.

| MCP tool | Purpose |
|---|---|
| `list_documents` | List explicitly shared projects |
| `inspect_document` | Read canvas, layer, frame and palette information |
| `render_preview` | Retrieve a PNG preview |
| `get_selection` | Inspect selected pixels |
| `propose_edits` | Submit drawing and animation commands for review and return a proposal ID |
| `proposal_status` | Check whether a proposal is pending, accepted, rejected or outdated |

Sharing is opt-in per document. PixelForge requires in-editor approval for external edits. It checks the document revision before applying a proposal and rejects it if the artist changed the document since inspection.

## 4. Technical architecture

| Component | Technology |
|---|---|
| Language | Rust 2024 edition |
| Desktop interface | egui and eframe |
| Rendering | wgpu with DirectX 12 on Windows, Metal on macOS, nearest-neighbor sampling |
| Pixel engine | Custom Rust RGBA buffers and integer drawing algorithms |
| Async processing | Tokio |
| Deferred AI integration | Codex app server, reqwest and Serde |
| MCP | Official `rmcp` SDK |
| Project storage | Versioned ZIP archive containing JSON metadata and lossless pixel data |

A Cargo workspace separates the editing engine, rendering, desktop interface, file formats, AI providers and MCP bridge. The editing engine stays portable for future desktop ports.

Manual edits, AI proposals and MCP requests route through the same command engine for consistent validation, rendering, previews and undo history.

External MCP clients manage their own providers and can forward shared artwork. PixelForge warns the artist before sharing. The deferred assistant keeps its own credential storage separate.

## 5. Implementation roadmap

| Phase | Deliverable |
|---|---|
| 1 | Rust workspace, canvas renderer and drawing engine |
| 2 | Desktop interface, pixel tools, selections and layers |
| 3 | Animation timeline, project storage, imports and exports |
| 4 | Built-in AI assistant, installed-agent discovery and edit previews |
| 5 | MCP server and live editor integration |
| 6 | Performance testing, recovery, documentation and portable Windows packaging |
| 7 | Windows x86 and macOS support, installers, custom icons, color controls, shortcut guide and manual updates |
| 8 | Local HTTP sharing and tray controls. Agent profile import and model listing are deferred. |

## 6. Acceptance tests

- [x] Draw, animate, save and reopen a multilayer sprite without pixel loss.
- [x] Verify that undo and redo restore exact pixel values.
- [x] Import supported Pixelorama projects and compare rendered frames and timing against the originals. Move off-canvas artwork back into view and verify its pixels.
- [x] Verify that the disabled AI assistant leaves the inspector and MCP session intact, including at 820×560.
- [x] Keep the built-in providers out of default builds. Test the retained source separately with `cargo test --workspace --all-features --locked`.
- [x] Connect Codex through MCP, inspect a shared unsaved project, retrieve a preview and propose changes for approval.
- [ ] When the built-in assistant resumes development, validate live provider calls and credential storage on each platform.
- [x] Verify that rejected, invalid and outdated MCP proposals leave the artwork unchanged.
- [ ] Measure drawing, undo, redo, compositing, animation and PXF performance in a release build and record the workload and results.
- [x] Simulate interrupted sessions, recover unsaved projects and palette edits, and verify that recovery protects the originals and skips active sessions.
- [x] Build Windows x64 and x86 ZIPs, MSI installers and a source ZIP. Check the installer payload against the portable files. Verify offline editing, MCP tools and native window launch for both architectures on a Windows x64 host.
- [x] Hide the native editor on Windows x64 and x86 builds, let it go idle, inspect a shared document over HTTP and confirm that a proposal waits for approval. Run the tray restore handler and check that the editor reappears with the artwork unchanged.
- [ ] Check the tray and menu bar icons with a physical click on each supported desktop.
- [x] Check the Rust workspace for Windows x86, Apple silicon and Intel Mac targets.
- [ ] Verify portable editing without Rust on clean Windows x64 and 32-bit Windows systems. Test MSI installation, upgrade and uninstall.
- [ ] Build and run both Mac packages on native Mac hosts. Exercise Metal rendering, shortcuts, recovery, MCP sharing and PKG installation.
- [ ] Verify update checks against the first public stable release of [alikuxac/PixelForge](https://github.com/alikuxac/PixelForge/releases).

## 7. Release scope

Use `development` for dev builds and `master` for stable releases. Dev packages use separate names and installer identities; stable CI requires the source commit to belong to `master`. The repository has no first commit yet, so `master` exists only after that reviewed commit.

See [Package releases](README.md#package-releases) for prerequisites, commands and checksums. On Windows, `scripts/Package-Windows.ps1 -Architecture both` builds x64 and x86 portable ZIPs, unsigned MSI installers and a source ZIP. On macOS, `scripts/Package-macOS.ps1` builds a portable ZIP containing an ad hoc signed app and an unsigned PKG for the host architecture. Developer ID signing and notarization are pending. Packaging runs manually, on branch pushes and on version tags.

**Help → Check for Updates…** remembers Stable or Beta (Dev), checks GitHub on request and offers **Download update → Restart and update**. It verifies SHA-256, asks to save artwork, applies updates after exit and relaunches. Windows portable updates preserve other files and roll back failed replacements. MSI upgrades keep the channel identity and accept successive builds at the same app version. Mac updates replace the app bundle with a rollback copy; native Mac acceptance remains pending. The workflow publishes complete immutable development prereleases and version-tagged stable releases after package and installation checks. Beta compares commit IDs, warns about bugs and links the repository's Issues tab. The top menu starts with File, Edit, View and Help.

Future work includes advanced tilemaps, 3D layers, audio synchronization, extensions, generative image models, `.pxo` export and Linux packaging.
