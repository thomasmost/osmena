//! Updates over the air, the shell's side: fetch the brand's manifest,
//! download and verify the newer build, and, when the user asks for the
//! restart, install it once this process is gone.
//!
//! The vocabulary (the manifest, the build order, `UpdateStatus`) is
//! `osmena_core::update`; the model carries the status, the chrome
//! draws it. This module owns the I/O: a thread per check that reports
//! through the event loop ([`crate::app::AppEvent::Update`]), the
//! `updates/` directory beside the profiles, and the installers.
//!
//! What "install" means per platform:
//! - **Windows:** the asset is the NSIS installer cargo-packager builds,
//!   which takes `/S` (silent; it stops a running copy of the browser,
//!   including other profiles' windows, and installs over the previous
//!   location). A hidden PowerShell waits for this process to exit, runs
//!   the installer, and starts the new build for the same profile.
//! - **macOS:** the asset is a zip of the application bundle. It is
//!   unpacked beside the download, the running bundle is moved aside
//!   (into the `updates/` directory) and the new one put in its place
//!   while the browser still runs (the process keeps its mapped files),
//!   and a shell waits for the exit and opens the new bundle for the same
//!   profile.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use osmena_core::Brand;
use osmena_core::update::{
    AvailableUpdate, BuildId, Channel, Manifest, UpdateSource, UpdateStatus, platform_key,
};
use sha2::{Digest, Sha256};
use winit::event_loop::EventLoopProxy;

use crate::app::AppEvent;

/// How long after the engine starts the first check runs: late enough
/// not to compete with the first page.
pub const FIRST_CHECK_DELAY: Duration = Duration::from_secs(15);
/// How often the browser checks while it runs.
pub const CHECK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
/// How often a download reports its progress, at most.
const PROGRESS_EVERY: Duration = Duration::from_millis(250);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(30);
/// A download that makes no progress for this long is given up.
const BODY_TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// The file, in the brand's data directory, that keeps what the user
/// chose about updates for the whole browser.
pub(crate) const CHOICE_NAME: &str = "update.toml";

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Choice {
    #[serde(default)]
    channel: Channel,
}

/// The update channel chosen for the browser whose data directory is
/// `brand_dir`: stable when nothing was chosen or the file cannot be
/// read as a choice.
pub(crate) fn read_channel(brand_dir: &Path) -> Channel {
    let path = brand_dir.join(CHOICE_NAME);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Channel::Stable,
        Err(e) => {
            log::warn!(
                "cannot read {}: {e}; following the stable channel",
                path.display()
            );
            return Channel::Stable;
        }
    };
    match toml::from_str::<Choice>(&text) {
        Ok(choice) => choice.channel,
        Err(e) => {
            log::warn!("{e} (in {}); following the stable channel", path.display());
            Channel::Stable
        }
    }
}

/// Keep `channel` as the browser's choice.
pub(crate) fn write_channel(brand_dir: &Path, channel: Channel) -> std::io::Result<()> {
    let text = toml::to_string(&Choice { channel }).map_err(std::io::Error::other)?;
    osmena_core::write_atomically(&brand_dir.join(CHOICE_NAME), &text)
}

/// The channel a request for `requested` leads to: the one asked for where
/// the brand has channels to choose from, stable where it has none (a brand
/// with one channel follows stable whatever it is asked).
pub(crate) fn followed_channel(requested: Channel, has_channels: bool) -> Channel {
    if has_channels {
        requested
    } else {
        Channel::Stable
    }
}

/// The channel the browser follows as it starts: the one kept in
/// `brand_dir`, for a brand that has channels to choose from.
pub(crate) fn channel_at_start(brand_dir: &Path, has_channels: bool) -> Channel {
    if has_channels {
        read_channel(brand_dir)
    } else {
        Channel::Stable
    }
}

/// The serials of the checks: each check takes the next, and the newest
/// one is the only check whose reports are current (`current_report`).
/// A change of channel retires a serial, so a check begun before it is
/// never current again, even when the channel comes back.
#[derive(Default)]
pub(crate) struct Checks(AtomicU64);

