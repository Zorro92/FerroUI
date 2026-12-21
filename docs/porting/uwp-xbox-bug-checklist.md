# Xbox bug checklist: confirm by hand

A checklist for confirming the [gamepad bug hunt](uwp-xbox-gamepad-bugs.md) on the console with a real
controller and a USB keyboard plugged into the Xbox. The full steps, expected and actual results and
screenshots are in that report; this page only says what to try and what the headless tests predict.

- App: ControlCatalog (Xbox build), any build from `xbox-uwp` or later.
- Controller: the D-pad and left stick move focus, A activates, B goes back. View closes the app.
- Keyboard: arrows, Tab, Shift+Tab, Enter, Space, Escape, Alt+Down and Ctrl+Tab reach the app as keyboard
  keys. Typing text does not work on the Xbox host yet: it forwards key events only, not typed
  characters, so text boxes get no letters from a keyboard either (see B18). Escape is not a back key on
  the Xbox host; going back with a keyboard means focusing the Back button and pressing Enter.
- "Predicted" is the result of the headless reproduction (`samples/ControlCatalog/tests/keyboard_repro_bugs.rs`):
  **too** = the keyboard shows the same bug, **differs** = the keyboard works or gets out with an extra
  key, **gamepad only**, **any input** = not about input, **console** = not testable headless.
- Tick a box once you have seen the result on the console; write a note when it differs from the
  prediction.

| Bug | What to try | Keyboard keys | Predicted keyboard | Controller seen | Keyboard seen | Note |
|---|---|---|---|---|---|---|
| B01 | ContentDialog page: open the modal dialog, press Left, then B | arrows, Tab, Shift+Tab, Escape | differs: stays in the dialog, Escape closes it | [ ] | [ ] | |
| B02 | FerroEdit page: enter the editor, try to leave it | Tab, Shift+Tab, Escape, Ctrl+Tab | differs: only Ctrl+Tab leaves | [ ] | [ ] | |
| B03 | Calendar page: enter a calendar, try to reach the next one | Tab | too: every day is a tab stop (42 presses) | [ ] | [ ] | |
| B04 | InkToolbar page: enter the toolbar, try to leave it | arrows, Tab | differs: arrows cycle, Tab leaves | [ ] | [ ] | |
| B05 | RichEditBox page: enter the editor, try to leave it | Tab, Shift+Tab, Ctrl+Tab, Escape | too: nothing leaves | [ ] | [ ] | |
| B06 | Home: Down from a card in the last row | Down | too: goes to the title bar's pane toggle | [ ] | [ ] | |
| B07 | Any long page: Down through the content | Down | differs: stays in the page | [ ] | [ ] | |
| B08 | Left pane: Right from a pane item; Down from the search box | Right, Tab | too: Right does nothing, Tab walks every pane item | [ ] | [ ] | |
| B09 | Menu page: open a menu, press Down past its end | Down | differs: stays in the menu | [ ] | [ ] | |
| B10 | A sample gallery: open a card with A, then B | Enter | too: nothing focused after opening | [ ] | [ ] | |
| B11 | Gallery: go back from a sample | Enter on Back, Escape | too: nothing focused after going back | [ ] | [ ] | |
| B12 | ListBox / GridView pages: move down the list | Down | too: no focus ring after the first move | [ ] | [ ] | |
| B13 | NumberBox, NumericUpDown, RatingControl: Up/Down on the control | Tab | differs: Tab leaves the control | [ ] | [ ] | |
| B14 | ComboBox page: open and close a drop-down; ContentDialog: open and close | Alt+Down, Enter, Escape | too: no focus ring after closing | [ ] | [ ] | |
| B15 | NumberBox or form page: enter an invalid value | none | any input (headless shows no message) | [ ] | [ ] | |
| B16 | DatePicker and TimePicker: open the flyout | Enter | too: focus stays on the picker button | [ ] | [ ] | |
| B17 | CalendarDatePicker: try to open the calendar | Alt+Down | differs: Alt+Down opens it; Enter does not | [ ] | [ ] | |
| B18 | TextBox page: press A in a text box; FerroBoard keys | (typing) | gamepad only; typing also fails on the Xbox host | [ ] | [ ] | |
| B19 | ComboBox page: open a drop-down, press Down past its end | Alt+Down, Down | differs: stays in the drop-down | [ ] | [ ] | |
| B20 | Any page: Left from the content into the pane, Left again | Left, Shift+Tab | too: Left does not reach the pane; Shift+Tab goes to Settings | [ ] | [ ] | |
| B21 | Visit ten heavy pages, repeat 5-7 rounds, watch memory | none | console only | [ ] | n/a | |
| B22 | Platform Information page: form factor | none | console only | [ ] | n/a | |
| B23 | ComboBox page and others: page title | none | any input: no title | [ ] | n/a | |
| B24 | RepeatButton page: hold A (or Enter, Space) | Enter, Space held | gamepad only: keyboard repeats click | [ ] | [ ] | |
| B25 | ScrollViewer / Composition pages: Shift+Tab into the page | Shift+Tab | too: the whole page takes focus | [ ] | [ ] | |
| B26 | NumericUpDown page: currency examples | none | any input: shows `¤0.00` | [ ] | n/a | |
| B27 | TabView page: Down from a tab | Down, Tab | differs: Down stays on the tab, Tab enters the content | [ ] | [ ] | |

