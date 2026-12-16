# Hardware checks for the development preview

Use two unlocked computers with local input available. Leave applications containing sensitive information closed during the test. Never put typed text, the pairing code or personal device identifiers in reports.

- [ ] Install on a fresh Windows user and on macOS 13 or later. Check the Start menu shortcut and Applications copy. Reinstall with existing pairings and confirm names and device order remain.
- [ ] Check Start at login is off by default. Turn it on, sign out and back in. Verify one menu bar or tray icon and no popup. Turn it off and confirm it stays off after the next sign-in. On Mac, also check the approval flow in Login Items.
- [ ] Pair a Windows PC and a Mac. Verify that cancelling at either end leaves no new access. Reopen pairing and confirm the same six digits on both.
- [ ] Allow the necessary Mac input permissions. Check that no screen recording permission is requested. Reopen the app if macOS asks.
- [ ] Upgrade both computers from a horizontal layout. Confirm the old order, names, pairings and toggles remain intact.
- [ ] Drag a computer above or below the other. Check that the new position snaps into view before release and that no direction labels appear. Verify resizing, reopening, swapping, cancelling a drag with Esc and returning a tile to the row. Try Shift + Up/Down in Settings.
- [ ] Right-click a remote tile in Home and Settings, including Control-click on macOS. Check the diagonal stroke and the reverse animation. With reduced motion, the final state should appear immediately.
- [ ] While paused, check that manual and automatic input transfers fail from both computers, including after restarting the app. Resume on the same machine. Check that the pair reconnects without a new code and retains its layout and nickname. A third computer should remain available.
- [ ] Cross top and bottom in both directions at 25%, 50% and 75% width. Check arrow position and relative arrival on different resolutions. Repeat with resistance off and with the keyboard staying local.
- [ ] Test three to six independent computers, including a cross. From the centre try each occupied edge and return. Try travelling from one remote computer through the centre to a third. Disconnect a peer and check the remaining routes, then reconnect.
- [ ] On one computer with vertically stacked displays, cross an internal seam and verify that only the outer edge can switch computers.
- [ ] Compare a slow crossing with a fast one, then accelerate mid-push. The arrow should lengthen smoothly and the arrival trail should reach farther on fast movements. Repeat from both systems. Windows always shows a blue arrow and macOS a coral one, on departure and arrival.
- [ ] Cross each edge at a shallow angle, at 45° and at a steep angle in both directions. Check that the departing arrow narrows towards the edge and the arriving arrow opens along the trail without drifting upright. Try a curved path and a stop at entry, both with and without edge resistance.
- [ ] Cross from each side with a mouse and a trackpad. Curve the pointer after arrival and check the electrical trail follows on the destination only. Stop immediately, then move again after a second. Check for a stale trail or a second cursor. Repeat on Retina and at 125% and 200% Windows scaling.
- [ ] On two current builds, verify the Windows half stays blue-violet and the macOS half stays coral-red in both directions. Check the destination dot independently. For two computers on the same OS, both halves should match. Repeat a return and a third-machine crossing. The 22-point electrical loop should follow the tip even on a fast flick, then break into arcs at a fixed spot and clear by 610 ms.
- [ ] Select different computers in Settings, drag one into place, pause and resume the remote with right-click. Try the switches and Light, Dark and OLED themes. Check that the accent stays on the destination, motion stops when idle and controls respond immediately with reduced motion.
- [ ] Check that direct panel selection, a cancelled push and reduced motion give no arrival trail. Try a quick return, double Esc and disconnect during arrival. The overlay must never receive clicks.
- [ ] With two computers, press Swap sides on the main panel. Reopen and verify the order persists. Swap back by dragging. Dropping outside or moving a little and returning to the original slot must not switch control.
- [ ] With the main panel open at either end, push across a connected edge and verify that the panel closes and the remote cursor responds. Verify a short push stays local and settings, pairing and an active drag still block handoff.
- [ ] On Windows, update with the pointer left over Install. Verify the first panel opens at the notification icon on the correct screen. Check again with a hidden icon, a top taskbar and secondary monitors at another DPI.
- [ ] Arrange the row on each device. Close both panels. Cross both ways from the PC, then use the Mac as the physical source.
- [ ] Drag across two slots, cancel with Esc, release outside the row, then save by dropping inside it. Reopen settings and check the order. Check that names and icons follow each computer. Test a long name and an offline computer.
- [ ] Cross in both directions. Verify that the edge effect appears at the handoff height, does not take focus and stops with reduced motion enabled. Check that no effect remains after a disconnect.
- [ ] With **Edge resistance** on, keep pushing diagonally for 200–300 ms while travelling at least 100 pixels along the edge. The arrow should follow and the pointer should cross at the final contact without straightening the motion. Repeat on all four edges, returning with the same mouse, then switch the physical source. A parallel slide alone must never switch.
- [ ] With **Edge resistance** on, approach each edge diagonally and stop. Nudge straight out by one or two units, then hold still. The arrow should keep its angle. Push straight for six units or change the diagonal to see it respond. Repeat on the Mac with both its trackpad and a mouse shared from Windows.
- [ ] With **Edge resistance** on, touch a connected edge and stop. Hold still for ten seconds. The light should keep moving along the arrow without switching. Check that a short push alone never triggers a timed switch. Back away, scroll, click or pause for at least 300 ms and verify the next contact starts fresh. A flick lasting less than 180 ms should stay local. Push continuously to close the arrow at the seam. Verify with a trackpad and a physical Windows mouse at low and high sensitivity.
- [ ] On Windows, push again after coming to rest exactly at the edge. The next outward movements must still count. Test both edges, both physical sources, and the return from a receiving screen. Confirm there is no preview on a side with no neighbour.
- [ ] On a 2560 × 1440 Windows desktop with a Mac to the left, put the pointer at the left edge before connecting. Close both panels. Push left without first moving right. Check the arrow and entry on the right edge of the Mac. Repeat with resistance off, with a fast diagonal approach and immediately after returning from the Mac.
- [ ] Disable resistance. Compare instant switching with the previous build. With Auto switch off, check that selecting a destination from the panel bypasses resistance. Reopen the app to check that the new preference persists and existing device order is unchanged.
- [ ] With a Mac to the left and a PC to the right, use the Mac trackpad to enter and return at 25%, 50% and 75% height. Repeat from the PC mouse. Look for a duplicate cursor, a flash at screen center, or a full pointer left over an icon. Check the far right edge of the Mac while another app is frontmost.
- [ ] Move the receiving computer's own mouse or trackpad vertically. Click in an empty test document. Confirm only that computer responds. Repeat during a drag and with automatic switching off. Try a fresh crossing after takeover.
- [ ] Use the PC mouse on the Mac and then reverse direction. Compare fast circles, an abrupt stop, a click after a pause and a continuous drag. Check that the pointer does not keep moving after the mouse stops and that the click lands at the final position. Repeat with reduced motion.
- [ ] Verify matching test labels at the bottom of Settings. On Windows, start the labelled build with an older copy still running and check the prompt to quit that copy first.
- [ ] Repeat at least 20 round trips per source. After a return, pause briefly and move the idle mouse. Repeat with just a click. The first click should reveal the pointer without activating an item. Confirm the next click works. Move both mice at once and try taking over during a local drag. Check that only the visible desktop responds. Disconnect while idle and verify the local cursor returns.
- [ ] Repeat each direction against the published 0.1.3 build. Pairing and basic control should still work. Coordinated hiding during takeover needs the new code at both ends.
- [ ] Repeat between two Windows PCs. Try a third paired computer with the middle one online and offline.
- [ ] Test the outside left and right edges at different heights. Test internal monitor seams, negative coordinates, corners, 125% and 150% scaling and Retina. Try dragging a window to an edge.
- [ ] Verify manual switching with Auto switch off. Test left, right and middle click, double click, scrolling and dragging within one destination.
- [ ] Keep the keyboard local, then share it. Check letters, accented characters, copy and paste shortcuts within one computer, and modifier release. Press Esc twice on the source and on the receiver separately.
- [ ] Disconnect the network with Shift or a mouse button held in a safe test window. Confirm release on both sides, automatic local return and clean reconnection after sleep.
- [ ] Remove a device. Reopen both applications and verify there is no automatic trust.
- [ ] Check the gradient logo on light and dark menu bars and taskbars. Verify a blue pulse for Windows, coral for Mac and a matching dot during active control. Return, cancel and disconnect. Confirm the dot clears. With reduced motion expect only the steady dot.
- [ ] Check left-click toggle, all three themes, tab traversal, reduced motion, the local tray indicator and Quit. Repeat with Skyshot also running.
- [ ] On Mac, deny event posting and verify the panel names the right pane for this OS. On 27.2.1, click **Device Control and Data Access** and approve the Events request. Verify that the warning goes away after reopening the panel or relaunching the app. Test with the current app and a stale permission entry from an older build. Check Input Monitoring only if shown. A network error should never open a permission pane.
- [ ] Rename this computer, verify the other computer sees its new name on reconnect and confirm the pair survives restarting both apps. Set a local nickname for the other computer and test Reset and Esc.
- [ ] On Windows, reopen the EXE with the tray icon hidden. Check the panel appears and the tray icon returns after Explorer restarts.
- [ ] Check for updates while offline, retry and confirm a matching version shows up to date. With a signed newer package, verify that only the final install button restarts the app. Confirm pairings survive.
- [ ] During a session, revoke event access. Confirm SkyGlide returns to local control and will not resume without permission. Check that leaving a permission prompt without approval never marks input ready.

