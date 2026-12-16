use super::*;
use ed25519_dalek::{Signer, SigningKey};
use serde_json::json;

fn windows_file(version: &str) -> String {
    format!("SkyGlide-{version}-Windows-x64.exe")
}

#[test]
fn windows_preview_is_only_offered_to_windows_once_published_with_manifest() {
    let mut release = json!({
        "tag_name":"v0.1.4", "draft":true, "prerelease":true,
        "assets":[{"name":windows_file("0.1.4"),"state":"uploaded"}]
    });
    let feed = |r: &serde_json::Value| serde_json::to_vec(&[r]).unwrap();
    let offered = |r: &serde_json::Value| latest_for(&feed(r), "0.1.3", windows_file).unwrap();
    assert!(offered(&release).is_none());
    release["draft"] = json!(false);
    assert!(offered(&release).is_none());
    release["assets"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name":MANIFEST,"state":"uploaded"}));
    assert_eq!(offered(&release).as_deref(), Some("0.1.4"));
    assert!(latest_for(&feed(&release), "0.1.3", |v| format!(
        "SkyGlide-{v}-macOS-Universal.zip"
    ))
    .unwrap()
    .is_none());
    release["draft"] = json!(true);
    assert!(offered(&release).is_none());
}

const WINDOWS_ASSETS: [&str; 3] = ["Windows-x64.exe", "Windows-x64.zip", "Windows-Setup.exe"];
const MAC_ASSETS: [&str; 2] = ["macOS-Universal.zip", "macOS-Installer.pkg"];

#[test]
#[ignore = "Checks the signed Windows release staged in target/windows-update"]
fn staged_windows_update() {
    verify_staged(Path::new("target/windows-update"), &WINDOWS_ASSETS);
}

#[test]
#[ignore = "Checks both platforms and the signed manifest in target/desktop-update"]
fn staged_desktop_update() {
    let mut names = WINDOWS_ASSETS.to_vec();
    names.extend(MAC_ASSETS);
    verify_staged(Path::new("target/desktop-update"), &names);
}

fn verify_staged(dir: &Path, suffixes: &[&str]) {
    let manifest = fs::read(dir.join(MANIFEST)).unwrap();
    assert!(manifest.len() <= 16384);
    let packages: HashMap<String, Signed> = serde_json::from_slice(&manifest).unwrap();
    assert_eq!(packages.len(), suffixes.len());
    for suffix in suffixes {
        let name = format!("SkyGlide-{CURRENT}-{suffix}");
        let signed = &packages[&name];
        signed.verify(&name, KEY).unwrap();
        assert!(signed.matches(&fs::read(dir.join(&name)).unwrap()));
        println!("Verified {name} ({} bytes)", signed.size);
    }
}

#[test]
#[ignore = "Verifies a published Windows preview from any build host without installing"]
fn public_windows_downloads() {
    let feed = get(RELEASES, 2 * 1024 * 1024).unwrap();
    let v = latest_for(&feed, "0.1.4", windows_file).unwrap().unwrap();
    assert_eq!(v, CURRENT);
    assert_eq!(
        latest_for(&feed, "0.1.3", windows_file).unwrap().as_deref(),
        Some(CURRENT)
    );
    assert!(latest_for(&feed, CURRENT, windows_file).unwrap().is_none());
    for suffix in WINDOWS_ASSETS {
        let name = format!("SkyGlide-{v}-{suffix}");
        let pkg = fetch_package(v.clone(), name.clone()).unwrap();
        println!("Verified {name} ({} bytes)", pkg.bytes.len());
    }
}

#[test]
fn release_selection_follows_version_and_platform() {
    let make = |v: &str, draft: bool, preview: bool| {
        json!({
            "tag_name":format!("v{v}"), "draft":draft, "prerelease":preview,
            "assets":[{"name":file(v),"state":"uploaded"},{"name":MANIFEST,"state":"uploaded"}]
        })
    };
    let list = serde_json::to_vec(&[
        make("0.1.2", false, false),
        make("0.1.15", false, true),
        make("1.1.0", true, false),
        make("1.2.3/../other", false, false),
        make("0.2.01", false, false),
        make("3.2.1", false, true),
        json!({"tag_name":"v0.5.0","draft":false,"prerelease":false,"assets":[]}),
    ])
    .unwrap();
    assert_eq!(latest(&list, "0.1.1").unwrap().as_deref(), Some("0.1.15"));
    assert!(latest(&list, "0.1.15").unwrap().is_none());
    assert!(latest(&list, "1.0.0").unwrap().is_none());
    let stable = serde_json::to_vec(&[
        make("1.0.0", false, false),
        make("1.0.1", false, true),
        make("1.0.2", true, false),
    ])
    .unwrap();
    assert_eq!(latest(&stable, "0.1.19").unwrap().as_deref(), Some("1.0.0"));
    assert!(latest(&stable, "1.0.0").unwrap().is_none());
    assert!(latest(b"{}", "0.1.0").is_err());
    assert!(download(CURRENT.into()).is_err());
}

#[test]
fn update_is_bound_to_version_platform_size_and_content() {
    let key = SigningKey::from_bytes(&[31u8; 32]); // test fixture, never the release key
    let encode = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let public = encode(key.verifying_key().as_bytes());
    let data = vec![42u8; 2048];
    let name = "SkyGlide-1.3.0-Windows-x64.exe";
    let digest = format!("{:x}", Sha256::digest(&data));
    let message = format!("SkyGlide update v1\n{name}\n2048\n{digest}\n");
    let mut signed = Signed {
        size: data.len(),
        sha256: digest,
        signature: encode(&key.sign(message.as_bytes()).to_bytes()),
    };
    assert!(signed.matches(&data));
    assert!(signed.verify(name, &public).is_ok());
    assert!(signed.verify(name, KEY).is_err());
    assert!(signed
        .verify("SkyGlide-1.3.0-macOS-Universal.zip", &public)
        .is_err());
    assert!(signed
        .verify("SkyGlide-2.0.0-Windows-x64.exe", &public)
        .is_err());
    assert!(!signed.matches(&vec![43; 2048]));
    signed.size -= 1;
    assert!(signed.verify(name, &public).is_err());
    assert!(!signed.matches(&data));
    assert!(VerifyingKey::from_bytes(&hex(KEY.trim()).unwrap()).is_ok());
}

#[test]
fn mismatched_clicks_cannot_install_or_download() {
    let mut u = Updater::default();
    assert!(!u.click(Step::Install));
    assert!(!u.click(Step::Download));
    assert_eq!(u.button().1, Some(Step::Check));
    let (tx, rx) = mpsc::sync_channel(1);
    u.pending = Some(rx);
    u.status = Status::Checking;
    assert_eq!(u.button().1, None);
    assert!(!u.poll());
    tx.send(Ok(Status::Offer("1.2.3".into()))).unwrap();
    assert!(u.poll());
    assert_eq!(u.button().1, Some(Step::Download));
    assert!(!u.click(Step::Install));
    assert!(!u.click(Step::Check));
    assert_eq!(u.button().1, Some(Step::Download));
}

#[test]
fn failed_handoff_restores_the_previous_app() {
    let dir = std::env::temp_dir().join(format!("skyglide-swap-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("current");
    let new = dir.join("new");
    let old = dir.join("old");
    save_new(&path, b"old").unwrap();
    assert!(replace(&path, &new, &old, |_| panic!()).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"old");
    save_new(&new, b"new").unwrap();
    assert!(replace(&path, &new, &old, |_| Err(
        io::ErrorKind::PermissionDenied.into()
    ))
    .is_err());
    assert_eq!(fs::read(&path).unwrap(), b"old");
    assert_eq!(fs::read(&new).unwrap(), b"new");
    replace(&path, &new, &old, |_| Ok(())).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"new");
    assert_eq!(fs::read(&old).unwrap(), b"old");
    assert!(replace(&path, &new, &old, |_| panic!()).is_err());
    fs::remove_file(old).unwrap();
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
#[ignore = "Manual post-release check of the public packages without installing"]
fn public_downloads() {
    let list = get(RELEASES, 2 * 1024 * 1024).unwrap();
    let v = latest(&list, "0.0.0").unwrap().unwrap();
    assert_eq!(v, CURRENT);
    assert!(latest(&list, CURRENT).unwrap().is_none());
    for suffix in WINDOWS_ASSETS.into_iter().chain(MAC_ASSETS) {
        let name = format!("SkyGlide-{v}-{suffix}");
        let pkg = fetch_package(v.clone(), name.clone()).unwrap();
        println!("Verified {name} ({} bytes)", pkg.bytes.len());
    }
}

#[cfg(windows)]
#[test]
fn replace_a_running_windows_test_copy() {
    // The child runs only this test from a private, throwaway copy of the test
    // binary. No tray entry, device registration, hooks or network are started.
    let exe = std::env::current_exe().unwrap();
    let child = "SkyGlide-upgrade-test.exe";
    if exe.file_name().unwrap() == child {
        let dir = exe.parent().unwrap();
        let new = dir.join("replacement");
        let old = dir.join("previous");
        save_new(&new, b"verified test payload").unwrap();
        replace(&exe, &new, &old, |path| {
            assert_eq!(fs::read(path).unwrap(), b"verified test payload");
            Ok(())
        })
        .unwrap();
        return;
    }
    let dir = std::env::temp_dir().join(format!("skyglide-running-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let copy = dir.join(child);
    fs::copy(&exe, &copy).unwrap();
    let result = Command::new(&copy)
        .args([
            "--exact",
            "update::tests::replace_a_running_windows_test_copy",
        ])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stdout)
    );
    assert_eq!(fs::read(&copy).unwrap(), b"verified test payload");
    fs::remove_file(copy).unwrap();
    fs::remove_file(dir.join("previous")).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "Needs the universal ZIP produced by mac/bundle.sh"]
fn check_mac_update_bundle() {
    let bytes = fs::read("target/SkyGlide-macOS.zip").unwrap();
    let signed = Signed {
        size: bytes.len(),
        sha256: format!("{:x}", Sha256::digest(&bytes)),
        signature: String::new(),
    };
    let pkg = Package {
        version: CURRENT.into(),
        signed,
        bytes,
    };
    let dir = PathBuf::from(format!("target/mac-stage-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let staged = stage(&dir, &pkg).unwrap();
    assert_eq!(
        target(&staged.join("Contents/MacOS/SkyGlide")).unwrap(),
        staged
    );
    let original = Path::new("target/SkyGlide.app");
    assert!(preserves_identity(original, &staged).unwrap());
    // Only the disposable extracted copy is re-signed. A certificate-signed
    // installation must reject this downgrade, even for the same bundle ID.
    let signed = Command::new("/usr/bin/codesign")
        .args(["-d", "-v"])
        .arg(original)
        .output()
        .unwrap();
    assert!(signed.status.success());
    if !String::from_utf8_lossy(&signed.stderr).contains("Signature=adhoc") {
        assert!(Command::new("/usr/bin/codesign")
            .args(["--force", "--sign", "-"])
            .arg(&staged)
            .status()
            .unwrap()
            .success());
        assert!(!preserves_identity(original, &staged).unwrap());
        assert!(preserves_identity(&staged, original).unwrap());
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "Needs a local-enabled target/SkyGlide.app and a prepared test home"]
fn local_mac_preview() {
    let home = PathBuf::from(std::env::var_os("SKYGLIDE_PREPARE_HOME").unwrap());
    let repo = Path::new("target/desktop-update");
    let mut signed: HashMap<String, Signed> =
        serde_json::from_slice(&fs::read(repo.join(MANIFEST)).unwrap()).unwrap();
    let name = file(CURRENT);
    let mut pkg = Package {
        signed: signed.remove(&name).unwrap(),
        bytes: fs::read(repo.join(&name)).unwrap(),
        version: CURRENT.into(),
    };
    pkg.signed.verify(&name, KEY).unwrap();
    assert!(pkg.signed.matches(&pkg.bytes));
    let dir = PathBuf::from(format!("target/local-preview-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let copy = |from: &Path, to: &Path| {
        assert!(Command::new("/usr/bin/ditto")
            .arg(from)
            .arg(to)
            .status()
            .unwrap()
            .success());
    };
    let installed = dir.join("Installed.app");
    copy(Path::new("target/SkyGlide.app"), &installed);
    let public = stage(&dir, &pkg).unwrap();
    let select =
        |pkg: &Package, root: &Path| mac_candidate(&installed, public.clone(), pkg, Some(root));
    assert_eq!(select(&pkg, &dir), Err("Local update not prepared"));
    let cache = Path::new("Library/Application Support/SkyGlideUpdates");
    let source = cache.join(&pkg.signed.sha256).join("SkyGlide.update");
    let wrong_hash = "a".repeat(64);
    let wrong = dir.join(cache).join(&wrong_hash).join("SkyGlide.update");
    copy(&home.join(&source), &wrong);
    let original = std::mem::replace(&mut pkg.signed.sha256, wrong_hash);
    assert_eq!(select(&pkg, &dir), Err(INVALID));
    pkg.signed.sha256 = original;
    copy(&home.join(&source), &dir.join(&source));
    fs::write(
        dir.join(&source).join("Contents/Resources/LICENSE"),
        b"changed",
    )
    .unwrap();
    assert_eq!(select(&pkg, &dir), Err(INVALID));
    pkg.version = "0.0.0".into();
    assert_eq!(select(&pkg, &home), Err(INVALID));
    pkg.version = CURRENT.into();
    let new = select(&pkg, &home).unwrap();
    assert_ne!(new, public);
    let backup = dir.join("Previous.app");
    replace(&installed, &new, &backup, |path| {
        assert!(preserves_identity(&backup, path)?);
        assert!(plist_matches(
            path,
            "SkyGlideSourceSHA256",
            &pkg.signed.sha256
        )?);
        Ok(())
    })
    .unwrap();
    assert!(preserves_identity(&installed, &backup).unwrap());
    fs::remove_dir_all(dir).unwrap();
}
