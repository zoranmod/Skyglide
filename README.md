# SkyGlide

Share a mouse between Windows PCs and Macs on a private local network. Turn **Keyboard follows mouse** on when you want to type on the other computer too.

**0.1.0 · development preview.** The Windows and macOS applications share a Rust core. This build is for testing on computers you own. Physical cross-platform input, sleep, mixed display scaling and reconnects still need hardware testing.

## Set up

1. Run SkyGlide on two computers on the same trusted network. Left-click the tray or menu bar icon.
2. Select **Pair a computer** on both. Make sure both names and all six digits match before choosing **Codes match** on each computer. Cancel if anything looks unfamiliar. Pairing gives each computer permission to control the other.
3. In **Settings**, use the arrows to place computers from left to right, in the same order on both. Click **Done**, then close both panels. Open panels pause incoming control.
4. Move to an outside left or right edge, or click a connected computer in the panel. The mouse and keyboard symbols show where input goes. **Keyboard follows mouse** starts off.
5. **Press Esc twice within 400 ms** to return control. With automatic switching off, use the list to switch and double Esc to come back.

Pair each additional computer directly with the computers whose mouse you want to use. Each source keeps its own layout, with up to six computers in a row including itself. Its own monitors keep their operating system layout. SkyGlide skips offline computers and ignores screen corners and active drags.

To remove a computer, click **Settings**, then the × next to its name and **Remove**. Removing it on either side prevents reconnecting. Clear the old entry on the other side too before pairing again.

## Platform notes

- **Windows** — Run the portable executable as a normal user. If Windows asks, allow your private network only. Elevated windows and the secure desktop are outside the scope of this preview.
- **macOS** — Put SkyGlide.app in Applications. Allow Local Network and Accessibility, plus Input Monitoring if requested. Click the permissions row in the panel if needed. The Mac uses an opaque background. Screen Recording is never requested. The test bundle uses an ad hoc signature by default and is not notarized.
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

## License

Free software under [GPL-3.0-or-later](LICENSE). Drawing, glass, text, animation and window helpers are adapted from [Skyshot by zoranmod](https://github.com/zoranmod/skyshot/tree/0683cdebf81cea2073be6e82315af5dc6ad3453d), under the same license. SkyGlide uses separate preferences, pairing and device permissions.
