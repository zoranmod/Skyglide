//! On-demand, signed GitHub releases. Neither the devices file nor any pairing
//! material participates in the request. The updater has no background schedule.
pub(crate) mod rollback;
use ed25519_dalek::{Signature, VerifyingKey};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver, TryRecvError},
};

const CURRENT: &str = env!("CARGO_PKG_VERSION");
const RELEASES: &str = "https://api.github.com/repos/zoranmod/Skyglide/releases?per_page=20";
const ASSETS: &str = "https://github.com/zoranmod/Skyglide/releases/download";
const MANIFEST: &str = "SkyGlide-updates.json";
const KEY: &str = include_str!("../assets/update.pub");
const LIMIT: usize = 32 * 1024 * 1024;
const NETWORK: &str = "GitHub unavailable. Try again";
const INVALID: &str = "Verification failed. Try again";
const INSTALL: &str = "Install failed. Check folder access";

type Result<T> = std::result::Result<T, &'static str>;
#[derive(Deserialize)]
struct Published {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    state: String,
}
#[derive(Deserialize)]
struct Signed {
    size: usize,
    sha256: String,
    signature: String,
}
fn numbers(v: &str) -> Option<[u32; 3]> {
    let mut it = v.split('.');
    let mut out = [0; 3];
    for n in &mut out {
        let s = it.next()?;
        if s.len() > 6
            || !s.bytes().all(|c| c.is_ascii_digit())
            || (s.len() > 1 && s.starts_with('0'))
        {
            return None;
        }
        *n = s.parse().ok()?;
    }
    it.next().is_none().then_some(out)
}
fn file(version: &str) -> String {
    let suffix = if cfg!(windows) {
        "Windows-x64.exe"
    } else {
        "macOS-Universal.zip"
    };
    format!("SkyGlide-{version}-{suffix}")
}
fn latest(bytes: &[u8], current: &str) -> Result<Option<String>> {
    latest_for(bytes, current, file)
}
fn latest_for(bytes: &[u8], current: &str, package: fn(&str) -> String) -> Result<Option<String>> {
    let have = numbers(current).ok_or(INVALID)?;
    let list: Vec<Published> = serde_json::from_slice(bytes).map_err(|_| NETWORK)?;
    let next = list
        .into_iter()
        .filter_map(|r| {
            let version = r.tag_name.strip_prefix('v')?;
            let n = numbers(version)?;
            // v0.x previews can move to newer numeric previews. Stable builds skip previews.
            if r.draft || n <= have || (r.prerelease && (have[0] != 0 || n[0] != 0)) {
                return None;
            }
            let has = |name: &str| {
                r.assets
                    .iter()
                    .any(|a| a.name == name && a.state == "uploaded")
            };
            if !has(MANIFEST) || !has(&package(version)) {
                return None;
            }
            Some((n, version.to_owned()))
        })
        .max_by_key(|p| p.0);
    Ok(next.map(|p| p.1))
}
fn hex<const N: usize>(s: &str) -> Result<[u8; N]> {
    let mut out = [0; N];
    if s.len() != N * 2 || !s.is_ascii() {
        return Err(INVALID);
    }
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).map_err(|_| INVALID)?;
    }
    Ok(out)
}
impl Signed {
    fn verify(&self, name: &str, key: &str) -> Result<()> {
        if !(1024..=LIMIT).contains(&self.size) {
            return Err(INVALID);
        }
        hex::<32>(&self.sha256)?;
        let raw = hex::<32>(key.trim())?;
        let key = VerifyingKey::from_bytes(&raw).map_err(|_| INVALID)?;
        let bytes = format!(
            "SkyGlide update v1\n{name}\n{}\n{}\n",
            self.size, self.sha256
        );
        let sig = Signature::from_bytes(&hex::<64>(&self.signature)?);
        key.verify_strict(bytes.as_bytes(), &sig)
            .map_err(|_| INVALID)
    }
    fn matches(&self, bytes: &[u8]) -> bool {
        self.size == bytes.len() && format!("{:x}", Sha256::digest(bytes)) == self.sha256
    }
}