Seen on the console during the hunt (2026-12-04): every bug above, but only with injected controller
input through the debug server, not with a physical controller. The upstream fixes for #1660 and #1661
held there too. Nothing has been tried with a keyboard on the console yet.

## Console results, session 1 (2026-12-09)

A physical controller and a USB keyboard on the Xbox Series X, ControlCatalog built from upstream main
`17860077f` plus the Xbox port. Paused before B17.

| Bug | Controller | Keyboard |
|---|---|---|
| B06 | Worse than found: Up and Down from cards in any row of Home jump to the Back button next to the pane toggle; moving down through the cards barely works | Up/Down jump to the Back button; Left/Right do nothing on the cards |
| B10, B11 | Confirmed: nothing focused after opening a card or going back | Confirmed |
| B08 | Right on a pane group expands it (fine). Right from Home goes to the search box, not the content. Down from search goes to the content | Right from Home does nothing; Down from search does nothing |
| B20 | Not reproduced: Left from the content reaches the pane | Left/Right do nothing in the content; Shift+Tab moves once, then to unrelated places |
| B07 | Confirmed: Down leaves the page | Down does not move |
| B12 | ListBox: the selection highlight moves correctly. GridView: Up/Down leave a stale highlight on the item left behind (new) | GridView: Up/Down do nothing, Left/Right work |
| B13 | Up/Down change the value (expected). Right does not leave the NumberBox; only Left, repeated, reaches the pane | Only Shift+Tab leaves; Tab does not |
| B19 | Confirmed: focus leaves the open drop-down | Stays in the drop-down |
| B23 | Confirmed: no page title on ComboBox | n/a |
| B14 | Confirmed after a drop-down and after a dialog closes: no focus visual | ComboBox stays focused (arrows change the selection) but shows no focus visual |
| B01 | Confirmed: every direction leaves the open dialog | Arrows do nothing; Tab/Shift+Tab cycle inside the dialog |
| B09 | Worse than found: focus wanders over the page and opens other menus | Stays in the open menu, but cannot move to the neighbouring menus |
| B16 | Confirmed: the flyout opens, focus stays on the picker button | Arrows change nothing |

Not yet tried: B02-B05, B15, B17, B18, B21, B22, B24-B27, and the new X/Y/LB/RB mapping.

## Upstream merge through 33b085308 (2026-12-18)

The headless reproduction after merging upstream main through `33b085308`: 3 of the 41 ignored tests in
`keyboard_repro_bugs.rs` now pass, all from upstream PR #2156 (gamepad XY focus stays inside open
dialogs, menus and drop-downs, #2037). The other 38 still fail, B14 included.

- B01: `b01_gamepad_dialog_keeps_focus`
- B09: `b09_gamepad_focus_stays_in_the_menu`
- B19: `b19_gamepad_drop_down_keeps_focus`

## Console results, session 2 (2026-12-21)

Same console and controller, ControlCatalog built from the merge above.

| Bug | Controller | Keyboard |
|---|---|---|
| B01 | Fixed: focus stays in the open dialog. Still wrong: focus does not start in the dialog when it opens | not tried |
| B09 | Fixed: focus stays in the open menu | not tried |
| B19 | Fixed: focus stays in the drop-down. When it opens, focus is in the list but no item is highlighted | not tried |
| B17 | Confirmed: A does not open the calendar; focus sits in the text box part as a text caret. Up, Down and Left leave it; Right does not (it moves the caret) | Enter and Alt+Down do nothing (the headless test predicted that Alt+Down opens it) |
| B02 | Confirmed: no direction and not B leaves the editor | Only Ctrl+Tab leaves |
| B05 | Confirmed: no direction leaves the editor. B goes back to the index page, so the rest of the page cannot be reached | Confirmed: Tab, Shift+Tab, Ctrl+Tab and Escape do not leave |
| B04 | Confirmed: no direction leaves the toolbar; B goes back to the index page. New: the toolbar shows no focus visual, so pen buttons open without showing which one has focus | No focus visual either; Tab leaves the toolbar |
| B03 | Confirmed: focus moves between the days but never leaves the first calendar | Confirmed: holding Tab reaches the next calendars, which fits the headless result that every day is a tab stop (42 presses). New: the day marker does not move with Tab, and the controller afterwards continues from the day the marker was on |
| B08 | Seen again on the ContentDialog page: after the page opens from the pane, focus stays on the pane item and cannot be moved into the page | not tried |

Host bug to check (ours, not upstream): Alt+Down did nothing on B17. The host only subscribes to
`CoreWindow.KeyDown` and `KeyUp`; Windows reports Alt combinations as system keys, through
`CoreDispatcher.AcceleratorKeyActivated`. Not confirmed on the console yet.
