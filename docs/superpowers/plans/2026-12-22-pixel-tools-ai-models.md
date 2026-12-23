# Pixel tools and AI model selection

The artist requested the missing tools from the latest Pixelorama, improved AI
model and effort selection, and one reviewable change set. Do not stage or commit
any work until the artist approves it. Existing untracked `.perch/` is unrelated.

## Reference and scope

GitHub's official latest-release endpoint returned Pixelorama v1.2.5, published
2026-12-22T15:59:32Z. Its `src/Autoload/Tools.gd` declares 25 tools. PixelForge
already implements 19, including curve, polygon selection and paint selection.

Implement the four missing tools compatible with PixelForge's RGBA pixel layers:
Shading, Isometric Box, Zoom and Pan. Pixelorama's 3D Shape Edit and Tiles Property
Painter require retained 3D scenes and tilemap layers respectively. Record those
model differences explicitly; do not present raster substitutes as those tools.

## Work and validation

- [x] Add validated shading commands with alpha preservation, selection and tile
  behavior through the existing engine preview/apply/undo flow.
- [x] Add the four desktop tools, useful options, icons and nonconflicting
  shortcuts; preserve left/right assignment and existing navigation.
- [x] Add provider model catalogs and supported effort selection; ensure the
  selected values reach requests and survive save/restore.
- [x] Test stale model lists, unsupported effort, invalid inputs, preview/apply
  equality, undo, mirrored/tiled shading and pointer navigation.
- [x] Review diffs and document exact tool coverage and any remaining limits.
- [x] Run workspace tests, formatting, clippy, release build and packaged smoke
  checks. Leave every change uncommitted for artist review.

Work is split between the engine, desktop tools and assistant modules. Each
worker owns its module; integration and the full check suite are performed after
the changes are combined. No new dependency or version bump is required.

## Validation results

- `cargo test --workspace --locked --offline`: 502 passed, zero failed, one
  existing native desktop/DirectX integration test ignored as configured.
- `cargo fmt --all -- --check`: passed.
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`:
  passed.
- `cargo build --release --offline`: passed.
- `target/release/pixelforge.exe --smoke-test`: passed without opening a window.
- Installed Codex 0.171.0 answered initialize/model-list requests and returned
  two models with effort catalogs. No editing prompt or generation was sent.

Windows named-pipe tests and the live Codex catalog probe passed outside the
sandbox; the sandbox denies pipe access and access to Codex's state database.
Test/clippy runs disabled incremental compilation to avoid sandbox hard-link
fallback noise. The full test log is at
`target/pixel-tools-ai-validation-tests.log` (ignored build output).

Review also fixed tile-seam pointer continuity, even-brush shading mirrors, Pan
cancellation on Escape, and rendering visible tile repeats with constant mesh
count. Tool interactions and model selection have headless egui coverage; a live
provider editing request and an interactive GPU session were not run.

The working tree remains on its original `development` branch. No files are
staged or committed; the existing unrelated `.perch/` directory is untouched.
