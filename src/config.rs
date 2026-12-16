//! Per-user data. Neither keys nor preferences are shared with other Sky applications.
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::PathBuf,
};

pub type Id = [u8; 32];
pub const MAX: usize = 6;
pub const SUITE: &str = "Noise_XX_25519_ChaChaPoly_BLAKE2s";

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Peer {
    pub id: Id,
    pub name: String,
    pub mac: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
}

impl Peer {
    pub fn label(&self) -> &str {
        self.alias.as_deref().unwrap_or(&self.name)
    }
    pub fn rename(&mut self, value: &str) {
        self.alias = (!value.trim().is_empty() && value.trim() != self.name).then(|| clean(value));
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct Settings {
    pub private: Id,
    pub me: Id,
    pub row: Vec<Peer>,
    // Local preference, never advertised. Keep the pairing and its cell.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paused: Vec<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stack: Option<crate::layout::Stack>,
    pub auto: bool,
    #[serde(default = "default_resistance")]
    pub edge_resistance: bool,
    pub keyboard: bool,
    pub theme: u8,
}

fn default_resistance() -> bool {
    true
}

pub fn dir() -> PathBuf {
    #[cfg(windows)]
    let path = PathBuf::from(std::env::var_os("APPDATA").expect("Missing AppData"));
    #[cfg(target_os = "macos")]
    let path = PathBuf::from(std::env::var_os("HOME").expect("Missing home"))
        .join("Library/Application Support");
    path.join("SkyGlide")
}

pub const NAME_LIMIT: usize = 32;
pub fn name_char(c: char) -> bool {
    c.is_alphanumeric() || " -._()'’".contains(c)
}
pub fn clean(name: &str) -> String {
    let s: String = name
        .chars()
        .filter(|c| name_char(*c))
        .take(NAME_LIMIT)
        .collect();
    let s = s.trim();
    if s.is_empty() {
        "Computer".to_string()
    } else {
        s.to_string()
    }
}

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

impl Settings {
    pub fn new(name: &str) -> io::Result<Self> {
        let kp = snow::Builder::new(SUITE.parse().map_err(|_| invalid())?)
            .generate_keypair()
            .map_err(|_| invalid())?;
        let me: Id = kp.public.try_into().map_err(|_| invalid())?;
        let local = Peer {
            id: me,
            name: clean(name),
            mac: cfg!(target_os = "macos"),
            alias: None,
        };
        Ok(Self {
            me,
            private: kp.private.try_into().map_err(|_| invalid())?,
            row: vec![local],
            paused: Vec::new(),
            stack: None,
            auto: true,
            edge_resistance: default_resistance(),
            keyboard: false,
            theme: 1,
        })
    }
    pub fn local(&self) -> &Peer {
        self.row.iter().find(|p| p.id == self.me).unwrap()
    }
    pub fn load(name: &str) -> io::Result<Self> {
        let path = dir().join("devices.v1");
        let previous: Option<Self> = match fs::read(path) {
            Ok(data) => {
                #[cfg(windows)]
                let data = protect(&data, false)?;
                Some(serde_json::from_slice(&data)?)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        let (cfg, changed) = Self::prepare(previous, name)?;
        if changed {
            cfg.save()?;
        }
        Ok(cfg)
    }

    fn prepare(previous: Option<Self>, name: &str) -> io::Result<(Self, bool)> {
        let mut cfg = match &previous {
            Some(old) => old.clone(),
            None => Self::new(name)?,
        };
        if cfg.row.len() > MAX
            || !cfg.row.iter().any(|p| p.id == cfg.me)
            || cfg
                .row
                .iter()
                .enumerate()
                .any(|(i, p)| cfg.row[..i].iter().any(|r| r.id == p.id))
        {
            return Err(invalid());
        }
        for p in &mut cfg.row {
            p.alias = p
                .alias
                .take()
                .filter(|s| !s.trim().is_empty())
                .map(|s| clean(&s));
            if p.id == cfg.me {
                p.name = clean(name);
                p.mac = cfg!(target_os = "macos")
            }
        }
        cfg.paused
            .retain(|id| *id != cfg.me && cfg.row.iter().any(|p| p.id == *id));
        cfg.paused.sort_unstable();
        cfg.paused.dedup();
        cfg.normalize_layout();
        cfg.theme = cfg.theme.min(2);
        let changed = previous.as_ref() != Some(&cfg);
        Ok((cfg, changed))
    }
    pub fn save(&self) -> io::Result<()> {
        let data = serde_json::to_vec(self)?;
        #[cfg(windows)]
        let data = protect(&data, true)?;
        let d = dir();
        fs::create_dir_all(&d)?;
        let tmp = d.join("devices.v1.new");
        let mut opts = fs::OpenOptions::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            fs::set_permissions(&d, fs::Permissions::from_mode(0o700))?;
            opts.mode(0o600);
        }
        if tmp.exists() {
            fs::remove_file(&tmp)?;
        }
        let mut f = opts.create_new(true).write(true).open(&tmp)?;
        f.write_all(&data)?;
        f.sync_all()?;
        drop(f);
        fs::rename(tmp, d.join("devices.v1"))
    }
}

#[cfg(windows)]
fn protect(bytes: &[u8], seal: bool) -> io::Result<Vec<u8>> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
    unsafe {
        let input = CRYPT_INTEGER_BLOB {
            cbData: bytes.len().try_into().map_err(|_| invalid())?,
            pbData: bytes.as_ptr().cast_mut(),
        };
        let mut out = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: null_mut(),
        };
        let ok = if seal {
            CryptProtectData(
                &input,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 || out.pbData.is_null() {
            return Err(io::Error::last_os_error());
        }
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData.cast());
        Ok(v)
    }
}

#[test]
#[cfg(windows)]
fn settings_seal_round_trips_in_memory() {
    let original = b"SkyGlide test configuration";
    let sealed = protect(original, true).unwrap();
    assert_ne!(&sealed, original);
    assert_eq!(protect(&sealed, false).unwrap(), original);
}

#[test]
fn startup_only_saves_new_or_changed_settings() {
    let (mut cfg, changed) = Settings::prepare(None, "Test").unwrap();
    assert!(changed);
    assert!(!Settings::prepare(Some(cfg.clone()), "Test").unwrap().1);
    assert!(Settings::prepare(Some(cfg.clone()), "Renamed").unwrap().1);
    cfg.theme = 99;
    let (cfg, changed) = Settings::prepare(Some(cfg), "Test").unwrap();
    assert!(changed && cfg.theme == 2);
    assert!(!Settings::prepare(Some(cfg), "Test").unwrap().1);
}
