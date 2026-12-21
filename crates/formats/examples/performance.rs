//! Run with `cargo run --locked --release -p pixelforge-formats --example performance`.
//! CPU and in-memory codec timings exclude the UI, GPU and filesystem.

use pixelforge_engine::{Cel, Command, Edit, Editor, Point, Rgba};
use pixelforge_formats::{Result, load_pxf, save_pxf};
use std::collections::BTreeMap;
use std::io::Cursor;
use std::time::{Duration, Instant};

const SAMPLES: usize = 7;
const FRAMES: usize = 16;
const STROKES: i32 = 64;
const SKY: Rgba = [20, 40, 80, 255];
const WATER: Rgba = [44, 110, 144, 255];
const GLOW: Rgba = [200, 200, 200, 128];
const LIGHT: Rgba = [255, 228, 152, 255];
const PALETTE: [Rgba; 4] = [SKY, WATER, GLOW, LIGHT];

fn scene() -> Result<Editor> {
    let mut editor = Editor::new(Cel::new(256, 256, Point::default())?);
    editor.apply(&[Command::Fill {
        at: Point::default(),
        color: SKY,
        tolerance: 0,
    }])?;
    editor.edit(&Edit::AddLayer)?;
    editor.apply(&[Command::Rectangle {
        from: Point::new(0, 160),
        to: Point::new(255, 255),
        color: WATER,
        filled: true,
    }])?;
    editor.edit(&Edit::AddLayer)?;
    editor.apply(&[Command::Ellipse {
        from: Point::new(48, 48),
        to: Point::new(208, 208),
        color: GLOW,
        filled: true,
    }])?;
    editor.edit(&Edit::AddLayer)?;
    editor.apply(&[Command::Rectangle {
        from: Point::new(4, 24),
        to: Point::new(11, 31),
        color: LIGHT,
        filled: true,
    }])?;
    Ok(editor)
}

fn run(mut record: impl FnMut(&'static str, Duration)) -> Result<usize> {
    let mut editor = scene()?;
    let start = Instant::now();
    for frame in 1..FRAMES {
        editor.edit(&Edit::DuplicateFrame)?;
        editor.edit(&Edit::MovePixels(Point::new(16, 0)))?;
        editor.edit(&Edit::SetDuration(100 + frame as u32))?;
    }
    record("Animate (duplicate, move, retime)", start.elapsed());
    assert_eq!(editor.frame_count(), FRAMES);
    editor.select_frame(0)?;
    let original = editor.project();

    let start = Instant::now();
    for row in 0..STROKES {
        editor.apply(&[Command::Line {
            from: Point::new(0, 255 - row),
            to: Point::new(255, 192 + row),
            color: if row % 2 == 0 { LIGHT } else { GLOW },
        }])?;
    }
    record("Draw strokes", start.elapsed());
    assert_eq!(editor.cel().get(Point::new(0, 255)), Some(LIGHT));
    let edited = editor.project();

    let start = Instant::now();
    for _ in 0..STROKES {
        assert!(editor.undo());
    }
    record("Undo strokes", start.elapsed());
    assert!(editor.project() == original, "undo changed the original");
    let start = Instant::now();
    for _ in 0..STROKES {
        assert!(editor.redo());
    }
    record("Redo strokes", start.elapsed());
    assert!(editor.project() == edited, "redo lost edits");

    let start = Instant::now();
    let active = editor.composite();
    record("Composite one frame", start.elapsed());
    assert_eq!(active.get(Point::new(128, 128)), Some([110, 120, 140, 255]));
    assert_eq!(active.get(Point::new(0, 160)), Some(WATER));
    let start = Instant::now();
    let frames = (0..FRAMES)
        .map(|index| editor.composite_frame(index))
        .collect::<Result<Vec<_>, _>>()?;
    record("Composite full animation", start.elapsed());
    assert!(frames[0] == active, "active frame composite differs");
    for (index, frame) in frames.iter().enumerate() {
        assert_eq!(editor.frame_duration(index)?, 100 + index as u32);
        let x = 4 + 16 * index as i32;
        assert_eq!(frame.get(Point::new(x, 24)), Some(LIGHT));
        assert_eq!(frame.get(Point::new(x - 1, 24)), Some(SKY));
    }

    let mut archive = Cursor::new(Vec::new());
    let start = Instant::now();
    save_pxf(&editor, &PALETTE, &mut archive)?;
    record("PXF save to memory", start.elapsed());
    let bytes = archive.into_inner();
    let start = Instant::now();
    let loaded = load_pxf(Cursor::new(&bytes))?;
    record("PXF load from memory", start.elapsed());
    assert!(
        loaded.editor.project() == edited,
        "PXF round trip lost data"
    );
    assert_eq!(loaded.palette, PALETTE);
    Ok(bytes.len())
}

fn main() -> Result<()> {
    if cfg!(debug_assertions) {
        eprintln!("Debug assertions enabled. Use --release for performance measurements.");
    }
    let size = run(|_, _| {})?;
    println!("256x256, 4 layers, {FRAMES} frames, {STROKES} strokes, {size} PXF bytes");
    println!("One warm-up, {SAMPLES} measured runs. Times are totals per operation group.");
    let mut samples = BTreeMap::<_, Vec<Duration>>::new();
    for _ in 0..SAMPLES {
        run(|name, elapsed| samples.entry(name).or_default().push(elapsed))?;
    }
    for (name, mut times) in samples {
        times.sort_unstable();
        println!(
            "{name:<34} median {:>10.3?}   range {:.3?} to {:.3?}",
            times[SAMPLES / 2],
            times[0],
            times[SAMPLES - 1]
        );
    }
    Ok(())
}
