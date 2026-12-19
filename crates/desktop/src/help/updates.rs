//! Release channels and their platform-specific GitHub downloads.
use super::{BUILD_COMMIT, CHANNEL, REPOSITORY, VERSION, beta_notice};
use crate::panels::{ACCENT, MINT};
use eframe::egui::{self, Ui};
use semver::Version;
use serde_json::Value;
use std::{fs, io::Write, path::PathBuf, sync::mpsc, time::Duration};

mod install;
#[cfg(test)]
mod tests;

const PLACEHOLDER: &str = "OWNER/REPOSITORY";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Channel {
    Stable,
    Beta,
}

impl Channel {
    pub(super) fn installed() -> Self {
        if CHANNEL == "stable" {
            Self::Stable
        } else {
            Self::Beta
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Stable => "Stable",
            Self::Beta => "Beta (Dev)",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Beta => "development",
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        match key.trim() {
            "stable" => Some(Self::Stable),
            "development" => Some(Self::Beta),
            _ => None,
        }
    }

    fn endpoint(self, repo: &str, page: u8) -> String {
        let base = format!("https://api.github.com/repos/{repo}/releases");
        match self {
            Self::Stable => format!("{base}/latest"),
            Self::Beta => format!("{base}?per_page=30&page={page}"),
        }
    }
}

fn release_repo() -> &'static str {
    REPOSITORY.strip_prefix("https://github.com/").unwrap_or("")
}

fn valid_repo(repo: &str) -> bool {
    let Some((owner, name)) = repo.split_once('/') else {
        return false;
    };
    !repo.eq_ignore_ascii_case(PLACEHOLDER)
        && [owner, name].iter().all(|part| {
            !part.is_empty()
                && part.len() <= 100
                && !matches!(*part, "." | "..")
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_'))
        })
}

#[derive(Debug)]
struct Release {
    tag: String,
    version: Option<Version>,
    commit: Option<String>,
    published: String,
    assets: Vec<String>,
}

type Check = Result<Release, String>;

fn parse_release(data: &Value, channel: Channel, repo: &str) -> Check {
    if data["draft"] == true {
        return Err("This release is still a draft.".into());
    }
    let tag = data["tag_name"]
        .as_str()
        .ok_or("The release has no version tag.")?;
    let (version, commit) = match channel {
        Channel::Stable => {
            let version = Version::parse(tag.strip_prefix('v').unwrap_or(tag))
                .map_err(|_| "The stable release tag must look like v1.2.3.")?;
            if !version.pre.is_empty() || data["prerelease"] == true {
                return Err("There is no stable release to compare.".into());
            }
            (Some(version), None)
        }
        Channel::Beta => {
            let commit = tag
                .strip_prefix("beta-")
                .ok_or("Not a development build.")?;
            if data["prerelease"] != true
                || commit.len() != 40
                || !commit
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
                || data["target_commitish"].as_str() != Some(commit)
                || data["published_at"].as_str().is_none_or(str::is_empty)
            {
                return Err("Not a published development build.".into());
            }
            (None, Some(commit.to_owned()))
        }
    };
    let prefix = format!("https://github.com/{repo}/releases/download/{tag}/");
    let assets = data["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|asset| {
            let name = asset["name"].as_str()?;
            // Only expose uploaded files hosted by the selected repository.
            (asset["state"] == "uploaded"
                && asset["browser_download_url"].as_str()
                    == Some(format!("{prefix}{name}").as_str()))
            .then(|| name.to_owned())
        })
        .collect();
    Ok(Release {
        tag: tag.into(),
        version,
        commit,
        published: data["published_at"].as_str().unwrap_or("").into(),
        assets,
    })
}

fn latest_beta(data: &Value, repo: &str) -> Result<Option<Release>, String> {
    let releases = data
        .as_array()
        .ok_or("GitHub returned invalid release data.")?;
    Ok(releases
        .iter()
        .filter_map(|item| parse_release(item, Channel::Beta, repo).ok())
        .max_by(|a, b| a.published.cmp(&b.published)))
}

