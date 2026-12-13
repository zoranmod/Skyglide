# SkyGlide

Share a mouse between Windows PCs and Macs on a private local network. Turn **Keyboard follows mouse** on when you want to type on the other computer too.

**Windows and macOS 0.1.7 · development preview.** [All releases](https://github.com/zoranmod/Skyglide/releases). The Windows and macOS applications share a Rust core. This build is for testing on computers you own. Physical cross-platform input, sleep, mixed display scaling and reconnects still need hardware testing.

## Install

Quit any running copy before using a standalone installer. Use one copy per computer. Installers leave existing names, settings and pairings in your profile.

- **Windows x64** — In SkyGlide, open **Settings → Check for updates**, then choose **Download 0.1.7** and **Install 0.1.7 and restart**. For a new installation, [download Windows Setup](https://github.com/zoranmod/Skyglide/releases/download/v0.1.7/SkyGlide-0.1.7-Windows-Setup.exe). Setup installs in `%LOCALAPPDATA%\Programs\SkyGlide` and adds a Start menu shortcut for this user. If you prefer the portable EXE, keep it in a writable folder and skip Setup.
- **macOS 13 or later** — [Download the Mac installer](https://github.com/zoranmod/Skyglide/releases/download/v0.1.7/SkyGlide-0.1.7-macOS-Installer.pkg). Open the PKG and follow Installer. Open **Finder → Applications → SkyGlide** afterwards. The app supports Apple silicon and Intel. If you were running it from Downloads, use the Applications copy from now on.

The in-app updater verifies an Ed25519 signature for each platform. The Windows preview has no Authenticode publisher certificate. The public Mac preview is ad hoc signed, the PKG is unsigned and neither is notarized by Apple. macOS may block the package or request fresh input permissions. Keep system protections enabled. If your Mac uses a locally certificate-signed build, keep the same identity when upgrading. Its updater will reject a replacement with an ad hoc signature.

## Set up

1. Run SkyGlide on two computers on the same trusted network. Left-click the tray or menu bar icon.
2. Select **Pair a computer** on both. Make sure both names and all six digits match before choosing **Codes match** on each computer. Cancel if anything looks unfamiliar. Pairing gives each computer permission to control the other.
3. On the main panel, drag the numbered screens left or right to match your desk. With two computers, click **Swap sides** to reverse the order in one step. Set the same order on each computer. The local screen says **This PC** or **This Mac**.
4. Move to an outside left or right edge, or click a connected screen in the panel. The main panel closes on handoff. Settings, pairing, renaming and removal pause automatic switching and incoming control. The mouse and keyboard symbols show where input goes. **Keyboard follows mouse** starts off.
5. **Press Esc twice within 400 ms** to return control. With automatic switching off, click a connected screen to switch and double Esc to come back.

Pair each additional computer directly with the computers whose mouse you want to use. Each source keeps its own layout, with up to six computers in a row including itself. Its own monitors keep their operating system layout. SkyGlide skips offline computers and ignores screen corners and active drags.

Drop inside the row to save the order. Press Esc during a drag or drop outside the row to cancel it. You can also select a screen and use the left and right keys. A blue ripple follows the height of the pointer at the edge. A faster push or a sudden acceleration brightens the crest and increases the rebound. The animation respects the system's reduced motion setting.

### Switching between a trackpad and a second mouse

**Settings → Edge resistance** is on by default in builds from this source. With **Auto switch** on, touching a connected edge starts a small blue wave. Keep pushing outward for at least 180 ms to cross. The initial impact does not count toward the push. Pausing for 300 ms, backing away, clicking or scrolling clears it. Turn resistance off to switch immediately at the edge. Selecting a computer in the panel still switches directly.

When several movements arrive together, SkyGlide processes each movement and displays the latest pointer position. Dragging keeps the full sequence.

The computer with the physical mouse or trackpad sets resistance in both directions when both apps are updated. An older computer can still connect, but its own physical mouse can leave its screen immediately and its app cannot draw the pressure preview. Reduced motion hides the animation without changing how much movement you need.

In builds from this source, moving the receiving computer's own pointer returns control to that computer. It releases any forwarded buttons and keys and ignores late input from the previous session. Crossing at an edge preserves the pointer's relative height. Manual selection in the panel starts at the center.

For coordinated hiding, check the build label at the bottom of **Settings** on both computers. After an automatic return or a change of mouse, the hidden computer waits for the other computer to hide its pointer before showing its own. A brief pause prevents accidental switching when both mice are moving. A drag keeps control until the button is released. A first click on a hidden desktop requests control without activating anything underneath. Losing the connection restores local control. On macOS, SkyGlide parks the pointer at the far right edge and covers its tip with a small panel that displays a transparent cursor. The panel steps aside for local keystrokes and returns on pointer motion. A stationary cursor can be visible at the edge during local typing. Older versions can connect but do not support the full handoff.

To remove a computer, open **Settings**, select its screen, then the × next to the rename control and **Remove**. Removing it on either side prevents reconnecting. Clear the old entry on the other side too before pairing again.

## Start at login

Open **Settings → Start at login** to start SkyGlide in the tray or menu bar when you sign in. This is off by default. On Windows, the preference points to the running executable. If you move your portable copy, switch it off before moving and back on from the new folder. On macOS, open the Applications copy and approve it in **System Settings → General → Login Items** if required. The operating system stores this preference separately from paired devices.

## Rename a computer

In **Settings**, select a screen and choose **Rename**. Type a name and press Enter or **Save**. Use **Reset** to restore the original name. Esc cancels.

Your own SkyGlide name is shared with paired computers on reconnect. Saving a new name briefly reconnects them. Names you give other computers stay local and take priority over names they share. System hostnames and pairing keys stay unchanged. Use 0.1.1 or newer on both sides for name updates.

## Updates and local data

Open **Settings → Check for updates**. When a newer version is offered, choose **Download**, then **Install and restart**. Checks are manual. Version 0.x can receive newer numeric 0.x previews. SkyGlide downloads its own platform package from GitHub over HTTPS and verifies the signed file name, length and SHA-256 with the embedded Ed25519 public key. Updates keep a `.previous` copy next to the app and require write access to that folder. macOS permissions may need to be granted again after replacing an ad hoc signed app.

Your display names, preferences, device keys and pairings live in a single per-user file. Keep it private and separate from the application. Do not share it in bug reports or copy it to another computer.

- Windows — `%APPDATA%\SkyGlide\devices.v1`
- macOS — `~/Library/Application Support/SkyGlide/devices.v1`

## Platform notes

- **Windows** — Run SkyGlide as a normal user. Opening it again brings back the panel. If the icon is hidden, open the arrow by the clock and drag SkyGlide onto the taskbar. If Windows asks, allow your private network only. Elevated windows and the secure desktop are outside the scope of this preview.
- **macOS** — Open the copy in Applications and allow Local Network for pairing. When connected to a paired computer, click the warning in the SkyGlide panel to request mouse and keyboard event access. On macOS 27.0–27.2.x look under **Privacy & Security → Device Control and Data Access**. On earlier systems the pane is called **Accessibility**. From 27.3, follow the system prompt for event control under **System & App Protection Override** and limit access to the apps you need. Only grant input access to a build you trust. SkyGlide does not require Full Disk Access or Screen Recording.
- **If a Mac permission looks enabled but the warning remains** — An enabled entry can refer to an older signature. Switching it off and on can leave the old signature in place. If you trust the installed copy, quit SkyGlide, select its name in the affected list, use **−** to remove only that entry, then **+** to add **Applications → SkyGlide**. Confirm the system prompt and reopen that copy. On systems without these controls, follow the system prompt. See [Apple's signing guide](https://developer.apple.com/documentation/technotes/tn3127-inside-code-signing-requirements) and [macOS 27.3 privacy changes](https://developer.apple.com/documentation/macos-release-notes/macos-27_3-release-notes).
- **If the mouse works but keys or double Esc do not** — Check **Input Monitoring** separately. macOS can allow mouse events while filtering out key presses and releases. Only approve keyboard access for an app you trust.
- **Keys** — The destination layout determines the characters. Windows Ctrl corresponds to Mac Command. Media keys and trackpad gestures are outside the current scope.
- **Network** — The two machines must be able to discover each other over local IPv4. SkyGlide uses UDP and TCP port 47919. Guest Wi-Fi, client isolation and firewalls can prevent pairing. No cloud service or Skyshot installation is required.

## Privacy and control

SkyGlide uses a distinct device identity, a Noise XX connection via [snow](https://docs.rs/snow/) and a user-confirmed comparison for new peers. Reconnects check the paired public key. The private configuration is protected with user DPAPI on Windows and a user-only file on macOS. Discovery exposes a stable device identifier to nearby computers. Pair only with computers you trust.

The app does not keep a typing history, share clipboard contents or transfer screen images. Windows samples the area under its own panel in memory for the glass material. The Mac does not sample the screen. Losing the active session releases the tracked buttons and keys. A physical click or movement on the receiving computer also takes back control.

## Build

Use a current stable Rust toolchain. On Windows, install the MSVC build tools and Windows SDK. On macOS, install the Xcode command line tools.

```sh
cargo test --locked
cargo build --release --locked
```

The Windows binary is `target/release/skyglide.exe`. For Windows Setup, install Inno Setup 6 and run `windows\build-installer.ps1` after the release build.

On macOS, use the same signing identity on every build. For local development with one Apple Development identity in Keychain, run `SKYGLIDE_SIGN="Apple Development" sh mac/bundle.sh`. If several identities match, use the full identity or certificate hash from `security find-identity -v -p codesigning`. For a universal package install both Apple Darwin targets with rustup and add `--universal`. Run `sh mac/installer.sh` after the universal build to make the PKG.

`SKYGLIDE_SIGN=-` explicitly selects ad hoc signing for disposable tests. Its identity can change on every build. See [checking input access](docs/TESTING.md#check-macos-input-access) for the diagnostic included in builds from this source.

The optional `cargo test preview -- --ignored` renders sample panels under `target/previews`. The test fixtures use fictional computers. See [hardware checks](docs/TESTING.md).

Maintainers can follow the [signed update instructions](docs/UPDATES.md) to publish a compatible release.

## License

Free software under [GPL-3.0-or-later](LICENSE). Drawing, glass, text, animation and window helpers are adapted from [Skyshot by zoranmod](https://github.com/zoranmod/skyshot/tree/0683cdebf81cea2073be6e82315af5dc6ad3453d), under the same license. SkyGlide uses separate preferences, pairing and device permissions.
