//! Optional update check and install. The only crate allowed to use an HTTP client.
//!
//! A check is one plain request for a signed list. It sends no account, identifier, cookie or file
//! name: only the app name and version. Nothing is downloaded or installed until the person asks.

mod feed;

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, TryLockError};
use std::time::{Duration, SystemTime};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Serialize;
use sha2::{Digest, Sha256};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use feed::{Release, Version};

/// How long a successful check is trusted before the app asks again on its own.
const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
// Generous, for slow connections. Every request runs in the background.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
const CHECK_TIMEOUT: Duration = Duration::from_secs(45);
/// Generous, for a slow connection. The download runs in the background.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const MAX_FEED_BYTES: u64 = 64 << 10;
const MAX_REDIRECTS: u32 = 5;
const CHUNK_BYTES: usize = 64 << 10;
const FEED_FILE: &str = "feed.json";
const PART_SUFFIX: &str = ".part";
const UPDATE_ARGS: [&str; 3] = ["/UPDATE", "/P", "/R"];

/// Why an update step failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// This build has nowhere to ask.
    Unsupported,
    /// No answer, for example because the computer is offline.
    Unreachable,
    /// The list was not signed by the release key, or was malformed.
    Rejected,
    /// The download was not the file the signed list describes.
    Damaged,
    /// A download is already running.
    Busy,
    /// There is nothing newer to download or install.
    Nothing,
    /// The file could not be written.
    Disk,
    /// The list is not newer than the running version.
    NotNewer,
    /// The installer named by the list is not next to it.
    Missing,
}

impl Error {
    /// A stable name for the interface.
    pub fn code(self) -> &'static str {
        match self {
            Self::Unsupported => "update-unsupported",
            Self::Unreachable => "update-unreachable",
            Self::Rejected => "update-rejected",
            Self::Damaged => "update-damaged",
            Self::Busy => "update-busy",
            Self::Nothing => "update-nothing",
            Self::Disk => "update-disk",
            Self::NotNewer => "update-not-newer",
            Self::Missing => "update-missing",
        }
    }

    /// A sentence for a person.
    pub fn message(self) -> &'static str {
        match self {
            Self::Unsupported => "This copy of Kola Hub does not check for updates.",
            Self::Unreachable => {
                "Kola Hub could not reach the update service. Check the internet connection and try again."
            }
            Self::Rejected => {
                "This update is not signed by Kola Hub, so it was not used. Get a fresh copy of the update."
            }
            Self::Damaged => {
                "The download did not match what was expected, so it was not kept. Please try again."
            }
            Self::Busy => "The update is already downloading.",
            Self::Nothing => "There is no newer version to install.",
            Self::Disk => "The update could not be saved. Check that the disk is not full.",
            Self::NotNewer => "This version is the same as, or older than, the one you have.",
            Self::Missing => {
                "The update file is not next to the list. Check that the whole update folder was copied."
            }
        }
    }
}

/// Where updates come from. Release builds carry it; builds from source usually do not.
pub struct Source {
    /// Address of the signed list.
    pub feed_url: String,
    /// The release key that signs the list.
    pub public_key: Vec<u8>,
    /// Refuse anything but HTTPS. Only tests turn this off.
    pub https_only: bool,
}

impl Source {
    /// The source named when the app was built, from `KH_UPDATE_FEED` and `KH_UPDATE_PUBLIC_KEY`.
    pub fn built_in() -> Option<Self> {
        let feed_url = option_env!("KH_UPDATE_FEED").filter(|v| !v.is_empty())?;
        let key = option_env!("KH_UPDATE_PUBLIC_KEY").filter(|v| !v.is_empty())?;
        Some(Self {
            feed_url: feed_url.to_owned(),
            public_key: STANDARD.decode(key.trim()).ok()?,
            https_only: true,
        })
    }
}

/// A newer version the person may install.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    /// The new version.
    pub version: String,
    /// What the release says about itself.
    pub notes: String,
    /// Download size in bytes.
    pub size: u64,
    /// True when the file is already here and checked, so installing needs no internet.
    pub downloaded: bool,
}

