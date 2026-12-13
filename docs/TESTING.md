# Hardware checks for the development preview

Use two unlocked computers with local input available. Leave applications containing sensitive information closed during the test. Never put typed text, the pairing code or personal device identifiers in reports.

- [ ] Install on a fresh Windows user and on macOS 13 or later. Check the Start menu shortcut and Applications copy. Reinstall with existing pairings and confirm names and device order remain.
- [ ] Check Start at login is off by default. Turn it on, sign out and back in. Verify one menu bar or tray icon and no popup. Turn it off and confirm it stays off after the next sign-in. On Mac, also check the approval flow in Login Items.
- [ ] Pair a Windows PC and a Mac. Verify that cancelling at either end leaves no new access. Reopen pairing and confirm the same six digits on both.
- [ ] Allow the necessary Mac input permissions. Check that no screen recording permission is requested. Reopen the app if macOS asks.
- [ ] Arrange the row on each device. Close both panels. Cross both ways from the PC, then use the Mac as the physical source.
- [ ] Drag across two slots, cancel with Esc, release outside the row, then save by dropping inside it. Reopen settings and check the order. Check that names and icons follow each computer. Test a long name and an offline computer.
- [ ] Cross in both directions. Verify that the edge effect appears at the handoff height, does not take focus and stops with reduced motion enabled. Check that no effect remains after a disconnect.
- [ ] Repeat between two Windows PCs. Try a third paired computer with the middle one online and offline.
- [ ] Test the outside left and right edges at different heights. Test internal monitor seams, negative coordinates, corners, 125% and 150% scaling and Retina. Try dragging a window to an edge.
- [ ] Verify manual switching with Auto switch off. Test left, right and middle click, double click, scrolling and dragging within one destination.
- [ ] Keep the keyboard local, then share it. Check letters, accented characters, copy and paste shortcuts within one computer, and modifier release. Press Esc twice on the source and on the receiver separately.
- [ ] Disconnect the network with Shift or a mouse button held in a safe test window. Confirm release on both sides, automatic local return and clean reconnection after sleep.
- [ ] Remove a device. Reopen both applications and verify there is no automatic trust.
- [ ] Check left-click toggle, all three themes, tab traversal, reduced motion, the local tray indicator and Quit. Repeat with Skyshot also running.
- [ ] On Mac, deny event posting and verify the panel names the right pane for this OS. On 27.2.1, click **Device Control and Data Access** and approve the Events request. Verify that the warning goes away after reopening the panel or relaunching the app. Test with the current app and a stale permission entry from an older build. Check Input Monitoring only if shown. A network error should never open a permission pane.
- [ ] Rename this computer, verify the other computer sees its new name on reconnect and confirm the pair survives restarting both apps. Set a local nickname for the other computer and test Reset and Esc.
- [ ] On Windows, reopen the EXE with the tray icon hidden. Check the panel appears and the tray icon returns after Explorer restarts.
- [ ] Check for updates while offline, retry and confirm a matching version shows up to date. With a signed newer package, verify that only the final install button restarts the app. Confirm pairings survive.
- [ ] During a session, revoke event access. Confirm SkyGlide returns to local control and will not resume without permission. Check that leaving a permission prompt without approval never marks input ready.

The automated tests exercise a loopback connection and a simulated desktop. They cannot establish cross-machine latency, system permission behaviour or physical cursor movement.
