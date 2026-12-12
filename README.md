# SkyGlide

Share a mouse between Windows PCs and Macs on a private local network. Turn **Keyboard follows mouse** on when you want to type on the other computer too.

**0.1.1 · development preview.** [Download the Windows and Mac builds](https://github.com/zoranmod/Skyglide/releases/tag/v0.1.1). The Windows and macOS applications share a Rust core. This build is for testing on computers you own. Physical cross-platform input, sleep, mixed display scaling and reconnects still need hardware testing.

## Set up

1. Run SkyGlide on two computers on the same trusted network. Left-click the tray or menu bar icon.
2. Select **Pair a computer** on both. Make sure both names and all six digits match before choosing **Codes match** on each computer. Cancel if anything looks unfamiliar. Pairing gives each computer permission to control the other.
3. In **Settings**, use the arrows to place computers from left to right, in the same order on both. Click **Done**, then close both panels. Open panels pause incoming control.
4. Move to an outside left or right edge, or click a connected computer in the panel. The mouse and keyboard symbols show where input goes. **Keyboard follows mouse** starts off.
5. **Press Esc twice within 400 ms** to return control. With automatic switching off, use the list to switch and double Esc to come back.

Pair each additional computer directly with the computers whose mouse you want to use. Each source keeps its own layout, with up to six computers in a row including itself. Its own monitors keep their operating system layout. SkyGlide skips offline computers and ignores screen corners and active drags.

To remove a computer, click **Settings**, then the × next to its name and **Remove**. Removing it on either side prevents reconnecting. Clear the old entry on the other side too before pairing again.

## Rename a computer

In **Settings**, click a name or the pencil next to it. Type a name and press Enter or **Save**. Use **Reset** to restore the original name. Esc cancels.

Your own SkyGlide name is shared with paired computers on reconnect. Saving a new name briefly reconnects them. Names you give other computers stay local and take priority over names they share. System hostnames and pairing keys stay unchanged. Use 0.1.1 or newer on both sides for name updates.

## Updates and local data

Open **Settings → Check for updates**. When a newer version is offered, choose **Download**, then **Install and restart**. Checks are manual. Version 0.x can receive newer numeric 0.x previews. SkyGlide downloads its own platform package from GitHub over HTTPS and verifies the signed file name, length and SHA-256 with the embedded Ed25519 public key. Updates keep a `.previous` copy next to the app and require write access to that folder. macOS permissions may need to be granted again after replacing an ad hoc signed app.

Your display names, preferences, device keys and pairings live in a single per-user file. Keep it private and separate from the application. Do not share it in bug reports or copy it to another computer.

- Windows — `%APPDATA%\SkyGlide\devices.v1`
- macOS — `~/Library/Application Support/SkyGlide/devices.v1`

## Platform notes

- **Windows** — Run the portable executable as a normal user. Opening it again brings back the panel. If the icon is hidden, open the arrow by the clock and drag SkyGlide onto the taskbar. If Windows asks, allow your private network only. Elevated windows and the secure desktop are outside the scope of this preview.
- **macOS** — Put SkyGlide.app in Applications. Allow Local Network and Accessibility, plus Input Monitoring if requested. Click the permission row to open the relevant pane under System Settings → Privacy & Security. If the app is missing, add it using **+**. Quit and reopen SkyGlide if requested. The Mac uses an opaque background. Screen Recording is never requested. The test bundle uses an ad hoc signature by default and is not notarized.
- **Keys** — The destination layout determines the characters. Windows Ctrl corresponds to Mac Command. Media keys and trackpad gestures are outside the current scope.
- **Network** — The two machines must be able to discover each other over local IPv4. SkyGlide uses UDP and TCP port 47919. Guest Wi-Fi, client isolation and firewalls can prevent pairing. No cloud service or Skyshot installation is required.

## Privacy and control

SkyGlide uses a distinct device identity, a Noise XX connection via [snow](https://docs.rs/snow/) and a user-confirmed comparison for new peers. Reconnects check the paired public key. The private configuration is protected with user DPAPI on Windows and a user-only file on macOS. Discovery exposes a stable device identifier to nearby computers. Pair only with computers you trust.

The app does not keep a typing history, share clipboard contents or transfer screen images. Windows samples the area under its own panel in memory for the glass material. The Mac does not sample the screen. Losing the active session releases the tracked buttons and keys. A physical click on the receiving computer also takes back control.

## Build

Use a current stable Rust toolchain. On Windows, install the MSVC build tools and Windows SDK. On macOS, install the Xcode command line tools.

```sh
cargo test --locked
cargo build --release --locked
```

The Windows binary is `target/release/skyglide.exe`. For the Mac app and ZIP, run `sh mac/bundle.sh` on a Mac. For a universal package install both Apple Darwin targets with rustup and add `--universal`.

The optional `cargo test preview -- --ignored` renders sample panels under `target/previews`. The test fixtures use fictional computers. See [hardware checks](docs/TESTING.md).

Maintainers can follow the [signed update instructions](docs/UPDATES.md) to publish a compatible release.

## License

Free software under [GPL-3.0-or-later](LICENSE). Drawing, glass, text, animation and window helpers are adapted from [Skyshot by zoranmod](https://github.com/zoranmod/skyshot/tree/0683cdebf81cea2073be6e82315af5dc6ad3453d), under the same license. SkyGlide uses separate preferences, pairing and device permissions.