impl Checks {
    /// The serial of a check starting now.
    pub(crate) fn start(&self) -> u64 {
        self.0.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// Retire the newest serial: no check holds it, so nothing is current
    /// until the next check starts.
    pub(crate) fn retire(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }

    /// The newest serial handed out or retired.
    pub(crate) fn newest(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }

    /// Whether `check` is still the newest: no check started after it, and
    /// no change of channel retired the serial since. A check that is not
    /// current has nothing to report that the browser is waiting for.
    pub(crate) fn is_current(&self, check: u64) -> bool {
        self.newest() == check
    }
}

/// The error a check gives up with once a newer check or a change of
/// channel supersedes it. The shell drops its report, so no `Failed` shows.
const SUPERSEDED: &str = "the check was superseded by a newer one";

/// Everything a check needs, cloned into its thread. The clones share
/// one set of serials.
#[derive(Clone)]
pub struct Updater {
    source: UpdateSource,
    /// `--update-manifest`: read in place of the source's, for any channel.
    manifest_given: Option<String>,
    current: BuildId,
    /// `<brand data dir>/updates`: downloads, unpacked bundles, the
    /// bundle an update replaced.
    dir: PathBuf,
    user_agent: String,
    proxy: EventLoopProxy<AppEvent>,
    checks: Arc<Checks>,
}

impl Updater {
    /// `None` when the build cannot update itself (`Brand::can_update`):
    /// no build number (a local build) or no source. The override
    /// (`--update-manifest`) replaces the source's URL only.
    pub fn new(
        brand: &Brand,
        manifest_override: Option<&str>,
        updates_dir: PathBuf,
        proxy: EventLoopProxy<AppEvent>,
    ) -> Option<Updater> {
        let current = brand.build_id()?;
        let source = brand.updates?;
        Some(Updater {
            source,
            manifest_given: manifest_override.map(str::to_string),
            user_agent: format!(
                "{}/{} (build {}; {})",
                brand.binary,
                brand.version,
                current.build,
                platform_key()
            ),
            current,
            dir: updates_dir,
            proxy,
            checks: Arc::new(Checks::default()),
        })
    }

    pub fn current(&self) -> &BuildId {
        &self.current
    }

    /// Whether the brand announces builds on more than one channel.
    pub fn has_channels(&self) -> bool {
        self.source.has_channels()
    }

    /// Start a check of `channel` on its own thread, with the next serial.
    /// It reports through the event loop as it goes, every report tagged
    /// with the channel and the serial: `Downloading` with the progress,
    /// then `Ready`, `UpToDate`, or `Failed`.
    pub fn check(&self, channel: Channel) {
        let check = self.checks.start();
        let updater = self.clone();
        let spawned = std::thread::Builder::new()
            .name("UpdateCheck".to_string())
            .spawn(move || {
                let status = match updater.run_check(channel, check) {
                    Ok(status) => status,
                    Err(e) if updater.checks.is_current(check) => {
                        log::warn!("update check failed: {e}");
                        UpdateStatus::Failed(e)
                    }
                    // A superseded check's failure, its give-up included, is
                    // of no interest to the user: its report is dropped.
                    Err(e) => {
                        log::debug!("update check {check} stopped: {e}");
                        UpdateStatus::Failed(e)
                    }
                };
                updater.report(channel, check, status);
            });
        if let Err(e) = spawned {
            log::warn!("cannot start the update check: {e}");
            self.report(
                channel,
                check,
                UpdateStatus::Failed(format!("cannot start the check: {e}")),
            );
        }
    }

    /// The newest check's serial, or the serial a change of channel
    /// retired: a report is current only with this serial.
    pub fn newest_check(&self) -> u64 {
        self.checks.newest()
    }

    /// The browser's channel changed: no report of a check begun before
    /// is current until the next check starts.
    pub fn retire_checks(&self) {
        self.checks.retire();
    }

