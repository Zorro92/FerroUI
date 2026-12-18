# Minimum to start moving Bale to FerroUI

Status: proposal (2026-12-18). Bale's `docs/rust-port.md` currently rules out a Rust UI; that
decision belongs to the owner and the Bale project and has to be revisited before any of this starts.

The minimum is not a port of Bale. It is a separate FerroUI prototype that browses a library with a
controller, built next to the shipping XAML app. Playback, HDR and the other hard parts come after it.

## What has to exist first

1. **Complete gamepad navigation** (the largest part).
   - Focus stays inside open dialogs, menus and drop-downs: fixed upstream (wieslawsoltes/FerroUI#2037,
     PR #2156); reaches the Xbox branch with the next upstream merge.
   - Controls that trap focus, and focus lost after opening or closing something: issues 2 and 3 of
     `uwp-xbox-bug-checklist.md`, waiting on one more console session, then upstream.
   - Not filed yet, needed by Bale's screens:
     - B goes back a page and focus returns to the item it came from (poster grids depend on it).
     - The focused item scrolls into view, and a held stick keeps moving, including in virtualized
       lists whose off-screen items do not exist yet.
     - Text boxes and sliders take A to start editing, so the stick can leave them otherwise.
     - The focus ring is always visible, with no stale highlight (the GridView "ghost").
     - The X, Y, LB and RB mapping.
   - Keyboard arrow navigation between controls is off by default (WinUI behaviour), so it is not a
     requirement.
2. **Typing with a controller.** Sign-in and search need the system on-screen keyboard to open for a
   FerroUI text box and deliver its input. Untested; check on the console early.
3. **Poster grids within memory.** Upstream's `VirtualImage` crate (#2352) and the lower Skia GPU
   texture cache (#2377, 32 MiB on desktop) cover most of it. Left: loading from the server over HTTP
   on UWP, and a large-library test on the console against the app limit (1024 MiB without
   `hevcPlayback`, 3328 MiB with it).
4. **Suspend, resume and memory limits.** Survive suspend and resume, and shrink caches when the
   console asks: connect upstream's `Compositor::request_memory_trim` to the UWP memory-limit and
   suspend events. Without it the console closes the app.
5. **How FerroUI and the current Bale fit together.**
   - Recommended: a separate prototype app that browses the library using the Rust `bale-core`
     Bale already has. Quick to start; the shipping app is untouched.
   - Alternative: FerroUI inside Bale's XAML app, one page at a time. The most gradual path, but
     FerroUI first has to draw into a XAML panel (new hosting work before anything is visible).

## Needed before release, not to start

- Video under the UI, with subtitles: needs a host built on Windows composition. This decides
  whether FerroUI can ever replace the XAML UI fully, and is the milestone after the prototype.
- HDR.
- Narrator support.
- Media controls on the Guide (SMTC).
- UI sounds.
- Visual effects.

## Suggested order

1. Merge upstream FerroUI into the Xbox branch.
2. Two short console tests: the on-screen keyboard, and suspend and resume.
3. Finish the bug checklist, then file issues 2 and 3 upstream.
