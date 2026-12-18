# Bale on FerroUI: what FerroUI would need

Status: notes (2026-12-18, corrected the same day).

Bale's UI is already Rust: its own UI crates (`bale-ui`, `bale-ui-ffi`) draw through
Windows.UI.Composition. Text entry and the on-screen keyboard go through the system text-edit APIs,
and the player is drawn by the same UI. An earlier version of this note assumed a XAML UI and was wrong.

Moving Bale to FerroUI would therefore replace a working, console-proven Rust UI. FerroUI would first
have to match what Bale's UI already does on the console:

1. **A composition-based Xbox host.** FerroUI's Xbox host draws one ANGLE swap chain into the
   CoreWindow. Bale puts its video swap chain and the UI in one composition tree. FerroUI needs a host
   that renders into a composition visual, with room for a video swap chain under it.
2. **The on-screen keyboard and text input** through the system text-edit APIs, for sign-in and search.
   Untested in FerroUI on Xbox.
3. **Gamepad navigation at Bale's level:**
   - FerroUI's current state: focus containment fixed upstream (wieslawsoltes/FerroUI#2037); trapping
     and focus after open/close still open (`uwp-xbox-bug-checklist.md`).
   - Bale already has: per-page focus memory, rails with edge stops, focus returning after playback,
     and isolated focus between player layers.
4. **Image memory to Bale's rules:** a cache sized from the app memory limit, which shrinks under
   memory pressure and empties before playback. Upstream's `VirtualImage` crate (#2352) and the Skia
   cache cap (#2377) are a start; the trim on memory pressure is not connected on Xbox.
5. **Suspend, resume and memory limits** in the Xbox host.

Until FerroUI does all of this on the console, it offers Bale nothing its own UI lacks. The FerroUI
Xbox work stays a proof of concept. Bale's UI and its docs (`docs/ui/`, decision records,
focus building blocks) are a useful reference for what a FerroUI Xbox host has to support.
