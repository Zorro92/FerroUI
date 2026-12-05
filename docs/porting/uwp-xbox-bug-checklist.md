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
