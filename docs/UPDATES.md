# Publishing a signed update

## Desktop releases from 0.1.9

1. Bump Cargo.toml and Cargo.lock, push to main, and verify both desktop jobs for the exact commit. Create a GitHub draft release tagged `vVERSION` targeting its full 40-character commit SHA. Set the prerelease flag for 0.x only. A 1.x draft must have that flag off. Use an authenticated GitHub CLI on both machines. Set `SKYGLIDE_GH` to its absolute path if it is outside PATH.
2. In an empty staging directory collect the five public artifacts from that build. Use `SkyGlide-VERSION-` followed by `Windows-x64.exe`, `Windows-x64.zip`, `Windows-Setup.exe`, `macOS-Universal.zip` and `macOS-Installer.pkg`. Keep the original Mac ZIP intact. Verify the build and each artifact digest before signing.
3. Under the original Windows signing profile, run `python tools/sign_update.py VERSION DIRECTORY` with Python and cryptography. Upload the five files and `SkyGlide-updates.pending.json` unchanged to the draft. Keep the signing identity and all development builds private.
4. Wait for the [Mac checker](#local-preview-updates) to rename the manifest to `SkyGlide-updates.json`. If the Mac is asleep, offline or cannot sign, leave the draft unpublished. Never rename the manifest manually. A pending manifest does not qualify for in-app updates.
5. Download all six files from the ready draft into `target/desktop-update`. Run `cargo test --locked staged_desktop_update -- --ignored --nocapture`. Once publication has been authorized, run `python tools/preview.py publish VERSION FULL_COMMIT_SHA` on Windows or the Mac. The command checks the draft, signatures, all five downloads, main and CI before publishing. A 1.x release becomes Latest. A 0.x preview stays a prerelease. Direct publication via the GitHub UI or a different API client bypasses this check.
6. Verify the published files with `cargo test --locked public_downloads -- --ignored --nocapture`. The Windows updater uses the EXE and macOS uses the universal ZIP.

The verification key is in `assets/update.pub`. The private signing identity in `.signing/release.ed25519.dpapi` is protected by the Windows user profile. Keep a secure backup of the identity and the profile required to decrypt it. Changing the verification key requires a migration signed by the previous identity or a manual install. Never publish the private file or a device settings file.

The update signature is separate from Authenticode or Apple notarization. The update path never changes system permissions or asks for administrator privileges. If a folder is read-only, install manually in a writable location.

## Windows-only preview

Use the Windows EXE, portable ZIP and Setup from the same verified CI run. Attach only those three files to a draft preview targeting the tested commit. On the original Windows signing profile, verify the filenames and hashes and run `python tools/sign_update.py --windows-only 0.1.5 PATH_TO_FOLDER` with the release version. Attach the generated `SkyGlide-updates.json` to the draft. Keep the private signing identity on the signing computer.

Download the four draft files to `target/windows-update` and run `cargo test --locked staged_windows_update -- --ignored --nocapture`. Publish after verification and run `cargo test --locked public_windows_downloads -- --ignored --nocapture` to check the live feed and all Windows packages. The Mac updater skips releases without a Mac ZIP.

## macOS identity across releases

The hosted macOS job uses ad hoc signing for tests. Prepare public Mac packages with a consistent Developer ID Application identity on a signing machine. Set `SKYGLIDE_SIGN` for `sh mac/bundle.sh --universal` and `SKYGLIDE_INSTALLER_SIGN` to the Developer ID Installer identity for `sh mac/installer.sh`. Complete distribution signing and notarization before creating the update manifest. Keep Apple Development builds local.

For 1.0.0 the maintainer explicitly approved the same ad hoc CI exception as for the previews. Disclose the unsigned installer and missing notarization in the release notes. This exception does not carry forward automatically.

The 0.1.6, 0.1.7, 0.1.8, 0.1.9, 0.1.10, 0.1.11, 0.1.12, 0.1.13, 0.1.14, 0.1.15, 0.1.16, 0.1.17, 0.1.18 and 0.1.19 development previews use an explicit exception for the ad hoc CI build, as in 0.1.3. Their release notes warn about Gatekeeper and fresh input permissions. Certificate-signed local installations retain their original identity and cannot upgrade using the ad hoc ZIP.

Run `cargo test --locked check_mac_update_bundle -- --ignored` on the signing machine. For a certificate-signed build the test also checks that a disposable ad hoc replacement is rejected. Before swapping bundles, the updater verifies the new app against the installed app's designated requirement. A deliberate change of signing identity requires a manual install and may need fresh approval from the user. Legacy ad hoc copies can migrate through the signed update channel.

## Local preview updates

This is an optional maintainer tool for the ad hoc preview channel. Public installations never need the checker. Bootstrap the signing Mac once with `SKYGLIDE_LOCAL_UPDATES=1 SKYGLIDE_SIGN="Apple Development" sh mac/bundle.sh --universal` and install that build. Keep the local flag unset on CI. The public plist advertises the protocol separately from the opt-in.

Run `python3 mac/install-preview-watcher.py` on the signing Mac with Xcode command line tools and authenticated GitHub CLI. The per-user launch agent checks every five minutes while logged in. It runs a fixed local copy of the checker. Rerun the installer after reviewing checker changes. Use `python3 mac/install-preview-watcher.py --disable` to unload it. Logs are under `~/Library/Application Support/SkyGlidePreview/`. To check a specific draft immediately use `python3 tools/preview.py prepare VERSION FULL_COMMIT_SHA`.

Only pending desktop drafts are processed. A watcher installed before 1.0 only handles 0.x. For 1.x, run the current prepare command manually or update the watcher after review. The checker verifies CI, all five Ed25519 signatures and GitHub digests, downloads the Mac ZIP, checks bundle identity, version and both architectures, and signs a private copy with the installed Apple Development identity. It rechecks the signature and source hash before renaming the draft manifest. It never uploads the private copy, installs the app or publishes a release. The checker cannot substitute for Developer ID signing and notarization.

The private cache is `~/Library/Application Support/SkyGlideUpdates/<sha256>/SkyGlide.update`. The opted-in updater verifies both the GitHub release and this local package. If the cache is lost, stage all six signed files for the matching version in `target/desktop-update` and run `sh mac/prepare-local-update.sh` on that revision. To test against an isolated cache, export `SKYGLIDE_PREPARE_HOME` pointing to a temporary directory before recovery and run `cargo test --locked local_mac_preview -- --ignored` with an opted-in target/SkyGlide.app.
