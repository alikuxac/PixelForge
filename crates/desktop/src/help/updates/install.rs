//! Download and stage updates without touching the running application.
use super::{Channel, Release, platform};
use eframe::egui::{self, Ui};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

const MAX_DOWNLOAD: u64 = 256 * 1024 * 1024;
const WINDOWS_HELPER: &str = include_str!("../../../../../scripts/Apply-DesktopUpdate.ps1");
const MAC_HELPER: &str = include_str!("../../../../../scripts/Apply-DesktopUpdate.sh");

#[derive(Debug)]
struct Destination {
    mode: &'static str,
    target: PathBuf,
    executable: PathBuf,
}

impl Destination {
    fn current(channel: Channel) -> Result<Self, String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let directory = exe
            .parent()
            .ok_or("Cannot locate the application folder.")?;
        if cfg!(windows) {
            let protected = ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"]
                .into_iter()
                .filter_map(std::env::var_os)
                .map(PathBuf::from)
                .any(|root| {
                    directory
                        .to_string_lossy()
                        .to_lowercase()
                        .starts_with(&format!(
                            "{}\\",
                            root.to_string_lossy().trim_end_matches('\\').to_lowercase()
                        ))
                });
            if protected {
                let name = if channel == Channel::Stable {
                    "PixelForge"
                } else {
                    "PixelForge Development"
                };
                // The MSI keeps each edition in the Program Files directory for this architecture.
                if !matches!(
                    directory.file_name().and_then(|n| n.to_str()),
                    Some("PixelForge" | "PixelForge Development")
                ) {
                    return Err(
                        "Use the installer download to update this custom installation.".into(),
                    );
                }
                let target = directory
                    .parent()
                    .ok_or("Cannot locate Program Files.")?
                    .join(name);
                return Ok(Self {
                    mode: "msi",
                    executable: target.join("pixelforge.exe"),
                    target,
                });
            }
            return Ok(Self {
                mode: "portable",
                target: directory.to_owned(),
                executable: exe,
            });
        }
        if cfg!(target_os = "macos") {
            let bundle = directory
                .parent()
                .filter(|p| p.ends_with("Contents"))
                .and_then(Path::parent)
                .filter(|p| p.extension().is_some_and(|e| e == "app"))
                .ok_or("Automatic updates require PixelForge to run from its app bundle.")?;
            return Ok(Self {
                mode: "app",
                target: bundle.to_owned(),
                executable: exe,
            });
        }
        Err("Automatic updates are available on Windows and macOS.".into())
    }
}

struct Download {
    url: String,
    name: String,
    checksum_url: String,
    destination: Destination,
    payload_name: String,
}

impl Download {
    fn new(release: &Release, repo: &str, channel: Channel) -> Result<Self, String> {
        let destination = Destination::current(channel)?;
        let platform = platform(std::env::consts::OS, std::env::consts::ARCH)
            .ok_or("No build is available for this system.")?;
        let extension = if destination.mode == "msi" {
            "msi"
        } else {
            "zip"
        };
        let url = release
            .download(repo, channel, platform, extension)
            .ok_or("The update package is not available yet.")?;
        let name = url.rsplit('/').next().expect("asset name").to_owned();
        let sums = if channel == Channel::Stable {
            "SHA256SUMS.txt"
        } else {
            "SHA256SUMS-development.txt"
        };
        if !release.assets.iter().any(|name| name == sums) {
            return Err(
                "This release has no update checksum. Use the release page instead.".into(),
            );
        }
        let checksum_url = format!(
            "https://github.com/{repo}/releases/download/{}/{sums}",
            release.tag
        );
        let payload_name = if cfg!(target_os = "macos") {
            if channel == Channel::Stable {
                "PixelForge.app".into()
            } else {
                "PixelForge Development.app".into()
            }
        } else {
            name.trim_end_matches(".zip").to_owned()
        };
        Ok(Self {
            url,
            name,
            checksum_url,
            destination,
            payload_name,
        })
    }
}