#[cfg(windows)]
fn curl() -> Result<Command> {
    use std::{
        ffi::OsString,
        os::windows::{ffi::OsStringExt, process::CommandExt},
    };
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
    let mut path = [0u16; 1024];
    let n = unsafe { GetSystemDirectoryW(path.as_mut_ptr(), path.len() as u32) } as usize;
    if n == 0 || n >= path.len() {
        return Err(NETWORK);
    }
    let dir = PathBuf::from(OsString::from_wide(&path[..n]));
    let mut cmd = Command::new(dir.join("curl.exe"));
    cmd.creation_flags(0x08000000); // no console window
    Ok(cmd)
}
#[cfg(target_os = "macos")]
fn curl() -> Result<Command> {
    Ok(Command::new("/usr/bin/curl"))
}
fn get(url: &str, limit: usize) -> Result<Vec<u8>> {
    let mut child = curl()?
        .args([
            "-q",
            "-fsSL",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-redirs",
            "5",
            "--connect-timeout",
            "8",
            "--max-time",
            "45",
            "--max-filesize",
            &limit.to_string(),
            "--user-agent",
            "SkyGlide",
            "--url",
            url,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| NETWORK)?;
    let mut bytes = Vec::new();
    let read = child
        .stdout
        .take()
        .unwrap()
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes);
    if read.is_err() || bytes.len() > limit {
        let _ = child.kill();
        let _ = child.wait();
        return Err(NETWORK);
    }
    if !child.wait().is_ok_and(|s| s.success()) {
        return Err(NETWORK);
    }
    Ok(bytes)
}

struct Package {
    version: String,
    signed: Signed,
    bytes: Vec<u8>,
}
fn download(version: String) -> Result<Package> {
    if numbers(&version).ok_or(INVALID)? <= numbers(CURRENT).ok_or(INVALID)? {
        return Err(INVALID);
    }
    let name = file(&version);
    fetch_package(version, name)
}
fn fetch_package(version: String, name: String) -> Result<Package> {
    let base = format!("{ASSETS}/v{version}");
    let json = get(&format!("{base}/{MANIFEST}"), 16384)?;
    let mut manifest: HashMap<String, Signed> =
        serde_json::from_slice(&json).map_err(|_| INVALID)?;
    let signed = manifest.remove(&name).ok_or(INVALID)?;
    signed.verify(&name, KEY)?;
    let bytes = get(&format!("{base}/{name}"), signed.size)?;
    if !signed.matches(&bytes) {
        return Err(INVALID);
    }
    Ok(Package {
        version,
        signed,
        bytes,
    })
}

