use super::*;

#[test]
fn pending_duration_is_committed_before_window_close_or_frame_navigation() {
    let mut app = PixelForgeApp::new([1, 1]);
    app.timeline.duration = Some(280);
    let ctx = egui::Context::default();
    let mut input = egui::RawInput::default();
    input
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap()
        .events
        .push(egui::ViewportEvent::Close);
    let _ = ctx.run(input, |ctx| app.show(ctx));
    assert!(matches!(
        app.dialog,
        Some(Dialog::Confirm(crate::files::Replace::CloseWindow))
    ));
    assert_eq!(app.editor.frame_duration(0), Ok(280));
    app.dialog = None;
    app.apply(Edit::AddFrame);
    app.timeline.duration = Some(390);
    app.step_frame(false);
    assert_eq!(app.editor.frame_duration(1), Ok(390));
    assert_eq!(app.editor.frame_duration(0), Ok(280));
}

#[test]
fn tagged_playback_obeys_each_duration_and_wraps_after_stalls() {
    let mut app = PixelForgeApp::new([1, 1]);
    for duration in [123, 250, 99] {
        app.apply(Edit::AddFrame);
        app.apply(Edit::SetDuration(duration));
    }
    app.apply(Edit::AddTag(Tag {
        name: "Loop".into(),
        from: 1,
        to: 2,
    }));
    app.timeline.loop_tag = Some(0);
    app.toggle_playback();
    let clock = app.timeline.playback.as_mut().unwrap();
    assert_eq!(clock.at(10.), (1, Duration::from_millis(123)));
    assert_eq!(clock.at(10.122), (1, Duration::from_millis(1)));
    assert_eq!(clock.at(10.123), (2, Duration::from_millis(250)));
    assert_eq!(clock.at(10.373), (1, Duration::from_millis(123)));
    assert_eq!(clock.at(383.2), (2, Duration::from_millis(173)));
    app.apply(Edit::DeleteFrame);
    assert!(!app.timeline.playing());
}