/// What the interface shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    /// False for builds that cannot check at all.
    pub supported: bool,
    /// The newer version, when one is known.
    pub offer: Option<Offer>,
}

/// The name this kind of computer has in the signed list.
fn this_platform() -> Option<&'static str> {
    if cfg!(all(windows, target_arch = "x86_64")) {
        Some("windows-x64")
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("macos-arm64")
    } else {
        None
    }
}

/// Checks for, downloads and hands over updates. Every call blocks, so run it off the window thread.
pub struct Updater {
    source: Option<Source>,
    platform: Option<&'static str>,
    folder: PathBuf,
    current: String,
    downloading: Mutex<()>,
    /// Held while the remembered list is replaced.
    writing: Mutex<()>,
}

impl Updater {
    /// Keeps its files in `folder`. `current` is the running version.
    pub fn new(folder: PathBuf, current: &str) -> Self {
        Self::with_source(folder, current, Source::built_in(), this_platform())
    }

    fn with_source(
        folder: PathBuf,
        current: &str,
        source: Option<Source>,
        platform: Option<&'static str>,
    ) -> Self {
        Self {
            source,
            platform,
            folder,
            current: current.to_owned(),
            downloading: Mutex::new(()),
            writing: Mutex::new(()),
        }
    }

    fn setup(&self) -> Result<(&Source, &'static str), Error> {
        match (&self.source, self.platform) {
            (Some(source), Some(platform)) => Ok((source, platform)),
            _ => Err(Error::Unsupported),
        }
    }

    /// What is already known, without using the network.
    pub fn status(&self) -> UpdateStatus {
        let offer = self.known().map(|release| Offer {
            downloaded: matches(&self.file_for(&release), &release),
            version: release.version_text,
            notes: release.notes,
            size: release.size,
        });
        UpdateStatus {
            supported: self.setup().is_ok(),
            offer,
        }
    }

    /// Asks for the signed list. Unless `now` is set, a recent answer is used instead.
    pub fn check(&self, now: bool) -> Result<UpdateStatus, Error> {
        let (source, platform) = self.setup()?;
        if now || !self.checked_recently() {
            let bytes = fetch(source, &self.current, &source.feed_url)?;
            // Only a list that passes every check is remembered.
            feed::open(&bytes, &source.public_key, platform)?;
            self.remember(&bytes).map_err(|_| Error::Disk)?;
        }
        // A running download owns a file in the folder, so tidying waits for another time.
        if let Ok(_idle) = self.downloading.try_lock() {
            self.tidy();
        }
        Ok(self.status())
    }

    /// Downloads the newer version and checks it against the signed list.
    pub fn download(&self) -> Result<UpdateStatus, Error> {
        let (source, _) = self.setup()?;
        let _one_at_a_time = match self.downloading.try_lock() {
            Ok(guard) => guard,
            Err(TryLockError::Poisoned(broken)) => broken.into_inner(),
            Err(TryLockError::WouldBlock) => return Err(Error::Busy),
        };
        let release = self.known().ok_or(Error::Nothing)?;
        let target = self.file_for(&release);
        if !matches(&target, &release) {
            self.tidy();
            let part = self
                .folder
                .join(format!("{}{PART_SUFFIX}", release.version_text));
            let result = save(source, &self.current, &release, &part)
                .and_then(|()| fs::rename(&part, &target).map_err(|_| Error::Disk));
            if result.is_err() {
                let _ = fs::remove_file(&part);
            }
            result?;
        }
        Ok(self.status())
    }

