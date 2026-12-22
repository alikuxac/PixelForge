use super::{Dialog, Replace};
use crate::{Document, PixelForgeApp};

impl PixelForgeApp {
    pub fn open_dialog(&mut self) {
        self.timeline.stop();
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Open project or import artwork")
            .add_filter("PixelForge, Pixelorama or PNG", &["pxf", "pxo", "png"])
            .pick_file()
        {
            self.request(Replace::Open(path));
        }
    }

    pub fn request(&mut self, action: Replace) {
        self.commit_duration();
        self.timeline.cel_opacity = None;
        self.gesture = None;
        self.opacity = None;
        self.timeline.stop();
        let confirm = match action {
            Replace::CloseTab(index) => {
                if self.documents.get(index).is_some_and(Document::dirty) {
                    self.activate_tab(index);
                    true
                } else {
                    false
                }
            }
            Replace::CloseWindow | Replace::Update => self.any_dirty(),
            Replace::New(_) | Replace::Open(_) => self.dirty(),
            Replace::OpenDialog => false,
        };
        if confirm {
            self.dialog = Some(Dialog::Confirm(action));
        } else {
            self.perform(action);
        }
    }

    #[allow(dead_code)]
    pub fn replace(&mut self, action: Replace) {
        self.request(action);
    }

    pub(super) fn perform(&mut self, action: Replace) {
        match action {
            Replace::New(size) => {
                let mut next = Document::new(size);
                next.colors = self.colors.fresh_document();
                self.install(next);
            }
            Replace::Open(path) => {
                if let Err(err) = self.open_path(&path) {
                    self.dialog = Some(Dialog::Notice(
                        "Could not open file".into(),
                        format!("{}\n{err:#}", path.display()),
                    ));
                }
            }
            Replace::OpenDialog => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Open project or import artwork")
                    .add_filter("PixelForge, Pixelorama or PNG", &["pxf", "pxo", "png"])
                    .pick_file()
                {
                    self.perform(Replace::Open(path));
                }
            }
            Replace::CloseTab(index) => {
                if index >= self.documents.len() {
                    return;
                }
                self.clear_recovery();
                let closing_active = index == self.active;
                self.documents.remove(index);
                if self.documents.is_empty() {
                    if let Some(message) = self.take_cleanup_warning() {
                        self.dialog = Some(Dialog::CloseWarning(message));
                    } else {
                        self.files.closing = true;
                    }
                    return;
                }
                if index < self.active {
                    self.active -= 1;
                } else if closing_active {
                    self.active = self.active.min(self.documents.len() - 1);
                }
                self.dialog = None;
            }
            Replace::CloseWindow => {
                self.clear_recovery();
                if let Some(message) = self.take_cleanup_warning() {
                    self.dialog = Some(Dialog::CloseWarning(message));
                } else {
                    self.files.closing = true;
                }
            }
            Replace::Update => {
                self.clear_recovery();
                let result = if let Some(message) = self.take_cleanup_warning() {
                    Err(message)
                } else {
                    self.updates.launch_update()
                };
                match result {
                    Ok(()) => self.files.closing = true,
                    Err(message) => {
                        self.dialog =
                            Some(Dialog::Notice("Could not start the update".into(), message))
                    }
                }
            }
        }
    }

    pub(super) fn install(&mut self, next: Document) {
        self.clear_recovery();
        self.sharing.close_session();
        #[cfg(feature = "builtin-ai")]
        {
            self.assistant = self.assistant.next_document();
        }
        if self.documents.len() == 1
            && self.documents[0].launch_canvas
            && !self.documents[0].dirty()
        {
            self.documents[0] = next;
            self.active = 0;
            self.dialog = None;
            return;
        }
        self.documents.push(next);
        self.active = self.documents.len() - 1;
        self.dialog = None;
    }

    pub(super) fn activate_tab(&mut self, index: usize) {
        if index >= self.documents.len() || index == self.active {
            return;
        }
        self.commit_duration();
        self.timeline.stop();
        self.timeline.cel_opacity = None;
        self.gesture = None;
        self.opacity = None;
        self.clear_recovery();
        self.active = index;
        self.dialog = None;
    }
}
