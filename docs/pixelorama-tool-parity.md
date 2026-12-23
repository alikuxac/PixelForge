# Pixelorama tool comparison

Reference checked on December 22, 2026: the official GitHub latest-release API
returned **Pixelorama v1.2.5**, published at **2026-12-22T15:59:32Z**. The comparison
uses that release's toolbar declaration, rather than the moving main branch.

- Release: https://github.com/Orama-Interactive/Pixelorama/releases/tag/v1.2.5
- Toolbar: https://github.com/Orama-Interactive/Pixelorama/blob/v1.2.5/src/Autoload/Tools.gd
- Shading: https://github.com/Orama-Interactive/Pixelorama/blob/v1.2.5/src/Tools/DesignTools/Shading.gd
- Isometric box: https://github.com/Orama-Interactive/Pixelorama/blob/v1.2.5/src/Tools/DesignTools/IsometricBoxTool.gd

PixelForge offers all 25 toolbar tools in that release, including retained 3D
and tilemap layers. Presence of a tool does not imply every Pixelorama option
is implemented; the supported layer models and limits are described below.

| Pixelorama tool | PixelForge tool |
| --- | --- |
| Rectangular Selection | Select |
| Elliptical Selection | Ellipse select |
| Polygonal Selection | Polygon select |
| Select By Color | Color select |
| Magic Wand | Wand |
| Lasso / Free Select | Lasso |
| Select by Drawing | Paint select |
| Crop | Crop |
| Move | Move |
| Zoom | Zoom (added) |
| Pan | Pan (added) |
| Text | Text |
| Color Picker | Picker |
| Pencil | Pencil |
| Eraser | Eraser |
| Bucket | Bucket |
| Gradient | Gradient |
| Shading | Shading (added) |
| Line | Line |
| Curve | Curve |
| Rectangle | Rectangle |
| Ellipse | Ellipse |
| Isometric Box | Isometric box (added) |
| 3D Shape Edit | 3D shape edit (added) |
| Tiles Property Painter | Tile properties (added) |

## New tool behavior

Shading lightens or darkens existing pixels by a chosen percentage. It preserves
alpha and skips fully transparent pixels. A continuous stroke shades each touched
pixel once, including brush overlaps and mirror intersections. A new stroke can
shade the same pixels again. This implements Pixelorama's simple shading mode;
hue shifting and palette-ramp shading are not included.

The isometric box tool draws a box inside the drag bounds. Roof depth and side
shading are adjustable. Filled boxes have three colored faces; outlines use the
chosen drawing color. This uses a drag interaction rather than Pixelorama's
multi-point basis construction.

Both drawing tools preview through the existing command engine and commit one
undoable edit on release. They honor selection masks, mirroring and tile mode,
and cannot edit hidden or locked layers. AI and MCP clients can propose shading
through `shade` and `tiled_shade` operations with the same validation and review.

Zoom uses the assigned primary button to zoom in and secondary button to zoom
out, centered on the pointer. Pan drags the view with its assigned button. These
tools also work while the active layer is hidden or locked and do not create
document edits. Wheel zoom, middle-button pan and Space-drag remain available.

## Retained 3D layers

Choose **3D layer** in Layers or **New 3D layer** in the **3D shape edit** tool
(`F5`). Add a cube, sphere, cylinder or plane. Click an object to select it,
then drag to move, rotate or scale; numeric controls also edit its position,
rotation, size, color and visibility. Camera controls set orthographic yaw,
pitch, zoom and screen offset. Property controls preview while dragging and
apply through the command engine on release.

The CPU renderer clips primitives to the canvas, resolves depth, and composites
partial alpha. Each scene supports at most 64 objects, with bounded geometry and
render work. This is a four-primitive orthographic editor. Imported meshes,
perspective cameras, custom materials, editable lights and Pixelorama's complete
3D stack are not implemented.

Objects and camera settings belong to each frame. New and duplicate frames
retain the active scene; later edits affect the active frame. Duplicating a
layer preserves its scenes across every frame.

## Tilemap layers and terrain properties

Choose **Tilemap layer** in Layers, or use **New tilemap layer** / **Convert layer
to tiles** in **Tile properties** (`F6`). Conversion extracts and deduplicates
RGBA tiles across every frame while preserving the visible image. Square and
rectangular tile grids are supported. Add a solid-color tile, import a PNG
tileset, or edit the selected tile's pixels. Pencil places selected tiles and
Eraser clears cells. Cells support horizontal and vertical flips; transpose is
available for square tiles.

Create named, colored terrains, then paint a tile's center and peering properties
on the canvas or its 3-by-3 property grid. Modes enable corners and sides, sides
only, or corners only; each includes the center. The secondary terrain tool or
**Erase terrain** removes a property. Overlays show cell borders and terrain
colors, including while a stroke is being previewed. This edits terrain metadata;
automatic neighbor matching, an autotile solver, hexagonal and isometric tile
grids are not implemented.

Tile artwork, names, terrain definitions, peering properties and mode are shared
by the layer across frames. Painting properties on one instance updates every
instance of that tile. Cells, cell transforms, grid dimensions and offset belong
to each frame. New frames retain the tileset with empty cells; duplicate frames
retain the cells. Changes that leave another frame with invalid tile references
are rejected atomically.

## Persistence and editing limits

Native `.pxf` version 2 stores structured scenes, tilemaps and their lossless RGBA
render caches. Tile artwork uses a bounded, indexed binary stream, while names,
cells and other metadata keep the existing 32 MiB manifest limit. Files containing
only raster layers remain version 1, and existing
version 1 files still open. Loading validates retained data, consistent layer
types across frames, shared tilesets and exact agreement with regenerated
caches. PXO import continues to support RGBA pixel layers; it does not import
Pixelorama's structured 3D or tilemap data.

Structured edits use the same validation, preview, artist review and undo engine
as raster tools. Hidden or locked layers cannot be changed. AI and MCP proposals
can create layers, set scenes or tilemaps, paint tile cells or terrain properties,
convert raster layers to tiles, and explicitly rasterize a layer.
With **Share artwork** enabled, AI requests include bounded retained content
alongside the pixel samples. Without that consent only the active layer type
is disclosed. Opted-in MCP inspection includes bounded active retained content;
large tilemap samples report their original indices and truncation explicitly.

**Rasterize layer** converts every frame of the layer to editable RGBA while
preserving the rendered pixels; undo restores the structured data. Direct raster
effects, selection transforms, merge, crop, canvas resize and canvas scale require
rasterization first when they affect a structured layer. No retained data is
silently discarded.

The existing pixel and history limits also apply. A tileset has at most
16,777,216 stored pixels; retained model data is limited to 128 MiB per document.
Scene regeneration and tilemap rendering share a 64-million-work-unit limit per
batch and across the retained document. Oversized edits fail before acceptance.