fn platform(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("windows", "x86_64") => Some("windows-x64"),
        ("windows", "x86") => Some("windows-x86"),
        ("macos", "aarch64") => Some("macos-arm64"),
        ("macos", "x86_64") => Some("macos-x64"),
        _ => None,
    }
}

impl Release {
    fn needs_update(
        &self,
        selected: Channel,
        installed: Channel,
        version: &Version,
        commit: &str,
    ) -> bool {
        selected != installed
            || match &self.version {
                Some(latest) => latest.cmp_precedence(version).is_gt(),
                None => self.commit.as_deref() != Some(commit),
            }
    }

    fn url(&self, repo: &str) -> String {
        format!("https://github.com/{repo}/releases/tag/{}", self.tag)
    }

    fn download(
        &self,
        repo: &str,
        channel: Channel,
        platform: &str,
        extension: &str,
    ) -> Option<String> {
        let suffix = match channel {
            Channel::Stable => format!("-{platform}.{extension}"),
            Channel::Beta => format!("-development-{platform}.{extension}"),
        };
        self.assets
            .iter()
            .find(|name| {
                name.strip_prefix("PixelForge-")
                    .and_then(|v| v.strip_suffix(&suffix))
                    .and_then(|v| Version::parse(v).ok())
                    .is_some_and(|v| {
                        v.pre.is_empty()
                            && self.version.as_ref().is_none_or(|version| *version == v)
                    })
            })
            .map(|name| {
                format!(
                    "https://github.com/{repo}/releases/download/{}/{name}",
                    self.tag
                )
            })
    }

    fn status(
        &self,
        selected: Channel,
        installed: Channel,
        version: &Version,
        commit: &str,
    ) -> String {
        if let Some(latest) = &self.version {
            if installed != selected {
                format!("Switch to Stable {latest}.")
            } else if latest.cmp_precedence(version).is_gt() {
                format!("PixelForge {latest} is available.")
            } else {
                format!("You’re up to date. Latest stable is {latest}.")
            }
        } else {
            let sha = self.commit.as_deref().expect("validated Beta commit");
            if installed == selected && sha == commit {
                format!("You’re up to date. Beta build {} is installed.", &sha[..7])
            } else {
                format!("Beta build {} is available.", &sha[..7])
            }
        }
    }
}