    fn report(&self, channel: Channel, check: u64, status: UpdateStatus) {
        if let Err(e) = self.proxy.send_event(AppEvent::Update {
            channel,
            check,
            status,
        }) {
            log::warn!("cannot report the update status to the event loop: {e}");
        }
    }

    fn agent(&self) -> ureq::Agent {
        let tls = ureq::tls::TlsConfig::builder()
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build();
        ureq::Agent::config_builder()
            .user_agent(self.user_agent.clone())
            .tls_config(tls)
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .timeout_recv_response(Some(RESPONSE_TIMEOUT))
            .timeout_recv_body(Some(BODY_TIMEOUT))
            .build()
            .new_agent()
    }

    /// Fetch the manifest, compare, download: the whole check, on the
    /// check's thread. Progress goes out as it happens; the final status
    /// is returned.
    fn run_check(&self, channel: Channel, check: u64) -> Result<UpdateStatus, String> {
        let url = manifest_url(&self.source, self.manifest_given.as_deref(), channel);
        log::info!(
            "checking for updates at {url} (running {}, the {} channel)",
            self.current,
            channel.name()
        );
        let agent = self.agent();
        let text = agent
            .get(&url)
            .call()
            .map_err(|e| format!("cannot fetch the update manifest: {}", describe(&e)))?
            .body_mut()
            .read_to_string()
            .map_err(|e| format!("cannot read the update manifest: {}", describe(&e)))?;
        let manifest = Manifest::parse(&text).map_err(|e| e.to_string())?;
        // Informational only: until a brand's first stable release exists
        // its stable address serves a developer build's manifest, by design.
        if let Some(named) = manifest.channel.filter(|named| *named != channel) {
            log::info!(
                "the {} channel's manifest names the {} channel",
                channel.name(),
                named.name()
            );
        }
        let platform = platform_key();
        let Some(update) = manifest.update_for(&self.current, &platform) else {
            if manifest.build_id().is_newer_than(&self.current) {
                log::info!(
                    "build {} is newer but has no asset for {platform}",
                    manifest.build_id()
                );
            } else {
                log::info!("up to date: the newest build is {}", manifest.build_id());
            }
            self.remove_stale();
            return Ok(UpdateStatus::UpToDate);
        };
        log::info!("{}", available_line(&update));
        // Superseded while the manifest was fetched: the download is not begun.
        if !self.checks.is_current(check) {
            return Err(SUPERSEDED.to_string());
        }
        let file = self.download(channel, check, &agent, &update)?;
        Ok(UpdateStatus::Ready { update, file })
    }

    /// The asset of `update` on disk, verified: the file kept from an
    /// earlier check when it is there and intact, else downloaded now.
    fn download(
        &self,
        channel: Channel,
        check: u64,
        agent: &ureq::Agent,
        update: &AvailableUpdate,
    ) -> Result<PathBuf, String> {
        let dir = self.dir.join(update.id.build.to_string());
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        let file = dir.join(&update.asset.name);
        if file.is_file() {
            match sha256_of(&file) {
                Ok(hash) if hash == update.asset.sha256 => {
                    log::info!("{} is already downloaded", file.display());
                    return Ok(file);
                }
                _ => {
                    let _ = std::fs::remove_file(&file);
                }
            }
        }
        self.report(
            channel,
            check,
            UpdateStatus::Downloading {
                update: update.clone(),
                received: 0,
            },
        );
        // A sibling of the final name, unique to this process and this
        // check: a superseded check's download never touches this one's.
        let part = dir.join(part_name(&update.asset.name, std::process::id(), check));
        if let Err(e) = self.download_to(channel, check, agent, update, &part) {
            let _ = std::fs::remove_file(&part);
            return Err(e);
        }
        place_download(&part, &file, &update.asset.sha256)?;
        log::info!("downloaded and verified {}", file.display());
        Ok(file)
    }