    /// Takes an update from a stick. `list` is the `update.json` the person chose. The installer is found
    /// next to it by the last part of its address, so no name in the list is ever used as a path.
    pub fn from_stick(&self, list: &Path) -> Result<UpdateStatus, Error> {
        let (source, platform) = self.setup()?;
        let bytes = read_limited(
            File::open(list).map_err(|_| Error::Missing)?,
            MAX_FEED_BYTES,
        )?;
        let release = feed::open(&bytes, &source.public_key, platform)?.ok_or(Error::Nothing)?;
        if Version::parse(&self.current).is_none_or(|now| release.version <= now) {
            return Err(Error::NotNewer);
        }
        let name = feed::file_name(&release.url).ok_or(Error::Rejected)?;
        let original = list.parent().ok_or(Error::Missing)?.join(name);
        let _one_at_a_time = match self.downloading.try_lock() {
            Ok(guard) => guard,
            Err(TryLockError::Poisoned(broken)) => broken.into_inner(),
            Err(TryLockError::WouldBlock) => return Err(Error::Busy),
        };
        let target = self.file_for(&release);
        if !matches(&target, &release) {
            // A link on the stick could point anywhere on the computer.
            if !fs::symlink_metadata(&original).is_ok_and(|m| m.is_file()) {
                return Err(Error::Missing);
            }
            let installer = File::open(&original).map_err(|_| Error::Missing)?;
            fs::create_dir_all(&self.folder).map_err(|_| Error::Disk)?;
            self.tidy();
            let part = self
                .folder
                .join(format!("{}{PART_SUFFIX}", release.version_text));
            let result = copy_checked(installer, &release, &part)
                .and_then(|()| fs::rename(&part, &target).map_err(|_| Error::Disk));
            if result.is_err() {
                let _ = fs::remove_file(&part);
            }
            result?;
        }
        self.remember(&bytes).map_err(|_| Error::Disk)?;
        Ok(self.status())
    }

    /// The downloaded installer, checked again at the moment it is needed.
    pub fn ready(&self) -> Result<PathBuf, Error> {
        let release = self.known().ok_or(Error::Nothing)?;
        let file = self.file_for(&release);
        matches(&file, &release)
            .then_some(file)
            .ok_or(Error::Nothing)
    }

    /// The remembered release, only when it is newer than what is running.
    fn known(&self) -> Option<Release> {
        let (source, platform) = self.setup().ok()?;
        let path = self.folder.join(FEED_FILE);
        let bytes = read_limited(File::open(path).ok()?, MAX_FEED_BYTES).ok()?;
        let release = feed::open(&bytes, &source.public_key, platform).ok()??;
        (release.version > Version::parse(&self.current)?).then_some(release)
    }

    fn file_for(&self, release: &Release) -> PathBuf {
        let ending = if cfg!(windows) { "setup.exe" } else { "dmg" };
        self.folder
            .join(format!("Kola-Hub-{}.{ending}", release.version_text))
    }

    fn checked_recently(&self) -> bool {
        fs::metadata(self.folder.join(FEED_FILE))
            .and_then(|m| m.modified())
            .ok()
            .and_then(|at| SystemTime::now().duration_since(at).ok())
            .is_some_and(|age| age < CHECK_EVERY)
    }

    fn remember(&self, bytes: &[u8]) -> io::Result<()> {
        let _one_at_a_time = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        fs::create_dir_all(&self.folder)?;
        let part = self.folder.join(format!("{FEED_FILE}{PART_SUFFIX}"));
        fs::write(&part, bytes)?;
        fs::rename(&part, self.folder.join(FEED_FILE))
    }

    /// Removes installers that are no longer the one on offer. Failures only waste a little space.
    fn tidy(&self) {
        let keep = self.known().map(|release| self.file_for(&release));
        let Ok(entries) = fs::read_dir(&self.folder) else {
            return;
        };
        for path in entries.flatten().map(|entry| entry.path()) {
            let is_feed = path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with(FEED_FILE));
            if !is_feed && Some(&path) != keep.as_ref() {
                let _ = fs::remove_file(path);
            }
        }
    }
}

/// Starts the installer where the person can see it. Call it only when the app is closing. `only_copy` says no
/// second copy can be running; without it the Windows installer asks before it closes anything.
pub fn start_installer(file: &Path, only_copy: bool) -> io::Result<()> {
    let mut command = if cfg!(windows) {
        // Update mode keeps shortcuts and data, shows only a progress bar, asks nothing and reopens the
        // app. It closes a running copy without asking, which is safe only because one copy can run.
        let mut installer = std::process::Command::new(file);
        installer.args(update_args(only_copy));
        installer
    } else {
        // The Mac build is not signed by Apple, so the person drags the new copy into Applications.
        let mut open = std::process::Command::new("/usr/bin/open");
        open.arg(file);
        open
    };
    command.spawn().map(drop)
}

