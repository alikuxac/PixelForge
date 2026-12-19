//! Windows may suppress WM_PAINT for hidden windows. Forward eframe's scheduled
//! wake-ups directly while hidden so the editor can service both MCP transports,
//! restore from the tray and write recovery files without an idle polling timer.
use eframe::{AppCreator, NativeOptions, UserEvent};
use std::{cell::Cell, time::Instant};
use winit::{
    application::ApplicationHandler,
    event::{DeviceEvent, DeviceId, StartCause, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::WindowId,
};

thread_local!(static HIDDEN: Cell<bool> = const { Cell::new(false) });

pub(super) fn hidden(value: bool) {
    HIDDEN.set(value);
}

pub(super) fn run_native(
    name: &str,
    mut options: NativeOptions,
    create: AppCreator<'_>,
) -> eframe::Result {
    let mut builder = EventLoop::<UserEvent>::with_user_event();
    if let Some(hook) = options.event_loop_builder.take() {
        hook(&mut builder);
    }
    let events = builder.build()?;
    // create_native keeps its startup error private. Preserve the launch error
    // dialog even if graphics initialization exits before calling the creator.
    let ready = Cell::new(false);
    let create: AppCreator<'_> = Box::new(|cc| {
        let editor = create(cc)?;
        ready.set(true);
        Ok(editor)
    });
    let inner = eframe::create_native(name, options, create, &events);
    let mut app = EditorLoop {
        inner,
        root: None,
        wake: None,
    };
    events.run_app(&mut app)?;
    if !ready.get() {
        return Err(eframe::Error::AppCreation(
            "The editor closed before initialization finished.".into(),
        ));
    }
    Ok(())
}

struct EditorLoop<'a> {
    inner: eframe::EframeWinitApplication<'a>,
    root: Option<WindowId>,
    wake: Option<Instant>,
}

impl ApplicationHandler<UserEvent> for EditorLoop<'_> {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        self.inner.resumed(events);
    }

    fn window_event(&mut self, events: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        // PixelForge has a single native viewport.
        self.root.get_or_insert(id);
        let was_hidden = HIDDEN.get();
        self.inner.window_event(events, id, event);
        if !was_hidden && HIDDEN.get() {
            self.wake = Some(Instant::now());
        }
    }

    fn user_event(&mut self, events: &ActiveEventLoop, event: UserEvent) {
        if HIDDEN.get() {
            let UserEvent::RequestRepaint { when, .. } = event;
            self.wake = Some(self.wake.map_or(when, |next| next.min(when)));
        } else {
            self.inner.user_event(events, event);
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        self.inner.about_to_wait(events);
        if !HIDDEN.get() || events.exiting() {
            self.wake = None;
            return;
        }
        if let Some(id) = self.root
            && self.wake.is_some_and(|time| time <= Instant::now())
        {
            self.wake = None;
            self.inner
                .window_event(events, id, WindowEvent::RedrawRequested);
        }
        if HIDDEN.get() {
            events.set_control_flow(self.wake.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
        }
    }

    fn new_events(&mut self, events: &ActiveEventLoop, cause: StartCause) {
        self.inner.new_events(events, cause);
    }

    fn device_event(&mut self, events: &ActiveEventLoop, id: DeviceId, event: DeviceEvent) {
        self.inner.device_event(events, id, event);
    }

    fn suspended(&mut self, events: &ActiveEventLoop) {
        self.inner.suspended(events);
    }

    fn exiting(&mut self, events: &ActiveEventLoop) {
        self.inner.exiting(events);
    }
}
