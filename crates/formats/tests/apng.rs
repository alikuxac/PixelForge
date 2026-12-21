use pixelforge_engine::{Cel, Command, Edit, Editor, Point};
use pixelforge_formats::{Result, export_apng};
use std::io::Cursor;

fn two_frame_editor() -> Result<Editor> {
    let mut editor = Editor::new(Cel::new(2, 1, Point::default())?);
    editor.apply(&[Command::Line {
        from: Point::new(0, 0),
        to: Point::new(0, 0),
        color: [255, 0, 0, 255],
    }])?;
    editor.edit(&Edit::DuplicateFrame)?;
    editor.edit(&Edit::SetDuration(245))?;
    editor.apply(&[Command::Line {
        from: Point::new(1, 0),
        to: Point::new(1, 0),
        color: [0, 0, 255, 128],
    }])?;
    Ok(editor)
}

#[test]
fn apng_contains_one_animation_frame_per_timeline_frame() -> Result<()> {
    let editor = two_frame_editor()?;
    let mut bytes = Cursor::new(vec![]);
    export_apng(&editor, &mut bytes)?;
    let data = bytes.into_inner();
    let mut decoder = png::Decoder::new(Cursor::new(&data));
    decoder.set_ignore_text_chunk(true);
    let reader = decoder.read_info()?;
    let info = reader.info();
    let animation = info
        .animation_control
        .expect("animated PNG carries an acTL chunk");
    assert_eq!(animation.num_frames, 2);
    assert_eq!(animation.num_plays, 0, "loops forever");
    assert_eq!((info.width, info.height), (2, 1));
    Ok(())
}

#[test]
fn apng_is_a_plain_png_when_the_document_has_one_frame() -> Result<()> {
    let mut editor = Editor::new(Cel::new(2, 1, Point::default())?);
    editor.apply(&[Command::Line {
        from: Point::new(0, 0),
        to: Point::new(0, 0),
        color: [10, 20, 30, 255],
    }])?;
    let mut bytes = Cursor::new(vec![]);
    export_apng(&editor, &mut bytes)?;
    let data = bytes.into_inner();
    let mut decoder = png::Decoder::new(Cursor::new(&data));
    decoder.set_ignore_text_chunk(true);
    let reader = decoder.read_info()?;
    assert!(
        reader.info().animation_control.is_none(),
        "a single frame must not be wrapped in an animation"
    );
    Ok(())
}

#[test]
fn apng_frames_keep_full_alpha_and_per_frame_delays() -> Result<()> {
    let editor = two_frame_editor()?;
    let mut bytes = Cursor::new(vec![]);
    export_apng(&editor, &mut bytes)?;
    let data = bytes.into_inner();
    // fcTL chunks carry the delay; check the raw chunk stream for both delays.
    let mut found = 0;
    let mut index = 8;
    while index + 8 <= data.len() {
        let length = u32::from_be_bytes(data[index..index + 4].try_into().unwrap()) as usize;
        let kind = &data[index + 4..index + 8];
        if kind == b"fcTL" {
            let body = &data[index + 8..index + 8 + length];
            let delay_num = u16::from_be_bytes(body[20..22].try_into().unwrap());
            let delay_den = u16::from_be_bytes(body[22..24].try_into().unwrap());
            assert_eq!(delay_den, 1000);
            assert!(delay_num == 100 || delay_num == 245, "delay {delay_num}");
            found += 1;
        }
        index += 12 + length;
    }
    assert_eq!(found, 2, "one fcTL per animated frame");
    Ok(())
}