/// The first argument alone is the installer's asking mode; the rest make it run by itself.
fn update_args(only_copy: bool) -> &'static [&'static str] {
    if only_copy {
        &UPDATE_ARGS
    } else {
        &UPDATE_ARGS[..1]
    }
}

fn agent(source: &Source, current: &str, timeout: Duration) -> ureq::Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        // The computer's own certificate list, so company networks that add one still work.
        .root_certs(RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(source.https_only)
        .user_agent(format!("KolaHub/{current}"))
        .max_redirects(MAX_REDIRECTS)
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_global(Some(timeout))
        .build()
        .into()
}

fn fetch(source: &Source, current: &str, url: &str) -> Result<Vec<u8>, Error> {
    let mut response = agent(source, current, CHECK_TIMEOUT)
        .get(url)
        .call()
        .map_err(|_| Error::Unreachable)?;
    read_limited(response.body_mut().as_reader(), MAX_FEED_BYTES)
}

fn read_limited(reader: impl Read, limit: u64) -> Result<Vec<u8>, Error> {
    let mut bytes = Vec::new();
    reader
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Error::Unreachable)?;
    if bytes.len() as u64 > limit {
        return Err(Error::Rejected);
    }
    Ok(bytes)
}

fn save(source: &Source, current: &str, release: &Release, part: &Path) -> Result<(), Error> {
    let mut response = agent(source, current, DOWNLOAD_TIMEOUT)
        .get(&release.url)
        .call()
        .map_err(|_| Error::Unreachable)?;
    fs::create_dir_all(part.parent().ok_or(Error::Disk)?).map_err(|_| Error::Disk)?;
    let mut file = File::create(part).map_err(|_| Error::Disk)?;
    let mut reader = response.body_mut().as_reader();
    let mut hasher = Sha256::new();
    let mut written = 0u64;
    let mut chunk = vec![0; CHUNK_BYTES];
    loop {
        let count = reader.read(&mut chunk).map_err(|_| Error::Unreachable)?;
        if count == 0 {
            break;
        }
        written += count as u64;
        if written > release.size {
            return Err(Error::Damaged);
        }
        hasher.update(&chunk[..count]);
        file.write_all(&chunk[..count]).map_err(|_| Error::Disk)?;
    }
    if written != release.size || hex(&hasher.finalize()) != release.sha256 {
        return Err(Error::Damaged);
    }
    file.sync_all().map_err(|_| Error::Disk)
}

/// Copies `from` into `part`, refusing anything that is not exactly the file the list describes.
fn copy_checked(from: File, release: &Release, part: &Path) -> Result<(), Error> {
    if !from.metadata().is_ok_and(|m| m.is_file()) {
        return Err(Error::Missing);
    }
    // One byte more than expected, so a longer file is seen as too long.
    let mut reader = from.take(release.size + 1);
    let mut file = File::create(part).map_err(|_| Error::Disk)?;
    let mut hasher = Sha256::new();
    let mut written = 0u64;
    let mut chunk = vec![0; CHUNK_BYTES];
    loop {
        let count = reader.read(&mut chunk).map_err(|_| Error::Missing)?;
        if count == 0 {
            break;
        }
        written += count as u64;
        if written > release.size {
            return Err(Error::Damaged);
        }
        hasher.update(&chunk[..count]);
        file.write_all(&chunk[..count]).map_err(|_| Error::Disk)?;
    }
    if written != release.size || hex(&hasher.finalize()) != release.sha256 {
        return Err(Error::Damaged);
    }
    file.sync_all().map_err(|_| Error::Disk)
}

/// True when the file on disk is exactly the one the signed list describes.
fn matches(path: &Path, release: &Release) -> bool {
    let right_size = fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() == release.size);
    right_size && hash_of(path).is_ok_and(|hash| hash == release.sha256)
}

fn hash_of(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut chunk = vec![0; CHUNK_BYTES];
    loop {
        let count = file.read(&mut chunk)?;
        if count == 0 {
            return Ok(hex(&hasher.finalize()));
        }
        hasher.update(&chunk[..count]);
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests;
