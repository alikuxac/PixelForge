# Changelog

## Unreleased

- Add Shading, Isometric Box, Zoom and Pan tools for RGBA pixel layers, compared
  against Pixelorama v1.2.5. Drawing supports preview, selection, mirroring, tile
  mode and undo; navigation does not change the document.
- Expose shading proposals to the built-in assistant and MCP clients through the
  same validation, preview and artist review flow.
- Add retained 3D Shape Edit and Tile Properties tools, completing the 25 toolbar
  entries in Pixelorama v1.2.5. CPU orthographic 3D supports cubes, spheres,
  cylinders and planes with object/camera controls; tilemaps support square and
  rectangular grids, shared tiles, PNG tilesets and center/peering terrain metadata.
- Preserve scenes, tilemaps and terrain properties in native PXF version 2 with
  validated lossless render caches. Raster-only projects remain version 1.
  Structured edits support preview, undo, per-frame data, AI/MCP proposals and
  explicit all-frame rasterization.
- Add provider model catalogs and model/effort controls to the assistant, with
  saved selections and supported reasoning effort choices for Codex.
- Document exact feature limits: four orthographic primitives, no imported meshes
  or custom material/light stack; terrain property painting without an autotile
  solver or hexagonal grids.

## [0.0.1] — 2026-12-17

Initial release.

Core features:
- Draw, erase, fill, lines and shapes on pixel canvas
- Animation with frames, per-frame duration, onion skin preview and tags/loops
- Save layered `.pxf` projects and export PNG, sprite sheets and animated GIF
- Import Pixelorama `.pxo` (versions 7 and 8) and PNG
- MCP sharing with Streamable HTTP (localhost, default port `4417`) and stdio bridge — six edit tools
- Undo/redo and automatic recovery of unsaved work

## Branches

- **`dev`** — beta builds (0.x.x), tagged `beta-<commit-SHA>`
- **`master`** — stable releases, tagged `v*`