    fn download_to(
        &self,
        channel: Channel,
        check: u64,
        agent: &ureq::Agent,
        update: &AvailableUpdate,
        part: &Path,
    ) -> Result<(), String> {
        let mut response = agent
            .get(&update.asset.url)
            .call()
            .map_err(|e| format!("cannot download the update: {}", describe(&e)))?;
        let mut out = std::fs::File::create(part)
            .map_err(|e| format!("cannot create {}: {e}", part.display()))?;
        let mut reader = response.body_mut().as_reader();
        let mut hasher = Sha256::new();
        let mut received: u64 = 0;
        let mut last_report = Instant::now();
        let mut buffer = vec![0u8; 64 * 1024];
        loop {
            // Given up here, through `download`'s error path, which removes the part file.
            if !self.checks.is_current(check) {
                return Err(SUPERSEDED.to_string());
            }
            let n = reader
                .read(&mut buffer)
                .map_err(|e| format!("the download was interrupted: {e}"))?;
            if n == 0 {
                break;
            }
            out.write_all(&buffer[..n])
                .map_err(|e| format!("cannot write {}: {e}", part.display()))?;
            hasher.update(&buffer[..n]);
            received += n as u64;
            if last_report.elapsed() >= PROGRESS_EVERY {
                last_report = Instant::now();
                self.report(
                    channel,
                    check,
                    UpdateStatus::Downloading {
                        update: update.clone(),
                        received,
                    },
                );
            }
        }
        out.sync_all()
            .map_err(|e| format!("cannot write {}: {e}", part.display()))?;
        drop(out);
        if update.asset.size != 0 && received != update.asset.size {
            return Err(format!(
                "the download is {received} bytes, the manifest says {}",
                update.asset.size
            ));
        }
        let hash = hex(&hasher.finalize());
        if hash != update.asset.sha256 {
            return Err("the download's checksum does not match the manifest".to_string());
        }
        Ok(())
    }

    /// Nothing newer exists: downloads and the bundle an earlier update
    /// replaced, for builds up to this one, are no longer needed.
    fn remove_stale(&self) {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(build) = stale_build(&name.to_string_lossy()) else {
                continue;
            };
            if build > self.current.build {
                // Another browser may be downloading it.
                continue;
            }
            let path = entry.path();
            let removed = if path.is_dir() {
                std::fs::remove_dir_all(&path)
            } else {
                std::fs::remove_file(&path)
            };
            match removed {
                Ok(()) => log::info!("removed {}", path.display()),
                Err(e) => log::warn!("cannot remove {}: {e}", path.display()),
            }
        }
    }

    /// Prepare the installation of `update` from `file`, to run once this
    /// process has exited, and the restart with the arguments
    /// `relaunch` (the profile to come back to, `--restore`). The caller
    /// quits on `Ok`.
    pub fn install(
        &self,
        update: &AvailableUpdate,
        file: &Path,
        relaunch: &[String],
    ) -> Result<(), String> {
        log::info!("installing {} from {}", update.id, file.display());
        install_platform(self, update, file, relaunch)
    }
}

/// The log line for an update found: its build, the channel its manifest
/// named when it names one, and the asset's address.
fn available_line(update: &AvailableUpdate) -> String {
    match update.channel {
        Some(channel) => format!(
            "update available: {} on the {} channel ({})",
            update.id,
            channel.name(),
            update.asset.url
        ),
        None => format!("update available: {} ({})", update.id, update.asset.url),
    }
}

/// The manifest a check of `channel` reads: the one given by hand
/// (`--update-manifest`) if any, else the source's for that channel.
fn manifest_url(source: &UpdateSource, given: Option<&str>, channel: Channel) -> String {
    given.unwrap_or(source.manifest_for(channel)).to_string()
}

/// `status`, if it is news of the check the browser's status is waiting
/// for: a check of the channel followed now, and the newest check. A check
/// goes on after the user changed channel, and a check superseded by a
/// newer one on the same channel is not where the browser is with updates.
pub(crate) fn current_report(
    followed: Channel,
    newest: u64,
    reported: Channel,
    check: u64,
    status: UpdateStatus,
) -> Option<UpdateStatus> {
    (followed == reported && newest == check).then_some(status)
}