fn checksum(manifest: &str, name: &str) -> Result<String, String> {
    let mut matches = manifest.lines().filter_map(|line| {
        let (hash, file) = line.split_once("  ")?;
        (file == name && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| hash.to_ascii_lowercase())
    });
    let digest = matches
        .next()
        .ok_or("No valid checksum for this package.")?;
    if matches.next().is_some() {
        return Err("The package checksum is ambiguous.".into());
    }
    Ok(digest)
}

fn hex_digest(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn extract(archive: &Path, directory: &Path) -> Result<(), String> {
    let mut zip = zip::ZipArchive::new(fs::File::open(archive).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    if zip.len() > 4096 {
        return Err("Too many files in the update archive.".into());
    }
    let mut total = 0u64;
    let mut names = std::collections::HashSet::new();
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(|e| e.to_string())?;
        if entry.name().contains(['\\', ':']) {
            return Err("Unsafe path in the update archive.".into());
        }
        let enclosed = entry
            .enclosed_name()
            .ok_or("Unsafe path in the update archive.")?;
        if enclosed.as_os_str().is_empty()
            || !names.insert(enclosed.clone())
            || entry.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000)
            || enclosed
                .components()
                .any(|p| p.as_os_str().to_string_lossy().contains(['\\', ':']))
        {
            return Err("Unsafe or duplicate file in the update archive.".into());
        }
        total = total
            .checked_add(entry.size())
            .filter(|v| *v <= 1024 * 1024 * 1024)
            .ok_or("The unpacked update is too large.")?;
        let path = directory.join(enclosed);
        if entry.is_dir() {
            fs::create_dir_all(path).map_err(|e| e.to_string())?;
        } else {
            fs::create_dir_all(path.parent().expect("enclosed file has a parent"))
                .map_err(|e| e.to_string())?;
            let mut output = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .map_err(|e| e.to_string())?;
            let expected = entry.size();
            if io::copy(&mut (&mut entry).take(expected + 1), &mut output)
                .map_err(|e| e.to_string())?
                != expected
            {
                return Err("Incomplete file in the update archive.".into());
            }
            #[cfg(unix)]
            if let Some(mode) = entry.unix_mode() {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(path, fs::Permissions::from_mode(mode & 0o777))
                    .map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}

struct Prepared {
    workspace: Option<tempfile::TempDir>,
    destination: Destination,
    package: PathBuf,
    payload: PathBuf,
}

// Windows canonicalize returns verbatim paths. PowerShell 5.1's path cmdlets
// need drive/UNC paths even though Rust's file APIs accept the verbatim form.
fn helper_path(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        let mut components = path.components();
        if let Some(Component::Prefix(prefix)) = components.next() {
            let mut result = match prefix.kind() {
                Prefix::VerbatimDisk(drive) => PathBuf::from(format!("{}:\\", drive as char)),
                Prefix::VerbatimUNC(server, share) => {
                    let mut unc = std::ffi::OsString::from(r"\\");
                    unc.push(server);
                    unc.push(r"\");
                    unc.push(share);
                    PathBuf::from(unc)
                }
                _ => return path.to_owned(),
            };
            for component in components {
                if component != Component::RootDir {
                    result.push(component.as_os_str());
                }
            }
            return result;
        }
    }
    path.to_owned()
}

async fn prepare(
    download: Download,
    progress: Arc<AtomicU64>,
    ctx: egui::Context,
) -> Result<Prepared, String> {
    let temporary_root = fs::canonicalize(std::env::temp_dir()).map_err(|e| e.to_string())?;
    let workspace = tempfile::Builder::new()
        .prefix("pixelforge-update-")
        .tempdir_in(temporary_root)
        .map_err(|e| e.to_string())?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(180))
        .user_agent(concat!("PixelForge/", env!("CARGO_PKG_VERSION")))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let url = attempt.url();
            if attempt.previous().len() >= 5 {
                attempt.error("Too many download redirects")
            } else if url.scheme() == "https"
                && url
                    .host_str()
                    .is_some_and(|h| h == "github.com" || h.ends_with(".githubusercontent.com"))
            {
                attempt.follow()
            } else {
                attempt.error("Unexpected download host")
            }
        }))
        .build()
        .map_err(|e| e.to_string())?;
    let mut response = client
        .get(&download.checksum_url)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?;
    let mut manifest = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        if manifest.len() + chunk.len() > 1_048_576 {
            return Err("The checksum file is too large.".into());
        }
        manifest.extend_from_slice(&chunk);
    }
    let expected = checksum(
        std::str::from_utf8(&manifest).map_err(|_| "Invalid checksum file.")?,
        &download.name,
    )?;
    let package = workspace.path().join(&download.name);
    let mut file = fs::File::create(&package).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut bytes = 0u64;
    let mut response = client
        .get(&download.url)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?;
    if response.content_length().is_some_and(|n| n > MAX_DOWNLOAD) {
        return Err("The update package is too large.".into());
    }
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        bytes += chunk.len() as u64;
        if bytes > MAX_DOWNLOAD {
            return Err("The update package is too large.".into());
        }
        file.write_all(&chunk).map_err(|e| e.to_string())?;
        hash.update(&chunk);
        progress.store(bytes, Ordering::Relaxed);
        ctx.request_repaint();
    }
    file.sync_all().map_err(|e| e.to_string())?;
    drop(file);
    if hex_digest(&hash.finalize()) != expected {
        return Err(
            "Update checksum did not match. Nothing was installed; try downloading again.".into(),
        );
    }
    let payload = workspace
        .path()
        .join("payload")
        .join(&download.payload_name);
    if download.destination.mode != "msi" {
        extract(&package, &workspace.path().join("payload"))?;
        let binary = if download.destination.mode == "app" {
            "Contents/MacOS/pixelforge"
        } else {
            "pixelforge.exe"
        };
        let bridge = if download.destination.mode == "app" {
            "Contents/MacOS/pixelforge-mcp"
        } else {
            "pixelforge-mcp.exe"
        };
        if !payload.join(binary).is_file() || !payload.join(bridge).is_file() {
            return Err("The update is missing application files.".into());
        }
        if download.destination.mode == "app"
            && !Command::new("/usr/bin/codesign")
                .args(["--verify", "--deep", "--strict"])
                .arg(&payload)
                .status()
                .map_err(|e| e.to_string())?
                .success()
        {
            return Err("The Mac application signature check failed.".into());
        }
    }
    Ok(Prepared {
        workspace: Some(workspace),
        destination: download.destination,
        package,
        payload,
    })
}

