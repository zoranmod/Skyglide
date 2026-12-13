# Publishing a signed update

1. Increase the version in Cargo.toml and Cargo.lock. Use a numeric version such as `0.1.2` and a GitHub tag such as `v0.1.2`. Verify both native jobs for the exact commit.
2. Prepare `SkyGlide-0.1.2-Windows-x64.exe`, `SkyGlide-0.1.2-Windows-x64.zip`, `SkyGlide-0.1.2-macOS-Universal.zip`, `SkyGlide-0.1.2-Windows-Setup.exe` and `SkyGlide-0.1.2-macOS-Installer.pkg` in one folder. Keep the Mac ZIP produced by ditto intact. Check the build artifacts and their digests before signing.
3. Under the original Windows signing profile, use Python with the cryptography package to run `python tools/sign_update.py 0.1.2 PATH_TO_FOLDER`. The script creates `SkyGlide-updates.json`. Its Ed25519 signatures bind each exact file name, byte length and SHA-256. The Windows updater downloads the EXE and the Mac updater downloads the universal ZIP.
4. Attach all five packages and the signed manifest to the GitHub release for that tag. Keep the signing identity private. Before publishing, download the five packages and manifest from the draft to `target/desktop-update` and run `cargo test --locked staged_desktop_update -- --ignored --nocapture`.
5. For an ad hoc preview with a local Apple Development installation, complete [Local preview updates](#local-preview-updates) on the signing Mac before publishing. Check `cargo test --locked public_downloads -- --ignored --nocapture` from the published revision to verify all five live downloads without installing them.

The verification key is in `assets/update.pub`. The private signing identity in `.signing/release.ed25519.dpapi` is protected by the Windows user profile. Keep a secure backup of the identity and the profile required to decrypt it. Changing the verification key requires a migration signed by the previous identity or a manual install. Never publish the private file or a device settings file.

The update signature is separate from Authenticode or Apple notarization. The update path never changes system permissions or asks for administrator privileges. If a folder is read-only, install manually in a writable location.

## Windows-only preview

Use the Windows EXE, portable ZIP and Setup from the same verified CI run. Attach only those three files to a draft preview targeting the tested commit. On the original Windows signing profile, verify the filenames and hashes and run `python tools/sign_update.py --windows-only 0.1.5 PATH_TO_FOLDER` with the release version. Attach the generated `SkyGlide-updates.json` to the draft. Keep the private signing identity on the signing computer.

Download the four draft files to `target/windows-update` and run `cargo test --locked staged_windows_update -- --ignored --nocapture`. Publish after verification and run `cargo test --locked public_windows_downloads -- --ignored --nocapture` to check the live feed and all Windows packages. The Mac updater skips releases without a Mac ZIP.

## macOS identity across releases

The hosted macOS job uses ad hoc signing for tests. Prepare public Mac packages with a consistent Developer ID Application identity on a signing machine. Set `SKYGLIDE_SIGN` for `sh mac/bundle.sh --universal` and `SKYGLIDE_INSTALLER_SIGN` to the Developer ID Installer identity for `sh mac/installer.sh`. Complete distribution signing and notarization before creating the update manifest. Keep Apple Development builds local.

The 0.1.6, 0.1.7, 0.1.8 and 0.1.9 development previews use an explicit exception for the ad hoc CI build, as in 0.1.3. Their release notes warn about Gatekeeper and fresh input permissions. Certificate-signed local installations retain their original identity and cannot upgrade using the ad hoc ZIP.

Run `cargo test --locked check_mac_update_bundle -- --ignored` on the signing machine. For a certificate-signed build the test also checks that a disposable ad hoc replacement is rejected. Before swapping bundles, the updater verifies the new app against the installed app's designated requirement. A deliberate change of signing identity requires a manual install and may need fresh approval from the user. Legacy ad hoc copies can migrate through the signed update channel.

## Local preview updates

The owner's Mac has a one-time local 0.1.7 build with this updater. The public 0.1.7 tag predates this change. Include the updater code in subsequent builds. To bootstrap another development Mac, build once with `SKYGLIDE_LOCAL_UPDATES=1 SKYGLIDE_SIGN="Apple Development" sh mac/bundle.sh --universal` and install the resulting app with the same identity. Leave the flag unset for public builds.

For each new ad hoc desktop preview, run the following on the owner's Mac after staging the signed draft and before publishing. Use the same Apple Development identity as the installed app.

```sh
SKYGLIDE_SIGN="Apple Development" sh mac/prepare-local-update.sh
```

The script verifies the Ed25519 manifest and staged files, extracts the exact public ZIP, adds the ZIP's SHA-256 and local opt-in to the plist and signs that copy. It stores the result under `~/Library/Application Support/SkyGlideUpdates/<sha256>/SkyGlide.update`. Keep that folder private. Upload only the original release assets. If the public ZIP changes, prepare the new digest before publishing.

The usual **Check for updates → Download → Install and restart** flow still verifies the GitHub release. An opted-in app uses the local copy only for a verified ad hoc preview. It checks the local signature against the installed identity, version, executable, bundle ID and source digest before and after copying. An absent package shows **Local update not prepared**. Prepare it and retry. The app never signs downloaded code.

To test with a disposable cache, use an opted-in `target/SkyGlide.app` and run these commands with the staged files. The test swaps throwaway copies without launching them.

```sh
export SKYGLIDE_PREPARE_HOME="$(mktemp -d "$PWD/target/local-update-test.XXXXXXXX")"
SKYGLIDE_SIGN="Apple Development" sh mac/prepare-local-update.sh
cargo test --locked local_mac_preview -- --ignored
unset SKYGLIDE_PREPARE_HOME
```
