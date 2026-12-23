# Structured layer tools implementation plan

The artist explicitly requested the two remaining tools after reviewing the
document-model limitation. This extends the existing authorized work, remains
on `development`, and must not stage or commit any files.

## Design

Store retained scene or tilemap data per cel alongside a derived RGBA cache.
Existing compositing, thumbnails, exports and review render that cache; every
structured edit validates and regenerates it through the engine. The native
format stores the retained data and reads existing raster-only projects.

3D Shape Edit selects depth-tested objects, previews drag transforms, and
provides numeric transforms, primitive creation/deletion and orthographic camera
controls. Deterministic CPU rendering keeps previews and exports identical.

Tiles Property Painter edits terrain center/neighbor bits on shared tile
definitions, as in the referenced Pixelorama source. A square-grid tilemap
editor supplies reusable tiles, cell placement, flips, transpose, terrain
definitions, visible property overlays, and raster-to-tilemap conversion.

Direct pixel edits on retained layers require explicit rasterization. Canvas
transforms or merging that cannot preserve retained semantics fail clearly and
atomically. Existing projects and earlier tool/AI changes must remain intact.

## Work

- [x] Engine: retained content, scene rasterization/hit testing, validated tile
  data and terrain painting, frame/layer lifecycle, undo/history budgets.
- [x] Formats: backward-compatible native persistence and corrupt-data checks.
- [x] Desktop: both assignable tools, create/convert layer actions, transform
  gestures, tile terrain painting, property overlays, camera and tile controls.
- [x] AI/MCP: structured proposals use the same validated command engine.
- [x] Tests: depth selection, preview/accept equality, terrain shared by repeated
  tiles, cancellation, locks, invalid atomicity and save/reopen fidelity.
- [x] Review all changes and update tool coverage and exact limitations.
- [x] Run fmt, workspace tests, clippy, offline release build and smoke test;
  leave the single combined change set uncommitted for artist review.

## Ownership

Engine integration/tilemap, scene renderer, native/AI integration and desktop
interaction are independent worker areas. Public data contracts are agreed
before implementation. Each worker tests its module; integration checks run on
the combined result. Source additions are ASCII and no dependencies are added.

## Review refinements

Native v2 keeps tile pixels in a separate indexed binary stream so large atlases
do not consume the JSON metadata budget. Readers check offsets, lengths, retained
data budgets and regenerated caches. Raster-only projects still use native v1.

Idle tile controls reuse their working allocation. Canvas overlays borrow tile
artwork and apply sparse preview overrides. Terrain picking and overlay regions
map through the same source pixel transforms, including uneven 3-by-3 bands.
Repeated-canvas strokes wrap each sampled pixel and stop collecting at the
engine batch limit. Esc clears both pending edits and cached working state.

## Final validation

On December 23, 2026, the complete combined change set passed formatting,
workspace tests (566 passed, zero failed, one existing interactive GPU test
ignored), workspace clippy with warnings denied, the desktop check without
default features, the locked offline release build and the release executable's
`--smoke-test`. Logs and the machine-readable results are under
`target/structured-layer-*.log` and `target/structured-layer-validation.json`.

The initial workspace run caught a layer action row overflowing at an
intermediate window size. Moving structured layer creation into the header
fixed the existing layout regression; the focused test and complete rerun
passed. No dependencies or version changes were introduced. No files were
staged and no commit was created.