async fn request(client: &reqwest::Client, url: String, channel: Channel) -> Result<Value, String> {
    let mut response = client
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|_| "Could not reach GitHub. Check your connection and try again.")?;
    match response.status().as_u16() {
        200 => (),
        404 => {
            return Err(format!(
                "No public {} release found. Check the source or try again after a build is published.",
                channel.label()
            ));
        }
        403 | 429 => return Err("GitHub declined the request. Try again later.".into()),
        code => return Err(format!("GitHub returned HTTP {code}. Try again later.")),
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "Incomplete response from GitHub.")?
    {
        if bytes.len() + chunk.len() > 1_048_576 {
            return Err("Release information was too large.".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| "GitHub returned invalid release data.".into())
}

async fn fetch(repo: &str, channel: Channel) -> Check {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("PixelForge/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| "Could not start the HTTPS client.")?;
    if channel == Channel::Stable {
        return parse_release(
            &request(&client, channel.endpoint(repo, 1), channel).await?,
            channel,
            repo,
        );
    }
    // GitHub lists recent releases first. Skip stable releases and other previews.
    for page in 1..=10 {
        let data = request(&client, channel.endpoint(repo, page), channel).await?;
        if let Some(release) = latest_beta(&data, repo)? {
            return Ok(release);
        }
        if data.as_array().is_none_or(|a| a.len() < 30) {
            break;
        }
    }
    Err("No public Beta build from development is available yet. Try again after the packaging workflow succeeds.".into())
}

pub struct Updates {
    repo: String,
    channel: Channel,
    preferences: Option<PathBuf>,
    preference_error: Option<String>,
    pending: Option<mpsc::Receiver<Check>>,
    result: Option<Check>,
    installer: install::Installer,
    pub(crate) auto_check: bool,
    pub(crate) auto_check_done: bool,
}

impl Default for Updates {
    fn default() -> Self {
        let repo = std::env::var("PIXELFORGE_UPDATE_REPO").unwrap_or_else(|_| {
            option_env!("PIXELFORGE_UPDATE_REPO")
                .unwrap_or_else(release_repo)
                .to_owned()
        });
        Self {
            repo: if repo == PLACEHOLDER {
                String::new()
            } else {
                repo
            },
            channel: Channel::installed(),
            preferences: None,
            preference_error: None,
            pending: None,
            result: None,
            installer: install::Installer::default(),
            auto_check: false,
            auto_check_done: false,
        }
    }
}

impl Updates {
    pub(crate) fn load_preferences(&mut self) {
        if let Ok(path) = crate::recovery::directory() {
            self.load_from(
                path.parent()
                    .expect("Recovery has a parent")
                    .join("update-channel"),
            );
        } else {
            self.preference_error =
                Some("The update channel can only be changed for this session.".into());
        }
    }

    fn load_from(&mut self, path: PathBuf) {
        self.installer
            .load_error(&path.with_file_name("update-error.txt"));
        if fs::metadata(&path).is_ok_and(|m| m.len() <= 32)
            && let Ok(key) = fs::read_to_string(&path)
            && let Some(channel) = Channel::from_key(&key)
        {
            self.channel = channel;
        }
        // Load auto-check preference from a sibling file.
        let auto_path = path.with_file_name("update-autocheck");
        self.preferences = Some(path);
        if fs::metadata(&auto_path).is_ok_and(|m| m.len() <= 32)
            && let Ok(key) = fs::read_to_string(&auto_path)
        {
            self.auto_check = key.trim() == "1" || key.trim().eq_ignore_ascii_case("true");
        }
    }

    fn reset_check(&mut self) {
        // Dropping the old receiver prevents a stale source/channel result replacing this one.
        self.pending = None;
        self.result = None;
        self.installer.reset();
    }

    fn set_channel(&mut self, channel: Channel) {
        if self.channel == channel {
            return;
        }
        self.channel = channel;
        self.reset_check();
        if let Some(path) = &self.preferences {
            let save = || -> std::io::Result<()> {
                let directory = path.parent().expect("preference file has a parent");
                fs::create_dir_all(directory)?;
                let mut file = tempfile::NamedTempFile::new_in(directory)?;
                file.write_all(channel.key().as_bytes())?;
                file.persist(path)?;
                Ok(())
            };
            self.preference_error = save()
                .err()
                .map(|_| "Could not save the channel. Your choice applies to this session.".into());
        }
    }

    pub(crate) fn start(&mut self, ctx: &egui::Context) {
        if self.pending.is_some() || self.installer.busy() || !valid_repo(&self.repo) {
            return;
        }
        let repo = self.repo.clone();
        let channel = self.channel;
        let (tx, rx) = mpsc::channel();
        let repaint = ctx.clone();
        self.result = None;
        let worker = std::thread::Builder::new()
            .name("release-check".into())
            .spawn(move || {
                let result = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|e| e.to_string())
                    .and_then(|rt| {
                        rt.block_on(async {
                            tokio::time::timeout(Duration::from_secs(25), fetch(&repo, channel))
                                .await
                                .unwrap_or_else(|_| {
                                    Err("The release check timed out. Try again later.".into())
                                })
                        })
                    });
                let _ = tx.send(result);
                repaint.request_repaint();
            });
        match worker {
            Ok(_) => self.pending = Some(rx),
            Err(error) => self.result = Some(Err(error.to_string())),
        }
    }

    fn poll(&mut self) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(result) => self.result = Some(result),
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.result = Some(Err("The check was interrupted.".into()))
                }
                Err(mpsc::TryRecvError::Empty) => return,
            }
            self.pending = None;
        }
    }

    pub(super) fn ui(&mut self, ui: &mut Ui) {
        self.poll();
        ui.heading("Updates & release channel");
        ui.label(format!(
            "Installed   {VERSION} · {}",
            Channel::installed().label()
        ));
        if !BUILD_COMMIT.is_empty() {
            ui.small(format!("Build {}", &BUILD_COMMIT[..7]));
        }
        ui.separator();
        let details_height = if self.installer.busy() { 205. } else { 290. };
        egui::ScrollArea::vertical().max_height(details_height).show(ui, |ui| {
            ui.label("Release channel");
            let mut selected = self.channel;
            ui.horizontal(|ui| {
                ui.radio_value(&mut selected, Channel::Stable, "Stable");
                ui.radio_value(&mut selected, Channel::Beta, "Beta (Dev)");
            });
            self.set_channel(selected);
            ui.small(match self.channel {
                Channel::Stable => "Latest stable release from master.",
                Channel::Beta => "Latest successful build from development.",
            });
            if self.channel == Channel::Beta || Channel::installed() == Channel::Beta { beta_notice(ui); }
            if let Some(error) = &self.preference_error { ui.colored_label(ACCENT, error); }
            ui.separator();
            let label = ui.label("GitHub repository for this session");
            if ui.add(egui::TextEdit::singleline(&mut self.repo).desired_width(f32::INFINITY)
                .hint_text(PLACEHOLDER).char_limit(201)).labelled_by(label.id).changed()
            { self.reset_check(); }
            if !valid_repo(&self.repo) {
                ui.colored_label(ACCENT, if self.repo.is_empty() { "Update source is not configured." }
                    else { "Enter a valid GitHub owner/repository." });
            }
            if self.pending.is_some() {
                ui.horizontal(|ui| { ui.spinner(); ui.label("Checking GitHub Releases…"); });
            }
            ui.separator();
            if ui
                .checkbox(&mut self.auto_check, "Automatically check for updates on startup")
                .changed()
            {
                let auto_path = self
                    .preferences
                    .as_deref()
                    .expect("preferences path is set")
                    .with_file_name("update-autocheck");
                let directory = auto_path.parent().expect("preference file has a parent").to_path_buf();
                let save = || -> std::io::Result<()> {
                    fs::create_dir_all(&directory)?;
                    let mut file = tempfile::NamedTempFile::new_in(&directory)?;
                    file.write_all(if self.auto_check { b"1" } else { b"0" })?;
                    file.persist(auto_path.clone())?;
                    Ok(())
                };
                if save().is_err() {
                    self.preference_error =
                        Some("Could not save auto-check preference. Applies to this session.".into());
                }
            }
            if let Some(result) = &self.result {
                match result {
                    Ok(release) => {
                        ui.colored_label(MINT, release.status(self.channel, Channel::installed(),
                            &Version::parse(VERSION).expect("Cargo semantic version"), BUILD_COMMIT));
                        if let Some(platform) = platform(std::env::consts::OS, std::env::consts::ARCH) {
                            let extension = if cfg!(windows) { "msi" } else { "pkg" };
                            let installer = release.download(&self.repo, self.channel, platform, extension);
                            let portable = release.download(&self.repo, self.channel, platform, "zip");
                            if installer.is_none() && portable.is_none() {
                                ui.label("No download for this system is attached to this release yet.");
                            }
                            ui.horizontal_wrapped(|ui| {
                                if let Some(url) = installer { ui.hyperlink_to("Download installer", url); }
                                if let Some(url) = portable { ui.hyperlink_to("Download portable ZIP", url); }
                            });
                        }
                        ui.hyperlink_to("View release and downloads", release.url(&self.repo));
                        if release.needs_update(self.channel, Channel::installed(), &Version::parse(VERSION).expect("Cargo semantic version"), BUILD_COMMIT)
                            && !self.installer.busy() && ui.button("Download update").clicked() {
                            self.installer.start(release, &self.repo, self.channel, ui.ctx());
                        }
                    }
                    Err(message) => { ui.colored_label(ui.visuals().error_fg_color, message); }
                }
            }
        });
        self.installer.ui(ui);
        ui.separator();
        ui.small(
            "Download, then restart to update. Your projects and settings are kept. Checks run only on request.",
        );
        if ui
            .add_enabled(
                valid_repo(&self.repo) && self.pending.is_none() && !self.installer.busy(),
                egui::Button::new("Check now"),
            )
            .clicked()
        {
            self.start(ui.ctx());
        }
    }

    pub(crate) fn take_install_requested(&mut self) -> bool {
        self.installer.take_requested()
    }

    pub(crate) fn launch_update(&mut self) -> Result<(), String> {
        self.installer.launch()
    }
}