/// The temporary name a check downloads under: unique to the process and
/// to the check, so a check superseded by a later one writes, truncates and
/// moves only its own file.
pub(crate) fn part_name(asset: &str, pid: u32, check: u64) -> String {
    format!("{asset}.part-{pid}-{check}")
}

/// Move a verified download to its final name. A move that fails while a
/// complete, verified copy of the same asset already stands there (a check
/// of the same build finished first) is no failure: that copy is as good.
/// `part` is gone afterwards in every case.
fn place_download(part: &Path, file: &Path, sha256: &str) -> Result<(), String> {
    let error = match std::fs::rename(part, file) {
        Ok(()) => return Ok(()),
        Err(e) => e,
    };
    let standing_copy_is_complete =
        file.is_file() && sha256_of(file).is_ok_and(|hash| hash == sha256);
    let _ = std::fs::remove_file(part);
    if standing_copy_is_complete {
        log::info!(
            "{} was already downloaded by another check; keeping it",
            file.display()
        );
        return Ok(());
    }
    Err(format!("cannot move the download into place: {error}"))
}

/// The build number a stale entry of the `updates/` directory names:
/// `<build>` (a download directory) or `previous-<build>.app` (the
/// bundle that build's update replaced, macOS).
fn stale_build(name: &str) -> Option<u64> {
    if let Ok(build) = name.parse::<u64>() {
        return Some(build);
    }
    name.strip_prefix("previous-")?
        .strip_suffix(".app")?
        .parse()
        .ok()
}

fn describe(error: &ureq::Error) -> String {
    match error {
        ureq::Error::StatusCode(code) => format!("the server answered {code}"),
        other => other.to_string(),
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn sha256_of(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(hex(&hasher.finalize()))
}

#[cfg(windows)]
fn install_platform(
    _updater: &Updater,
    _update: &AvailableUpdate,
    file: &Path,
    relaunch: &[String],
) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Threading::{CREATE_BREAKAWAY_FROM_JOB, CREATE_NO_WINDOW};

    let exe = std::env::current_exe().map_err(|e| format!("cannot find this executable: {e}"))?;
    let system_root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let powershell = PathBuf::from(system_root)
        .join("System32")
        .join("WindowsPowerShell")
        .join("v1.0")
        .join("powershell.exe");
    // A PowerShell single-quoted string: only the quote itself escapes.
    let quote = |text: &str| format!("'{}'", text.replace('\'', "''"));
    let arguments: Vec<String> = relaunch.iter().map(|a| quote(a)).collect();
    let script = format!(
        "$ErrorActionPreference = 'SilentlyContinue'; \
         Wait-Process -Id {pid}; \
         Start-Process -FilePath {installer} -ArgumentList '/S' -Wait; \
         Start-Process -FilePath {exe} -ArgumentList {arguments}",
        pid = std::process::id(),
        installer = quote(&file.to_string_lossy()),
        exe = quote(&exe.to_string_lossy()),
        arguments = arguments.join(", "),
    );
    log::info!("update helper: {script}");
    std::process::Command::new(powershell)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            &script,
        ])
        // Outside the job object that ends this browser's children with
        // it (process.rs), with no console of its own.
        .creation_flags(CREATE_BREAKAWAY_FROM_JOB | CREATE_NO_WINDOW)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot start the installer helper: {e}"))?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn install_platform(
    updater: &Updater,
    update: &AvailableUpdate,
    file: &Path,
    relaunch: &[String],
) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("cannot find this executable: {e}"))?;
    let app = exe
        .ancestors()
        .find(|p| p.extension().is_some_and(|ext| ext == "app"))
        .ok_or_else(|| "the browser is not running from an application bundle".to_string())?
        .to_path_buf();
    if app.to_string_lossy().contains("/AppTranslocation/") {
        return Err(
            "the browser runs from a translocated location; move it to Applications and start it from there".to_string(),
        );
    }
    let staging = updater
        .dir
        .join(update.id.build.to_string())
        .join("unpacked");
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging)
        .map_err(|e| format!("cannot create {}: {e}", staging.display()))?;
    run(
        "ditto",
        &[
            "-x",
            "-k",
            &file.to_string_lossy(),
            &staging.to_string_lossy(),
        ],
    )?;
    let new_app = std::fs::read_dir(&staging)
        .map_err(|e| format!("cannot read {}: {e}", staging.display()))?
        .flatten()
        .map(|entry| entry.path())
        .find(|p| p.extension().is_some_and(|ext| ext == "app"))
        .ok_or_else(|| "the downloaded archive holds no application bundle".to_string())?;
    let previous = updater
        .dir
        .join(format!("previous-{}.app", updater.current.build));
    let _ = std::fs::remove_dir_all(&previous);
    move_bundle(&app, &previous)?;
    if let Err(e) = move_bundle(&new_app, &app) {
        // Put the old one back rather than leave nothing.
        let restored = move_bundle(&previous, &app);
        return Err(match restored {
            Ok(()) => format!("cannot install the new bundle: {e}"),
            Err(back) => {
                format!("cannot install the new bundle ({e}) nor restore the old one ({back})")
            }
        });
    }
    log::info!("installed {} at {}", update.id, app.display());
    // Reopen once this process is gone. Arguments go in as positional
    // parameters so no path needs quoting.
    std::process::Command::new("sh")
        .arg("-c")
        .arg(
            "pid=\"$1\"; app=\"$2\"; shift 2; \
             while kill -0 \"$pid\" 2>/dev/null; do sleep 0.2; done; \
             open -n \"$app\" --args \"$@\"",
        )
        .arg("sh")
        .arg(std::process::id().to_string())
        .arg(&app)
        .args(relaunch)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot start the relaunch helper: {e}"))?;
    Ok(())
}

