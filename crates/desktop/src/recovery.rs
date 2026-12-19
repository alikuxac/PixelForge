//! Only the UI thread publishes or clears a draft. A worker may finish after a
//! save, undo or document change, but its temporary file cannot resurrect it.
use crate::{Dialog, PixelForgeApp};
use eframe::egui;
use pixelforge_engine::{Editor, Project, Rgba};
use pixelforge_formats::{Result, save_pxf};
use std::{
    env,
    fs::{self, File, TryLockError},
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime},
};
use tempfile::NamedTempFile;
use uuid::Uuid;

#[cfg(test)]
mod tests;

const INTERVAL: Duration = Duration::from_secs(15);
type SavePoint = (u64, usize);

pub(super) fn directory() -> io::Result<PathBuf> {
    #[cfg(windows)]
    let root = env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let root =
        env::var_os("HOME").map(|home| PathBuf::from(home).join("Library/Application Support"));
    #[cfg(not(any(windows, target_os = "macos")))]
    let root = env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")));
    root.filter(|path| path.is_absolute())
        .map(|root| root.join("PixelForge/Recovery"))
        .ok_or_else(|| io::Error::other("Could not locate the local application data folder"))
}

pub(super) struct Draft {
    path: PathBuf,
    // Replacing the PXF must not release the lock. The OS releases it on crash.
    _lock: File,
    modified: SystemTime,
}

impl Draft {
    fn managed_name(path: &Path) -> bool {
        path.file_name()
            .and_then(|name| name.to_str())
            .and_then(|s| s.strip_prefix("recovery-"))
            .and_then(|s| s.strip_suffix(".pxf"))
            .is_some_and(|id| Uuid::try_parse(id).is_ok())
    }

    fn claim(path: PathBuf) -> io::Result<Option<Self>> {
        let lock = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path.with_extension("lock"))?;
        match lock.try_lock() {
            Ok(()) => Ok(Some(Self {
                path,
                _lock: lock,
                modified: SystemTime::now(),
            })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(error)) => Err(error),
        }
    }

    pub fn description(&self) -> String {
        let minutes = self.modified.elapsed().unwrap_or_default().as_secs() / 60;
        let age = match minutes {
            0 => "less than a minute ago".to_string(),
            1 => "one minute ago".to_string(),
            _ => format!("{minutes} minutes ago"),
        };
        format!("Saved {age}\n{}", self.path.display())
    }

    fn discard(self) -> io::Result<()> {
        match fs::remove_file(&self.path) {
            Ok(()) => (),
            Err(error) if error.kind() == io::ErrorKind::NotFound => (),
            Err(error) => return Err(error),
        }
        fs::remove_file(self.path.with_extension("lock"))
    }
}

struct Pending {
    // Cleared immediately on save/discard, even if this worker is still busy.
    point: Option<SavePoint>,
    job: JoinHandle<Result<NamedTempFile>>,
}

fn encode(dir: &Path, project: Project, palette: Vec<Rgba>) -> Result<NamedTempFile> {
    let mut file = NamedTempFile::new_in(dir)?;
    let editor = Editor::from_project(project)?;
    {
        let mut writer = BufWriter::new(file.as_file_mut());
        save_pxf(&editor, &palette, &mut writer)?;
        writer.flush()?;
    }
    file.as_file().sync_all()?;
    Ok(file)
}

pub(super) struct Recovery {
    dir: PathBuf,
    candidates: Vec<(SystemTime, PathBuf)>,
    current: Option<Draft>,
    published: Option<SavePoint>,
    due: Option<Instant>,
    pending: Option<Pending>,
    warning: Option<String>,
    cleanup_warning: Option<String>,
    failed: bool,
}

impl Recovery {
    fn scan(dir: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&dir)?;
        let mut candidates = Vec::new();
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            if Draft::managed_name(&entry.path()) {
                // A running editor can discard its file while we enumerate.
                match entry.metadata() {
                    Ok(meta) if meta.is_file() => candidates.push((meta.modified()?, entry.path())),
                    Ok(_) => (),
                    Err(error) if error.kind() == io::ErrorKind::NotFound => (),
                    Err(error) => return Err(error),
                }
            }
        }
        candidates.sort_unstable();
        Ok(Self {
            dir,
            candidates,
            current: None,
            published: None,
            due: None,
            pending: None,
            warning: None,
            cleanup_warning: None,
            failed: false,
        })
    }

    fn prompt(&mut self) -> Option<Dialog> {
        while let Some((modified, path)) = self.candidates.pop() {
            match Draft::claim(path) {
                Ok(Some(mut draft)) => {
                    // Another editor may already have discarded it since the scan.
                    match fs::symlink_metadata(&draft.path) {
                        Ok(meta) if meta.is_file() => {
                            draft.modified = modified;
                            return Some(Dialog::Recover(draft));
                        }
                        Ok(_) => (),
                        Err(error) if error.kind() == io::ErrorKind::NotFound => {
                            let _ = fs::remove_file(draft.path.with_extension("lock"));
                        }
                        Err(error) => {
                            self.warning = Some(format!("Could not check a recovery file. {error}"))
                        }
                    }
                }
                Ok(None) => (),
                Err(error) => {
                    self.warning = Some(format!("Could not check a recovery file. {error}"))
                }
            }
        }
        None
    }

    fn clear(&mut self) {
        self.published = None;
        self.due = None;
        self.failed = false;
        if let Some(pending) = self.pending.as_mut() {
            pending.point = None;
        }
        if let Some(draft) = self.current.take() {
            let path = draft.path.clone();
            if let Err(error) = draft.discard() {
                self.cleanup_warning = Some(format!(
                    "PixelForge could not remove the recovery file. An older copy may be offered on the next launch.\n{}\n{error}",
                    path.display()
                ));
            }
        }
    }

    fn tick(
        &mut self,
        ctx: &egui::Context,
        now: Instant,
        point: Option<SavePoint>,
        editor: &Editor,
        palette: &[Rgba],
    ) -> Result<()> {
        if point.is_none() {
            self.clear();
        }
        if let Some(pending) = &self.pending {
            if !pending.job.is_finished() {
                ctx.request_repaint_after(Duration::from_millis(200));
                return Ok(());
            }
            let pending = self.pending.take().unwrap();
            if let Some(saved) = pending.point
                && point != self.published
            {
                let file = pending
                    .job
                    .join()
                    .map_err(|_| io::Error::other("Recovery worker stopped"))??;
                if self.current.is_none() {
                    let path = self.dir.join(format!("recovery-{}.pxf", Uuid::new_v4()));
                    self.current = Some(
                        Draft::claim(path)?
                            .ok_or_else(|| io::Error::other("Recovery file in use"))?,
                    );
                }
                file.persist(&self.current.as_ref().unwrap().path)?;
                self.published = Some(saved);
                self.failed = false;
            }
        }
        if point == self.published {
            self.due = None;
            return Ok(());
        }
        let due = *self.due.get_or_insert(now + INTERVAL);
        if now < due {
            ctx.request_repaint_after(due - now);
            return Ok(());
        }
        // Snapshot only when due. The immutable cel buffers remain shared.
        let project = editor.project();
        let palette = palette.to_vec();
        let dir = self.dir.clone();
        let job = thread::Builder::new()
            .name("recovery".into())
            .spawn(move || encode(&dir, project, palette))?;
        self.pending = Some(Pending { point, job });
        self.due = Some(now + INTERVAL);
        ctx.request_repaint_after(Duration::from_millis(200));
        Ok(())
    }
}

