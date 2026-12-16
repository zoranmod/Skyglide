# SkyGlide

![SkyGlide with a MacBook Pro to the left of a Windows desktop](docs/images/skyglide.png)

Move your mouse past the edge of one computer and keep working on another. SkyGlide lives in the Windows system tray or macOS menu bar. It runs on your local network, with optional keyboard sharing and no account or cloud relay.

**[Download SkyGlide 1.0.0](https://github.com/zoranmod/Skyglide/releases/tag/v1.0.0)** · [All releases](https://github.com/zoranmod/Skyglide/releases) · [Testing checklist](docs/TESTING.md) · [Report a problem](https://github.com/zoranmod/Skyglide/issues/new)

### A layout that fits your desk

Arrange up to six **computers** in a row or move one above and one below a central computer. The panel expands to fit the occupied rows and columns. An arrow of light follows the edge you push against. Cross the top at a quarter of the screen width and the pointer enters the other computer near the same fraction of its bottom edge.

<p align="center">
  <img src="docs/images/column.png" width="36%" alt="A MacBook above a PC in dark mode">
  <img src="docs/images/cross.png" width="44%" alt="A central desktop with computers to the left, right, above and below">
</p>

*SkyGlide rendered these examples with fictional names. Each tile represents one computer. Its physical monitors keep their existing OS layout.*

### Pause one computer

Right-click a remote screen in the main panel or Settings to pause mouse and keyboard sharing in both directions with that computer. On a Mac you can also Control-click. A diagonal line crosses the dimmed display. Right-click it again on the same computer to resume. The devices reconnect automatically when both are available.

The pairing, nickname and screen position stay in place, even after restarting SkyGlide. Other computers keep their own connections. If both sides have independently paused a connection, resume it on both sides.

<p align="center"><img src="docs/images/paused.png" width="360" alt="Paused MacBook Pro with a diagonal red stroke next to the active Windows desktop"></p>

### Follow the pointer

The Windows tray and Mac menu bar show the same full-colour SkyGlide logo. A short pulse marks a switch. While one computer controls another, a blue dot means the pointer is on Windows and a coral dot means it is on macOS. The dot disappears on return.

The light narrows to a point as you leave one screen and opens along your path on the next. **Windows stays blue-violet. macOS stays coral-red.** Reverse direction and the colours stay on their own screens. The top row shows a move from Windows to macOS. The bottom row shows the return.

![Two crossings between a Mac on the left and a PC on the right, with a coral and blue arrow meeting at the edge](docs/images/trail.png)

The arrow responds to speed and acceleration along both axes. Its reach grows from 105 to 280 logical pixels. On arrival, the trail length limit grows from 74 to 220 logical pixels. The trail curls into an electrical loop around the pointer and breaks into arcs. It clears within 610 ms. The effect uses the existing pointer updates.

Select a computer in Settings to see a spark travel between displays. Dragging, pausing, switching themes and toggling options give short visual feedback. System reduced motion disables the effects. Selecting a computer on the main panel still switches immediately without an arrival animation.

<p align="center"><img src="docs/images/electric.png" width="75%" alt="The arrival trail curls around the pointer and breaks into arcs. Windows is shown above macOS."></p>

*SkyGlide rendered these illustrations with simulated pointer movement. [See four angled and curved approaches](docs/images/direction.png).*

### Have three or more computers?

I've tested SkyGlide on the two computers I have. I'd love help testing larger setups, especially a third computer above the main one or a computer with two monitors. Please [open an issue](https://github.com/zoranmod/Skyglide/issues/new) with OS versions, display scaling, a layout using A/B/C, the edge you crossed and what happened on the way back. Leave out names, network addresses, pairing codes, keystrokes and settings files.

## Install

> **Before installing on Mac** — Apple has not notarized this build. Gatekeeper can block both the installer and the ZIP app. Keep system protections enabled. Public updates do not need a private signing certificate or access to the developer’s Mac.

Quit any running copy before using a standalone installer. Use one copy per computer. Installers leave existing names, settings and pairings in your profile.

- **Windows x64** — In SkyGlide, open **Settings → Check for updates**, then choose **Download 1.0.0** and **Install 1.0.0 and restart**. For a new installation, [download Windows Setup](https://github.com/zoranmod/Skyglide/releases/download/v1.0.0/SkyGlide-1.0.0-Windows-Setup.exe). Setup installs in `%LOCALAPPDATA%\Programs\SkyGlide` and adds a Start menu shortcut for this user. If you prefer the portable EXE, keep it in a writable folder and skip Setup.
- **macOS 13 or later** — [Download the Mac installer](https://github.com/zoranmod/Skyglide/releases/download/v1.0.0/SkyGlide-1.0.0-macOS-Installer.pkg). Open the PKG and follow Installer. Open **Finder → Applications → SkyGlide** afterwards. The app supports Apple silicon and Intel. If you were running it from Downloads, use the Applications copy from now on.

The in-app updater verifies an Ed25519 signature for each platform. The Windows build has no Authenticode publisher certificate. The public Mac app is ad hoc signed, the PKG is unsigned and neither is notarized by Apple. macOS may block the package or request fresh input permissions. Keep system protections enabled. If your Mac uses a locally certificate-signed build, keep the same identity when upgrading. Its updater will reject a replacement with an ad hoc signature.

## Set up

1. Run SkyGlide on two computers on the same trusted network. Left-click the tray or menu bar icon.
2. Select **Pair a computer** on both. Make sure both names and all six digits match before choosing **Codes match** on each computer. Cancel if anything looks unfamiliar. Pairing gives each computer permission to control the other.
3. Drag the numbered screens to match your desk. Drag toward the top or bottom to stack two computers, or toward either side to return to a row. The screens snap into a preview as you move. Drop onto another screen in a stacked layout to swap them. With two computers, use **Swap sides** or **Swap positions** for a quick reversal. Repeat the arrangement on each computer you control from.
4. Push through an outside edge toward a neighbour or click its screen in the panel. The arrow shows where the mouse goes. The solid keyboard shows where typing goes. **Keyboard follows mouse** starts off. Settings, pairing, renaming and removal pause automatic switching and incoming control.
5. **Press Esc twice within 400 ms** to return control. With Auto switch off, choose a connected computer manually.

Pair each additional computer directly with the computers whose mouse you want to use. The physical source chooses the route. Offline computers are skipped along the same row or column. Internal monitor seams, corners and active drags do not trigger a handoff.

Release on a target to save. Press Esc while dragging or drop outside to cancel. In Settings, select a computer and use ← or → for horizontal movement or Shift + ↑ / ↓ to move above or below. The edge animation respects the system's reduced motion setting.

**On Windows, click the tray icon to open the panel and click it again to hide it.** SkyGlide keeps running. Magnetic layouts and right-click pause require 0.1.10 or later on each device. Vertical switching requires at least 0.1.8 on both computers and the arrival trail requires 0.1.9 or later. A vertical handoff to an older receiver can land in the middle of its screen. Use double Esc to return.

### Switching between a trackpad and a second mouse

**Settings → Edge resistance** is on by default in builds from this source. With **Auto switch** on, resting the pointer against a connected edge sends pulses of light along the arrow. Resting alone never starts a switch. Keep pushing outward for at least 180 ms to cross. You can keep moving diagonally while pushing. The pointer enters the other screen at the final position along the edge. Sliding parallel to the edge alone adds no pressure. The initial impact does not count toward the push. Pausing for 300 ms, backing away, clicking or scrolling clears the pressure. The light keeps moving during a pause at the edge. After a diagonal approach, the arrow holds its angle through small final nudges. Turn resistance off to switch immediately at the edge. Selecting a computer in the panel still switches directly.

When several movements arrive together, SkyGlide processes each movement and displays the latest pointer position. Dragging keeps the full sequence.

The computer with the physical mouse or trackpad sets resistance in both directions when both apps are updated. An older computer can still connect, but its own physical mouse can leave its screen immediately and its app cannot draw the pressure preview. Reduced motion hides the animation without changing how much movement you need.

In builds from this source, moving the receiving computer's own pointer returns control to that computer. It releases any forwarded buttons and keys and ignores late input from the previous session. Crossing preserves relative height at the sides and relative width at the top and bottom, including displays that share an outer edge. When the pointer crosses from A through B to C, moving the physical mouse on B restores local control of B without interrupting A’s control of C. Manual selection in the panel starts at the center.

For coordinated hiding, check the build label at the bottom of **Settings** on both computers. After an automatic return or a change of mouse, the hidden computer waits for the other computer to hide its pointer before showing its own. A brief pause prevents accidental switching when both mice are moving. A drag keeps control until the button is released. A first click on a hidden desktop requests control without activating anything underneath. Losing the connection restores local control. On macOS, SkyGlide parks the pointer at the far right edge and covers its tip with a small panel that displays a transparent cursor. The panel steps aside for local keystrokes and returns on pointer motion. A stationary cursor can be visible at the edge during local typing. Older versions can connect but do not support the full handoff.

To remove a computer, open **Settings**, select its screen, then the × next to the rename control and **Remove**. Removing it on either side prevents reconnecting. Clear the old entry on the other side too before pairing again.

## Start at login

Open **Settings → Start at login** to start SkyGlide in the tray or menu bar when you sign in. This is off by default. On Windows, the preference points to the running executable. If you move your portable copy, switch it off before moving and back on from the new folder. On macOS, open the Applications copy and approve it in **System Settings → General → Login Items** if required. The operating system stores this preference separately from paired devices.

## Rename a computer

In **Settings**, select a screen and choose **Rename**. Type a name and press Enter or **Save**. Use **Reset** to restore the original name. Esc cancels.

Your own SkyGlide name is shared with paired computers on reconnect. Saving a new name briefly reconnects them. Names you give other computers stay local and take priority over names they share. System hostnames and pairing keys stay unchanged. Use 0.1.1 or newer on both sides for name updates.

## Updates and local data

Open **Settings → Check for updates**. When a newer version is offered, choose **Download**, then **Install and restart**. Checks are manual. Version 0.1.19 can upgrade directly to 1.0.0. Stable releases skip previews. SkyGlide downloads its own platform package from GitHub over HTTPS and verifies the signed file name, length and SHA-256 with the embedded Ed25519 public key. Updates require write access to the app folder. Builds with automatic backup rotation keep the last working copy in a folder named `.<app-name>.skyglide-backups` beside the app. Only a successful start of the replacement retires older confirmed copies from that updater. Existing standalone `.previous` files stay untouched. macOS permissions may need to be granted again after replacing an ad hoc signed app.

Your display names, preferences, device keys and pairings live in a single per-user file. Keep it private and separate from the application. Do not share it in bug reports or copy it to another computer.

- Windows — `%APPDATA%\SkyGlide\devices.v1`
- macOS — `~/Library/Application Support/SkyGlide/devices.v1`

## Platform notes

- **Windows** — Run SkyGlide as a normal user. Opening it again brings back the panel. If the icon is hidden, open the arrow by the clock and drag SkyGlide onto the taskbar. If Windows asks, allow your private network only. Elevated windows and the secure desktop are outside the scope of SkyGlide.
- **macOS** — Open the copy in Applications and allow Local Network for pairing. When connected to a paired computer, click the warning in the SkyGlide panel to request mouse and keyboard event access. On macOS 27.0–27.2.x look under **Privacy & Security → Device Control and Data Access**. On earlier systems the pane is called **Accessibility**. From 27.3, follow the system prompt for event control under **System & App Protection Override** and limit access to the apps you need. Only grant input access to a build you trust. SkyGlide does not require Full Disk Access or Screen Recording.
- **If a Mac permission looks enabled but the warning remains** — An enabled entry can refer to an older signature. Switching it off and on can leave the old signature in place. If you trust the installed copy, quit SkyGlide, select its name in the affected list, use **−** to remove only that entry, then **+** to add **Applications → SkyGlide**. Confirm the system prompt and reopen that copy. On systems without these controls, follow the system prompt. See [Apple's signing guide](https://developer.apple.com/documentation/technotes/tn3127-inside-code-signing-requirements) and [macOS 27.3 privacy changes](https://developer.apple.com/documentation/macos-release-notes/macos-27_3-release-notes).
- **If the mouse works but keys or double Esc do not** — Check **Input Monitoring** separately. macOS can allow mouse events while filtering out key presses and releases. Only approve keyboard access for an app you trust.
- **Keys** — The destination layout determines the characters. Windows Ctrl corresponds to Mac Command. Media keys and trackpad gestures are outside the current scope.
- **Network** — The two machines must be able to discover each other over local IPv4. SkyGlide uses UDP and TCP port 47919. Guest Wi-Fi, client isolation and firewalls can prevent pairing. No cloud service or Skyshot installation is required.

## Privacy and control

SkyGlide uses a distinct device identity, a Noise XX connection via [snow](https://docs.rs/snow/) and a user-confirmed comparison for new peers. Reconnects check the paired public key. The private configuration is protected with user DPAPI on Windows and a user-only file on macOS. Discovery exposes a stable device identifier to nearby computers. Pair only with computers you trust.

The app does not keep a typing history, share clipboard contents or transfer screen images. Windows samples the area under its own panel in memory for the glass material. The Mac does not sample the screen. Losing the active session releases the tracked buttons and keys. A physical click or movement on the receiving computer also takes back control.

## How it works

SkyGlide is written in Rust. Both systems use the same layout, input state machine and CPU renderer. The Windows app uses Win32 and raw mouse input. The Mac app uses AppKit and Core Graphics. The panel and the edge animation are drawn into small pixel buffers. A successful handoff waits for the destination to acknowledge control. Mouse movement, clicks and optional key events travel over the encrypted local connection.

## Build

Use a current stable Rust toolchain. On Windows, install the MSVC build tools and Windows SDK. On macOS, install the Xcode command line tools.

```sh
cargo test --locked
cargo build --release --locked
```

The Windows binary is `target/release/skyglide.exe`. For Windows Setup, install Inno Setup 6 and run `windows\build-installer.ps1` after the release build.

On macOS, use the same signing identity on every build. For local development with one Apple Development identity in Keychain, run `SKYGLIDE_SIGN="Apple Development" sh mac/bundle.sh`. If several identities match, use the full identity or certificate hash from `security find-identity -v -p codesigning`. For a universal package install both Apple Darwin targets with rustup and add `--universal`. Run `sh mac/installer.sh` after the universal build to make the PKG.

`SKYGLIDE_SIGN=-` explicitly selects ad hoc signing for disposable tests. Its identity can change on every build. See [checking input access](docs/TESTING.md#check-macos-input-access) for the diagnostic included in builds from this source.

The optional `cargo test press_preview -- --ignored` renders sample panels under `target/previews`. The test fixtures use fictional computers. See [hardware checks](docs/TESTING.md).

Maintainers can follow the [signed update instructions](docs/UPDATES.md) to publish a compatible release.

## License

Free software under [GPL-3.0-or-later](LICENSE). Drawing, glass, text, animation and window helpers are adapted from [Skyshot by zoranmod](https://github.com/zoranmod/skyshot/tree/0683cdebf81cea2073be6e82315af5dc6ad3453d), under the same license. SkyGlide uses separate preferences, pairing and device permissions.