The automated tests exercise a loopback connection and a simulated desktop. They cannot establish cross-machine latency, system permission behaviour or physical cursor movement.

On an idle, unlocked Mac, run `cargo test --locked native_cursor_returns_after_parking -- --ignored` to briefly park and restore the real pointer. This opt-in check verifies coordinates and balanced calls. Inspect visibility separately with the other computer connected.

## Check macOS input access

Use a build from this source that includes `--check-input`. Launch it through LaunchServices so macOS evaluates the installed bundle. This mode exits before opening preferences, pairing data, or network connections. It never requests a grant or sends an event.

```sh
report=$(mktemp)
open -n -g -W --stdout "$report" /Applications/SkyGlide.app --args --check-input
cat "$report"
```

- `post=false` means Core Graphics denied event posting. SkyGlide skips the tap and keeps control local.
- `post=true tap=true` means macOS enabled the session tap. Check keyboard access separately. On macOS 27.2.1 a tap can be active with `listen=false` and still lack both key-down and key-up events. Verify double Esc before relying on it.
- If the status is `Needs(InputMonitoring)` or the tap is missing key events, review Input Monitoring. Retest with a fresh process after updating a grant.

The diagnostic creates a temporary tap only if posting is allowed and drops it without running the event loop. It cannot test a physical handoff. For a release upgrade, verify the same access again after installing the next build signed with the same identity. Repeated clicks on an unchanged permission should take the user back to Settings without requesting the same grant again.

## Final desktop checks

- [ ] Stack two local monitors on A and put B to their right. Cross from the lower monitor to B and return without vertical movement. Repeat with horizontal monitors, a vertical crossing, a gap and different scales.
- [ ] Use A to cross B into C. Move B's physical pointer. B should regain local control on the first request while A keeps controlling C. Repeat with C unavailable.
- [ ] Share the keyboard in both directions. Hold left and right Shift, release either one and type. The remaining Shift should work until released. Repeat with Command, Control and Option and cross the edge after releasing both keys.
- [ ] Sleep and wake while controlling the other device. Verify the local pointer is visible and no remote button or key stays down. Reconnect and cross in both directions.
- [ ] In a disposable test installation, run two signed updates and check that only the most recent confirmed backup remains. Check a failed start leaves older backups alone.