#[derive(Default)]
enum Status {
    #[default]
    Idle,
    Checking,
    Current,
    Offer(String),
    Downloading,
    Verified(Package),
    Failed(&'static str),
}
#[derive(Default)]
pub struct Updater {
    status: Status,
    pending: Option<Receiver<Result<Status>>>,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Step {
    Check,
    Download,
    Install,
}
impl Updater {
    pub fn button(&self) -> (String, Option<Step>) {
        use Status::*;
        match &self.status {
            Idle => ("Check for updates".into(), Some(Step::Check)),
            Checking => ("Checking GitHub…".into(), None),
            Current => ("Up to date · Check again".into(), Some(Step::Check)),
            Offer(v) => (format!("Download {v}"), Some(Step::Download)),
            Downloading => ("Downloading and verifying…".into(), None),
            Verified(p) => (
                format!("Install {} and restart", p.version),
                Some(Step::Install),
            ),
            Failed(msg) => ((*msg).into(), Some(Step::Check)),
        }
    }
    pub fn poll(&mut self) -> bool {
        let Some(rx) = self.pending.as_ref() else {
            return false;
        };
        self.status = match rx.try_recv() {
            Ok(result) => result.unwrap_or_else(Status::Failed),
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Status::Failed(NETWORK),
        };
        self.pending = None;
        true
    }
    // A stale click must never authorize the next step.
    pub fn click(&mut self, step: Step) -> bool {
        if self.pending.is_some() || self.button().1 != Some(step) {
            return false;
        }
        let version = match (&self.status, step) {
            (Status::Verified(pkg), Step::Install) => {
                let Err(message) = install(pkg) else {
                    return true;
                };
                self.status = Status::Failed(message);
                return false;
            }
            (Status::Offer(v), Step::Download) => Some(v.clone()),
            (_, Step::Check) => None,
            _ => return false,
        };
        self.status = if version.is_some() {
            Status::Downloading
        } else {
            Status::Checking
        };
        let (tx, rx) = mpsc::sync_channel(1);
        self.pending = Some(rx);
        std::thread::spawn(move || {
            let result = match version {
                Some(v) => download(v).map(Status::Verified),
                None => get(RELEASES, 2 * 1024 * 1024)
                    .and_then(|b| latest(&b, CURRENT))
                    .map(|v| v.map_or(Status::Current, Status::Offer)),
            };
            let _ = tx.send(result);
            crate::platform::wake();
        });
        false
    }
}
fn save_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut f = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}
#[cfg(windows)]
fn target(exe: &Path) -> io::Result<PathBuf> {
    Ok(exe.to_owned())
}
#[cfg(target_os = "macos")]
fn target(exe: &Path) -> io::Result<PathBuf> {
    let path = exe.ancestors().nth(3).ok_or(io::ErrorKind::InvalidInput)?;
    if path.extension().and_then(|e| e.to_str()) != Some("app")
        || !exe.ends_with("Contents/MacOS/SkyGlide")
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(path.to_owned())
}
#[cfg(windows)]
fn stage(dir: &Path, p: &Package) -> io::Result<PathBuf> {
    let path = dir.join("SkyGlide.exe");
    if !p.bytes.starts_with(b"MZ") {
        return Err(io::ErrorKind::InvalidData.into());
    }
    save_new(&path, &p.bytes)?;
    if !p.signed.matches(&fs::read(&path)?) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(path)
}
#[cfg(target_os = "macos")]
fn stage(dir: &Path, p: &Package) -> io::Result<PathBuf> {
    let zip = dir.join("update.zip");
    save_new(&zip, &p.bytes)?;
    if !p.signed.matches(&fs::read(&zip)?) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let bundle = dir.join("SkyGlide.app");
    if !Command::new("/usr/bin/ditto")
        .args(["-x", "-k"])
        .arg(&zip)
        .arg(dir)
        .status()?
        .success()
        || !bundle.symlink_metadata()?.is_dir()
        || !Command::new("/usr/bin/codesign")
            .args(["--verify", "--strict"])
            .arg(&bundle)
            .status()?
            .success()
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    check_bundle(&bundle, &p.version)?;
    Ok(bundle)
}

#[cfg(target_os = "macos")]
fn plist_matches(bundle: &Path, key: &str, value: &str) -> io::Result<bool> {
    let out = Command::new("/usr/bin/plutil")
        .args(["-extract", key, "raw", "-o", "-"])
        .arg(bundle.join("Contents/Info.plist"))
        .output()?;
    Ok(out.status.success() && String::from_utf8_lossy(&out.stdout).trim() == value)
}

#[cfg(target_os = "macos")]
fn check_bundle(bundle: &Path, version: &str) -> io::Result<()> {
    for (k, v) in [
        ("CFBundleIdentifier", "com.zoranmod.skyglide"),
        ("CFBundleShortVersionString", version),
        ("CFBundleExecutable", "SkyGlide"),
    ] {
        if !plist_matches(bundle, k, v)? {
            return Err(io::ErrorKind::InvalidData.into());
        }
    }
    Ok(())
}
#[cfg(windows)]
fn restart(dest: &Path, token: &str) -> io::Result<()> {
    Command::new(dest)
        .arg("--after-update")
        .arg(token)
        .spawn()
        .map(|_| ())
}
#[cfg(target_os = "macos")]
fn restart(dest: &Path, token: &str) -> io::Result<()> {
    if Command::new("/usr/bin/open")
        .arg("-n")
        .arg(dest)
        .args(["--args", "--after-update", token])
        .status()?
        .success()
    {
        Ok(())
    } else {
        Err(io::ErrorKind::Other.into())
    }
}
fn replace(
    dest: &Path,
    new: &Path,
    backup: &Path,
    launch: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    if backup.try_exists()? {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    fs::rename(dest, backup)?;
    if let Err(err) = fs::rename(new, dest) {
        fs::rename(backup, dest)?;
        return Err(err);
    }
    if let Err(err) = launch(dest) {
        fs::rename(dest, new)?;
        fs::rename(backup, dest)?;
        return Err(err);
    }
    Ok(())
}
// The GitHub signature authenticates the download. macOS separately checks
// the installed app's designated requirement when reusing input grants.
#[cfg(target_os = "macos")]
fn preserves_identity(installed: &Path, candidate: &Path) -> io::Result<bool> {
    let current = Command::new("/usr/bin/codesign")
        .args(["-d", "-r-"])
        .arg(installed)
        .output()?;
    if !current.status.success() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let requirements = String::from_utf8_lossy(&current.stdout);
    for line in requirements.lines() {
        // Legacy ad hoc builds have no reusable identity. Let them migrate
        // to a signed release, subject to the normal package verification.
        if line.starts_with("# designated => cdhash ") {
            return Ok(true);
        }
        if let Some(requirement) = line.strip_prefix("designated => ") {
            return Ok(Command::new("/usr/bin/codesign")
                .args(["--verify", "--strict", "--all-architectures", "-R"])
                .arg(format!("={requirement}"))
                .arg(candidate)
                .status()?
                .success());
        }
    }
    Err(io::ErrorKind::InvalidData.into())
}

// Only the owner's opted-in build uses the locally signed copy of a preview.
// The GitHub ZIP has already passed Ed25519, SHA-256, version and bundle checks.
// No access to signing keys is required at update time.
#[cfg(target_os = "macos")]
fn mac_candidate(
    installed: &Path,
    public: PathBuf,
    p: &Package,
    home: Option<&Path>,
) -> Result<PathBuf> {
    if preserves_identity(installed, &public).map_err(|_| INVALID)? {
        return Ok(public);
    }
    let signature = Command::new("/usr/bin/codesign")
        .args(["-d", "-v"])
        .arg(&public)
        .output()
        .map_err(|_| INVALID)?;
    if !signature.status.success()
        || !String::from_utf8_lossy(&signature.stderr)
            .lines()
            .any(|s| s == "Signature=adhoc")
        || !plist_matches(installed, "SkyGlideLocalUpdates", "true").map_err(|_| INVALID)?
    {
        return Err("Signer changed. Install manually");
    }
    let missing = "Local update not prepared";
    let source = home
        .ok_or(missing)?
        .join("Library/Application Support/SkyGlideUpdates")
        .join(&p.signed.sha256)
        .join("SkyGlide.update");
    if !source.try_exists().map_err(|_| INVALID)? {
        return Err(missing);
    }
    let validate = |path: &Path| -> io::Result<bool> {
        Ok(path.symlink_metadata()?.is_dir()
            && preserves_identity(installed, path)?
            && plist_matches(path, "SkyGlideLocalUpdates", "true")?
            && plist_matches(path, "SkyGlideSourceSHA256", &p.signed.sha256)?
            && check_bundle(path, &p.version).is_ok())
    };
    if !validate(&source).map_err(|_| INVALID)? {
        return Err(INVALID);
    }
    let dir = public.parent().ok_or(INSTALL)?.join("local");
    fs::create_dir(&dir).map_err(|_| INSTALL)?;
    let candidate = dir.join("SkyGlide.app");
    if !Command::new("/usr/bin/ditto")
        .arg(source)
        .arg(&candidate)
        .status()
        .map_err(|_| INSTALL)?
        .success()
        || !validate(&candidate).map_err(|_| INVALID)?
    {
        return Err(INVALID);
    }
    Ok(candidate)
}

fn install(p: &Package) -> Result<()> {
    if !p.signed.matches(&p.bytes) || p.signed.verify(&file(&p.version), KEY).is_err() {
        return Err(INVALID);
    }
    let dest = std::env::current_exe()
        .and_then(|exe| target(&exe))
        .map_err(|_| INSTALL)?;
    let parent = dest.parent().ok_or(INSTALL)?;
    let mut random = [0; 8];
    getrandom::getrandom(&mut random).map_err(|_| INSTALL)?;
    let token = u64::from_le_bytes(random);
    let work = parent.join(format!(".SkyGlide-{token:x}"));
    let token = format!("{token:016x}");
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
        .recursive(false)
        .create(&work)
        .map_err(|_| INSTALL)?;
    let result = stage(&work, p).map_err(|_| INSTALL).and_then(|new| {
        #[cfg(target_os = "macos")]
        let new = mac_candidate(
            &dest,
            new,
            p,
            std::env::var_os("HOME").as_deref().map(Path::new),
        )?;
        let backup = rollback::reserve(&dest, &token, &p.version).map_err(|_| INSTALL)?;
        let result = replace(&dest, &new, &backup, |path| restart(path, &token));
        if result.is_err() {
            rollback::discard_empty(&backup);
        }
        result.map_err(|_| INSTALL)
    });
    // This directory was created exclusively for our signed package. The
    // existing version and its backup are both outside it.
    let _ = fs::remove_dir_all(work);
    result
}

#[cfg(test)]
mod tests;