impl PixelForgeApp {
    pub(super) fn enable_recovery(&mut self, dir: io::Result<PathBuf>) {
        match dir.and_then(Recovery::scan) {
            Ok(mut recovery) => {
                self.dialog = recovery.prompt();
                self.recovery = Some(recovery);
            }
            Err(error) => {
                self.dialog = Some(Dialog::Notice(
                    "Automatic recovery unavailable".into(),
                    format!("Save your work manually. {error}"),
                ))
            }
        }
    }

    pub(super) fn is_recovery_path(&self, path: &Path) -> bool {
        let (Some(recovery), Some(parent)) = (&self.recovery, path.parent()) else {
            return false;
        };
        parent == recovery.dir
            || matches!((parent.canonicalize(), recovery.dir.canonicalize()), (Ok(a), Ok(b)) if a == b)
    }

    pub(super) fn more_drafts(&self) -> bool {
        self.recovery
            .as_ref()
            .is_some_and(|r| !r.candidates.is_empty())
    }

    pub(super) fn claim_recovery(&self, path: &Path) -> io::Result<Option<Draft>> {
        if !self.is_recovery_path(path) {
            return Ok(None);
        }
        if !fs::symlink_metadata(path)?.is_file() {
            return Err(io::Error::other("Choose a regular recovery file"));
        }
        // A file picker can supply different casing or an 8.3 alias on Windows.
        let path = path.canonicalize()?;
        if !Draft::managed_name(&path) {
            return Ok(None);
        }
        let draft = Draft::claim(path)?
            .ok_or_else(|| io::Error::other("This recovery file is already in use"))?;
        Ok(Some(draft))
    }

    pub(super) fn next_draft(&mut self, draft: Draft, discard: bool) {
        if discard && let Err(error) = draft.discard() {
            self.dialog = Some(Dialog::Notice(
                "Could not discard recovery file".into(),
                error.to_string(),
            ));
            return;
        }
        self.dialog = self.recovery.as_mut().and_then(Recovery::prompt);
    }

    pub(super) fn restore(&mut self, draft: Draft) -> Result<()> {
        self.open_document(&draft.path, true)?;
        let point = self.save_point();
        if let Some(recovery) = self.recovery.as_mut() {
            recovery.current = Some(draft);
            recovery.published = Some(point);
        }
        Ok(())
    }

    pub(super) fn take_cleanup_warning(&mut self) -> Option<String> {
        self.recovery.as_mut()?.cleanup_warning.take()
    }

    pub(super) fn clear_recovery(&mut self) {
        if let Some(recovery) = self.recovery.as_mut() {
            recovery.clear();
        }
    }

    pub(super) fn poll_recovery(&mut self, ctx: &egui::Context, now: Instant) {
        let closing = self.files.closing() || matches!(self.dialog, Some(Dialog::CloseWarning(_)));
        let point = (!closing && self.dirty()).then(|| self.save_point());
        let dialog_none = self.dialog.is_none();
        let gesture_none = self.gesture.is_none();
        if let Some(mut recovery) = self.recovery.take() {
            let editor = &self.editor;
            let custom = &self.colors.custom;
            if let Err(error) = recovery.tick(ctx, now, point, editor, custom) {
                if !recovery.failed {
                    recovery.warning = Some(format!(
                        "Could not update the recovery file. Save manually while PixelForge retries.\n{error:#}"
                    ));
                }
                recovery.failed = true;
                recovery.due = Some(now + INTERVAL);
                ctx.request_repaint_after(INTERVAL);
            }
            self.recovery = Some(recovery);
        }
        if dialog_none
            && gesture_none
            && let Some(recovery) = self.recovery.as_mut()
            && let Some(message) = recovery
                .cleanup_warning
                .take()
                .or_else(|| recovery.warning.take())
        {
            self.dialog = Some(Dialog::Notice("Automatic recovery".into(), message));
            ctx.request_repaint();
        }
    }
}