impl Prepared {
    fn command(&self, error_file: &Path, pid: u32) -> Result<Command, String> {
        let stage = self
            .workspace
            .as_ref()
            .ok_or("The update was already started.")?
            .path();
        let ready = stage.join("ready");
        let mut command;
        if cfg!(windows) {
            let script = stage.join("Apply-DesktopUpdate.ps1");
            fs::write(&script, WINDOWS_HELPER).map_err(|e| e.to_string())?;
            let plan = stage.join("plan.json");
            let previous = std::env::current_exe().map_err(|e| e.to_string())?;
            let json = serde_json::json!({ "pid": pid, "stage": helper_path(stage),
                "target": helper_path(&self.destination.target),
                "executable": helper_path(&self.destination.executable),
                "previous_executable": helper_path(&previous), "mode": self.destination.mode,
                "package": helper_path(&self.package), "payload": helper_path(&self.payload),
                "error_file": helper_path(error_file), "ready": helper_path(&ready) });
            fs::write(&plan, json.to_string()).map_err(|e| e.to_string())?;
            command = Command::new("powershell.exe");
            command
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-File",
                ])
                .arg(helper_path(&script))
                .arg("-Plan")
                .arg(helper_path(&plan));
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                command.creation_flags(0x08000000);
            }
        } else if cfg!(target_os = "macos") {
            let script = stage.join("Apply-DesktopUpdate.sh");
            fs::write(&script, MAC_HELPER).map_err(|e| e.to_string())?;
            command = Command::new("/bin/sh");
            command
                .arg(script)
                .arg(pid.to_string())
                .arg(stage)
                .arg(&self.destination.target)
                .arg(&self.payload)
                .arg(error_file);
        } else {
            return Err("Automatic updates are unavailable on this platform.".into());
        }
        Ok(command)
    }

    fn launch(&mut self, error_file: &Path) -> Result<(), String> {
        let stage = self
            .workspace
            .as_ref()
            .ok_or("The update was already started.")?
            .path();
        let ready = stage.join("ready");
        let _ = fs::remove_file(&ready);
        let mut command = self.command(error_file, std::process::id())?;
        command
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        let mut child = command.spawn().map_err(|e| e.to_string())?;
        let started = Instant::now();
        while !ready.is_file() {
            if child.try_wait().map_err(|e| e.to_string())?.is_some()
                || started.elapsed() > Duration::from_secs(8)
            {
                let _ = child.kill();
                return Err("The update helper could not start. PixelForge is still running; try again or use the release download.".into());
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        // The helper now owns cleanup and waits for this app to exit before applying anything.
        let _ = self.workspace.take().expect("prepared workspace").keep();
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Installer {
    pending: Option<mpsc::Receiver<Result<Prepared, String>>>,
    prepared: Option<Prepared>,
    progress: Arc<AtomicU64>,
    message: Option<String>,
    requested: bool,
}

impl Installer {
    pub(super) fn busy(&self) -> bool {
        self.pending.is_some() || self.prepared.is_some()
    }

    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }

    pub(super) fn start(
        &mut self,
        release: &Release,
        repo: &str,
        channel: Channel,
        ctx: &egui::Context,
    ) {
        let download = match Download::new(release, repo, channel) {
            Ok(download) => download,
            Err(message) => {
                self.message = Some(message);
                return;
            }
        };
        let (tx, rx) = mpsc::channel();
        self.progress = Arc::default();
        self.message = None;
        let progress = self.progress.clone();
        let ctx = ctx.clone();
        let worker = std::thread::Builder::new()
            .name("update-download".into())
            .spawn(move || {
                let result = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|e| e.to_string())
                    .and_then(|rt| rt.block_on(prepare(download, progress, ctx.clone())));
                let _ = tx.send(result);
                ctx.request_repaint();
            });
        match worker {
            Ok(_) => self.pending = Some(rx),
            Err(e) => self.message = Some(e.to_string()),
        }
    }

    pub(super) fn ui(&mut self, ui: &mut Ui) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(Ok(update)) => {
                    self.prepared = Some(update);
                    self.pending = None;
                }
                Ok(Err(message)) => {
                    self.message = Some(message);
                    self.pending = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.message = Some("The update download was interrupted.".into());
                    self.pending = None;
                }
                Err(mpsc::TryRecvError::Empty) => (),
            }
        }
        if self.pending.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(format!(
                    "Downloading and verifying… {:.1} MB",
                    self.progress.load(Ordering::Relaxed) as f64 / 1_048_576.
                ));
            });
            if ui.button("Cancel download").clicked() {
                self.reset();
            }
        }
        if self.prepared.is_some() {
            ui.label("Update verified and ready. Your projects and settings will be kept.");
            if ui.button("Restart and update").clicked() {
                self.requested = true;
            }
        }
        if let Some(message) = &self.message {
            ui.colored_label(ui.visuals().error_fg_color, message);
        }
    }

    pub(super) fn take_requested(&mut self) -> bool {
        std::mem::take(&mut self.requested)
    }

    pub(super) fn load_error(&mut self, path: &Path) {
        if fs::metadata(path).is_ok_and(|m| m.len() <= 8192)
            && let Ok(message) = fs::read_to_string(path)
        {
            self.message = Some(message);
            let _ = fs::remove_file(path);
        }
    }

    pub(super) fn launch(&mut self) -> Result<(), String> {
        let error_file = crate::recovery::directory()
            .map_err(|e| e.to_string())?
            .parent()
            .expect("Recovery has a parent")
            .join("update-error.txt");
        self.prepared
            .as_mut()
            .ok_or("Download and verify an update first.")?
            .launch(&error_file)
    }
}

#[cfg(test)]
mod tests;