/// Move a bundle: a rename, or, across volumes, a copy that keeps the
/// signature and the extended attributes (`ditto`) and a removal.
#[cfg(target_os = "macos")]
fn move_bundle(from: &Path, to: &Path) -> Result<(), String> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    run("ditto", &[&from.to_string_lossy(), &to.to_string_lossy()])?;
    std::fs::remove_dir_all(from).map_err(|e| format!("cannot remove {}: {e}", from.display()))
}

#[cfg(target_os = "macos")]
fn run(program: &str, args: &[&str]) -> Result<(), String> {
    let output = std::process::Command::new(program)
        .args(args)
        .output()
        .map_err(|e| format!("cannot run {program}: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "{program} failed ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn install_platform(
    _updater: &Updater,
    _update: &AvailableUpdate,
    _file: &Path,
    _relaunch: &[String],
) -> Result<(), String> {
    Err("installing updates is not supported on this platform".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ABC_SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn sample_update() -> AvailableUpdate {
        AvailableUpdate {
            id: BuildId::new("0.2.0", 9),
            channel: None,
            notes_url: None,
            asset: osmena_core::update::Asset {
                name: "asset.zip".to_string(),
                url: "https://updates.example/asset.zip".to_string(),
                sha256: ABC_SHA256.to_string(),
                size: 3,
            },
        }
    }

    #[test]
    fn the_update_line_names_the_channel_its_manifest_named() {
        let mut update = sample_update();
        assert_eq!(
            available_line(&update),
            "update available: 0.2.0 (build 9) (https://updates.example/asset.zip)"
        );
        update.channel = Some(Channel::Developer);
        assert_eq!(
            available_line(&update),
            "update available: 0.2.0 (build 9) on the developer channel (https://updates.example/asset.zip)"
        );
    }

    #[test]
    fn stale_entries_name_their_build() {
        assert_eq!(stale_build("150"), Some(150));
        assert_eq!(stale_build("previous-149.app"), Some(149));
        assert_eq!(stale_build("previous-x.app"), None);
        assert_eq!(stale_build("notes.txt"), None);
        assert_eq!(stale_build(".DS_Store"), None);
    }

    #[test]
    fn the_chosen_channel_is_read_back_and_anything_else_is_stable() {
        let dir = tempfile::tempdir().unwrap();
        // No file yet: stable.
        assert_eq!(read_channel(dir.path()), Channel::Stable);
        write_channel(dir.path(), Channel::Developer).unwrap();
        assert_eq!(read_channel(dir.path()), Channel::Developer);
        let text = std::fs::read_to_string(dir.path().join(CHOICE_NAME)).unwrap();
        assert!(text.contains("channel = \"developer\""), "{text}");
        write_channel(dir.path(), Channel::Stable).unwrap();
        assert_eq!(read_channel(dir.path()), Channel::Stable);
        // A file nobody can read as a choice: stable, and the file is left.
        std::fs::write(dir.path().join(CHOICE_NAME), "channel = 3").unwrap();
        assert_eq!(read_channel(dir.path()), Channel::Stable);
        std::fs::write(dir.path().join(CHOICE_NAME), "channel = \"beta\"").unwrap();
        assert_eq!(read_channel(dir.path()), Channel::Stable);
        // A file with no choice in it (a later build may keep more there).
        std::fs::write(dir.path().join(CHOICE_NAME), "").unwrap();
        assert_eq!(read_channel(dir.path()), Channel::Stable);
    }

    #[test]
    fn a_check_reads_the_chosen_channels_manifest_unless_one_was_given_by_hand() {
        let source = UpdateSource {
            manifest_url: "https://updates.example/latest.toml",
            developer_manifest_url: Some("https://updates.example/developer/latest.toml"),
        };
        assert_eq!(
            manifest_url(&source, None, Channel::Stable),
            "https://updates.example/latest.toml"
        );
        assert_eq!(
            manifest_url(&source, None, Channel::Developer),
            "https://updates.example/developer/latest.toml"
        );
        // The hidden command-line override is for whichever channel is checked.
        for channel in Channel::ALL {
            assert_eq!(
                manifest_url(&source, Some("http://127.0.0.1:1/m.toml"), channel),
                "http://127.0.0.1:1/m.toml"
            );
        }
    }

    #[test]
    fn a_report_for_a_channel_no_longer_followed_is_dropped() {
        // The check was started on Developer (serial 1); the user is back on Stable.
        assert_eq!(
            current_report(
                Channel::Stable,
                1,
                Channel::Developer,
                1,
                UpdateStatus::UpToDate
            ),
            None
        );
        assert_eq!(
            current_report(
                Channel::Stable,
                1,
                Channel::Developer,
                1,
                UpdateStatus::Failed("x".into())
            ),
            None
        );
        // A report for the channel followed, from the newest check, is the browser's status.
        assert_eq!(
            current_report(
                Channel::Developer,
                1,
                Channel::Developer,
                1,
                UpdateStatus::UpToDate
            ),
            Some(UpdateStatus::UpToDate)
        );
    }

    #[test]
    fn an_older_check_of_the_followed_channel_is_dropped_and_the_newest_is_kept() {
        // Check 1 is still downloading when check 2 starts on the same channel.
        let downloading = UpdateStatus::Checking;
        assert_eq!(
            current_report(Channel::Developer, 2, Channel::Developer, 1, downloading),
            None
        );
        assert_eq!(
            current_report(
                Channel::Developer,
                2,
                Channel::Developer,
                2,
                UpdateStatus::UpToDate
            ),
            Some(UpdateStatus::UpToDate)
        );
    }

    #[test]
    fn each_check_takes_the_next_serial_and_a_change_of_channel_retires_one() {
        let checks = Checks::default();
        assert_eq!(checks.newest(), 0);
        let first = checks.start();
        assert_eq!((first, checks.newest()), (1, 1));
        // A change of channel: the newest serial belongs to no check, so nothing is current.
        checks.retire();
        assert_eq!(checks.newest(), 2);
        let second = checks.start();
        assert_eq!((second, checks.newest()), (3, 3));
    }

    #[test]
    fn a_check_begun_before_the_channel_changed_and_back_is_never_current_again() {
        // Check 1 on Stable; Developer and back to Stable before a new check starts.
        let checks = Checks::default();
        let first = checks.start();
        checks.retire();
        checks.retire();
        assert_eq!(
            current_report(
                Channel::Stable,
                checks.newest(),
                Channel::Stable,
                first,
                UpdateStatus::UpToDate
            ),
            None
        );
        // The next check is the current one.
        let next = checks.start();
        assert_eq!(
            current_report(
                Channel::Stable,
                checks.newest(),
                Channel::Stable,
                next,
                UpdateStatus::UpToDate
            ),
            Some(UpdateStatus::UpToDate)
        );
    }

    #[test]
    fn a_check_is_current_until_another_starts_or_the_channel_retires_it() {
        let checks = Checks::default();
        let first = checks.start();
        assert!(checks.is_current(first));
        // Another check starts: the first is superseded.
        let second = checks.start();
        assert!(!checks.is_current(first));
        assert!(checks.is_current(second));
        // A change of channel retires the newest: nothing started before it is current.
        checks.retire();
        assert!(!checks.is_current(second));
        // The next check is the current one.
        let third = checks.start();
        assert!(checks.is_current(third));
        assert!(!checks.is_current(second));
    }

    #[test]
    fn two_checks_name_their_download_files_apart_and_one_check_names_its_file_the_same() {
        let first = part_name("osmena.zip", 42, 1);
        assert_eq!(first, part_name("osmena.zip", 42, 1));
        assert_ne!(first, part_name("osmena.zip", 42, 2));
        assert_ne!(first, part_name("osmena.zip", 43, 1));
        assert_ne!(first, "osmena.zip");
    }

    #[test]
    fn a_download_moves_into_place_when_nothing_is_there() {
        let dir = tempfile::tempdir().unwrap();
        let part = dir.path().join("asset.part-1-1");
        let file = dir.path().join("asset");
        std::fs::write(&part, b"abc").unwrap();
        place_download(&part, &file, ABC_SHA256).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"abc");
        assert!(!part.exists());
    }

    #[test]
    fn a_failed_move_is_forgiven_when_a_complete_copy_of_the_asset_stands() {
        // The part is gone (as a move that loses its source would have it), and
        // another check finished its own copy first.
        let dir = tempfile::tempdir().unwrap();
        let part = dir.path().join("asset.part-1-1");
        let file = dir.path().join("asset");
        std::fs::write(&file, b"abc").unwrap();
        place_download(&part, &file, ABC_SHA256).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"abc");
    }

    #[test]
    fn a_failed_move_is_a_failure_when_no_complete_copy_stands() {
        let dir = tempfile::tempdir().unwrap();
        let part = dir.path().join("asset.part-1-1");
        let file = dir.path().join("asset");
        std::fs::write(&file, b"abc truncated").unwrap();
        assert!(place_download(&part, &file, ABC_SHA256).is_err());
        // What stands is left alone.
        assert_eq!(std::fs::read(&file).unwrap(), b"abc truncated");
    }

    #[test]
    fn a_brand_with_one_channel_follows_stable_whatever_the_file_says() {
        let dir = tempfile::tempdir().unwrap();
        write_channel(dir.path(), Channel::Developer).unwrap();
        assert_eq!(channel_at_start(dir.path(), true), Channel::Developer);
        assert_eq!(channel_at_start(dir.path(), false), Channel::Stable);
    }

    #[test]
    fn a_request_on_a_brand_with_no_channels_follows_stable() {
        assert_eq!(followed_channel(Channel::Developer, false), Channel::Stable);
        assert_eq!(followed_channel(Channel::Stable, false), Channel::Stable);
    }

    #[test]
    fn a_request_on_a_brand_with_channels_is_followed() {
        assert_eq!(
            followed_channel(Channel::Developer, true),
            Channel::Developer
        );
        assert_eq!(followed_channel(Channel::Stable, true), Channel::Stable);
    }

    #[test]
    fn sha256_matches_the_known_digest_of_abc() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("abc");
        std::fs::write(&path, b"abc").unwrap();
        assert_eq!(
            sha256_of(&path).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
