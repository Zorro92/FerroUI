# Gamepad bug hunt: ControlCatalog on Xbox

- Date: 2026-12-04.
- Build: `FerroUI.ControlCatalog.Local` 0.2.337.879 (`xbox-test` profile with the debug server,
  framework version 0.7.0-preview.1, rebased onto upstream with the fixes for #1660 and #1661),
  on an Xbox Series X|S in Developer Mode.
- Method: only injected gamepad input through the catalog's debug port
  ([debug server](uwp-xbox.md#debug-server-for-gamepad-testing): `/press`, `/hold`, `/seq`,
  `/stick`), with `/state` read after each step and Device Portal screenshots. No keyboard, no
  Device Portal input. Commands below are relative to `http://<console-address>:8791`.
- Not testable this way: the Guide button (cannot be injected), the real analogue feel of the
  sticks and triggers (`/stick` holds a fixed reading), rumble, and anything that needs a
  pointer, touch, pen or a real keyboard.

Reading `/state` excerpts: `focused` is `type|name|text|focus_visible|x,y wxh` (DIPs, the
screen is 1920x1080 DIPs; the left pane spans x 48-308, the page content x 309-1872 and y
98-1032; the title bar with Back, pane toggle and search is at y 50-88). `pop`, `ov`, `dlg`
are `popup_open`, `overlay_open`, `dialog_open`.

## Coverage

All 136 entries of `/pages` were reached from the left pane with the D-pad and opened with A.
On each page an automated walk pressed Right to enter the content, then Down until focus left
the content or stopped moving, then Up back (raw log kept outside the repository). Control
types were then tried by hand.

| Area | Pages | Controls tried by hand |
|---|---|---|
| Home and section overview pages | 15 | card grid (D-pad, A) |
| Basic Input | 12 | Button, CheckBox, ColorPicker, ComboBox (open, move, select, B), NumberBox, NumericUpDown, RadioButton(s), RatingControl, Slider (holds), ToggleSwitch |
| Text | 9 | search box, TextBox, AutoCompleteBox, AutoSuggestBox, FerroEdit, RichEditBox, RichTextBlock |
| Collections & Data | 18 | ListBox, ListView, GridView, TableView, TreeDataGrid, RefreshContainer, PagerControl, charts, TreeView |
| Date & Time | 3 | Calendar (D-pad, holds, B), DatePicker and TimePicker flyouts, CalendarDatePicker |
| Menus & Flyouts | 5 | Menu (open, move, B), MenuFlyout and Flyout, CommandBar overflow (#1661 area) |
| Navigation & Pages | 13 | sample galleries (A on a card, B), ContentDialog (open, move, A, B), NavigationView, Pivot, TabControl, TabStrip, TabView, SelectorBar, SplitView, TreeView, Expander |
| Layout, Media & Graphics, Composition, Custom effects, 3D, Status & Feedback, Interaction, Window & Platform, Settings | 61 | entry and D-pad walk; InkToolbar, ScrollViewer, Carousel, FerroBoard, RepeatButton, Settings combo boxes by hand |

Also covered: the left stick in four directions and inside its deadzone; holds of A, B and the
D-pad; the unmapped buttons X, Y, LB, RB, Menu, LS, RS, both triggers and the right stick on
several pages and with open popups; the combos A+B, LB+RB, Up+Down, Left+Right; View (closes
the app, then relaunched); memory over repeated page visits; the app log after each phase. The
app was relaunched three times through Device Portal (after the FerroEdit trap, after the
InkToolbar trap during the survey, after the View test). No crash.

## Bugs

Severity: **crash**; **blocker** (something cannot be reached or operated, or the user cannot
get out without closing the app); **major** (wrong or confusing behaviour); **minor**
(cosmetic). "General" means the cause is in shared FerroUI code or the catalog, not in the UWP
host. Only B22 and B24 depend on the Xbox host.

| Severity | Count | Bugs |
|---|---|---|
| crash | 0 | |
| blocker | 8 | B01-B05, B16-B18 |
| major | 10 | B06-B13, B19, B21 |
| minor | 9 | B14, B15, B20, B22-B27 |

### B01 Modal ContentDialog does not keep gamepad focus; B then leaves it open over another page

- Severity: blocker. Page: ContentDialog. General (dialog focus scope / XY navigation).
- Steps: open the ContentDialog page from the pane; move to `Show dialog` (Right from a pane
  item on its row) and press `/press?b=a`. Then `/press?b=left`, `/press?b=b`.
- Expected: focus stays on the dialog's three buttons; B closes the dialog and returns focus to
  `Show dialog`.
- Actual: Left from `Save` moves focus into the pane behind the modal dialog
  (`NavigationViewItem|Navigation & Pages ... dlg=true`). B from there navigates the gallery
  back to the previous page while the dialog stays open (`page=ContentPage ... ov=true
  dlg=true`). The page behind can then be operated: A on a sample card opened it under the
  dialog. The dialog can only be reached again by luck (from the search box Down lands on
  `Save`); otherwise the app must be closed.
- Related: after closing it with A on `Cancel` (reached with the D-pad) focus is lost
  (`focused_element: null`).
- ![B01](images/gamepad-hunt/b01-dialog-escape.png)

### B02 FerroEdit captures the controller; the only way out is closing the app

- Severity: blocker. Page: FerroEdit. General (editor key handling has no gamepad exit).
- Steps: open FerroEdit, `/press?b=right` (focus enters the editor `TextArea`). Then any of
  `left`, `up`, `b`, `x`, `y`, `lb`, `rb`, `menu`, `/hold?b=left&ms=3000`,
  `/stick?lx=-1&ms=1500`.
- Expected: some gamepad input leaves the editor (B, or the D-pad at the document edge).
- Actual: focus stays on `TextArea|...|vis=true|326,273 1529x693` for every input; B does not
  navigate back either. `/press?b=a` inserts a new line into the document (status line goes
  from 21 to 23 lines after two presses). The app had to be stopped through Device Portal.
- ![B02](images/gamepad-hunt/b02-ferroedit.png)

### B03 Calendar captures the D-pad; the other calendars on the page cannot be reached

- Severity: blocker. Page: Calendar. General (Calendar arrow-key handling).
- Steps: open Calendar, `/press?b=right` (focus enters the first calendar), then
  `/hold?b=left&ms=3000`, `/press?b=right` repeatedly, `/press?b=b`.
- Expected: the D-pad leaves the month grid at its edges, so the other five calendars and the
  controls of the page can be reached.
- Actual: every direction only moves the highlighted day, across months (holding Left for 3 s
  went from 13 December to 15 November). The calendars to the right and below are never
  reached. B leaves the page (gallery back) with no focused element. `/state` also reports a
  different day button than the one with the ring (`CalendarDayButton|3|787,523` while the ring
  is on 13).
- ![B03](images/gamepad-hunt/b03-calendar.png)

### B04 InkToolbar captures the D-pad

- Severity: blocker. Page: InkToolbar. General.
- Steps: open InkToolbar, `/press?b=right` (ComboBox `FlyoutPlacement`), `/press?b=down`
  (toolbar), then `left`/`right`/`up`/`down`.
- Expected: Down/Up leave the toolbar; Left/Right stop at its ends or leave it.
- Actual: all four directions cycle through the toolbar buttons (Down goes from `Measuring
  tools` to `Ballpoint pen`, Left wraps from the first to the last). Nothing else on the page
  can be reached again; B leaves the page with no focused element.
- ![B04](images/gamepad-hunt/b04-inktoolbar.png)

### B05 RichEditBox captures the D-pad

- Severity: blocker. Page: RichEditBox. General.
- Steps: open RichEditBox, Right (search box), Down (editor), then `/hold?b=up&ms=2000`,
  `/hold?b=left&ms=2000`.
- Actual: focus stays on `RichEditBox|Editor`. B leaves the page (gallery back) with no focus;
  the rest of the page is unreachable. The same happens in a lesser form on RichTextBlock
  (focus stops on a `RichTextBlock|Column` and Up no longer moves).

### B06 Home: Down from a card jumps to the title bar and scrolls the page to the end

- Severity: major. Page: Home. General (XY navigation in the card grid).
- Steps: open Home, `/press?b=right` (search box), `/press?b=down` (card `ButtonSpinner`,
  `633,453`), `/press?b=down`.
- Expected: focus moves to the card below (`NumericUpDown`).
- Actual: focus goes to a title bar button (`Button|PART_BackButton|52,50`, or
  `PART_PaneToggleButton` when there is no back history) and the page scrolls far down to the
  Layout and Media & Graphics sections. Same from every card of the first row tried.
  Before: card row at y 453; after: cards at y 160 belong to a section far below.
- ![B06](images/gamepad-hunt/b06-home-down.png)

### B07 Down leaves the page content for the left pane

- Severity: major. Pages: about 100 of the 136 (every page whose last control is not directly
  above another control). General (XY candidate ranking).
- Steps (ColorPicker): open ColorPicker, `/press?b=right`, then `/press?b=down` four times to the
  blue `DropDownButton` (`787,713`), `/press?b=down`.
- Expected: the `Lime` drop-down below-left (`329,794`) or no move.
- Actual: `NavigationViewItem|Menus & Flyouts|48,780`. On most pages the first Down from the
  last row of controls lands on whichever pane item is at that height, so walking down a page
  regularly ends in the pane. The same happens from inside open popups (B09).
- ![B07](images/gamepad-hunt/b07-down-into-pane.png)

### B08 Right from a pane item does not reach the page; Down from the search box goes to the pane

- Severity: major. Pages: any page whose content is not level with the selected pane item
  (seen on 30+ pages, e.g. ContentDialog, Flyouts, Focus, Gestures, Platform pages, Lighting,
  Slider, Border, Canvas). General (XY ranking).
- Steps (ContentDialog): open ContentDialog from the pane (`ContentDialog` item at `48,844`),
  `/press?b=right`.
- Expected: focus enters the page (`Show dialog` at `329,235`).
- Actual: focus does not move. On other pages Right goes up to the search box
  (`TextBox|430,56`), and Down from the search box then goes to the first pane item
  (`NavigationViewItem|Home|48,100`) instead of into the page (Slider, Border, Canvas,
  Container Queries, Acrylic, SwipeControl ...). Reaching the content means moving up the pane
  to an item level with it.
- ![B08](images/gamepad-hunt/b08-right-from-pane.png)

### B09 Menu: focus leaves an open menu for the pane

- Severity: major. Page: Menu. General (popup focus containment; #1661 fixed this for the
  CommandBar overflow only).
- Steps: open Menu, `/press?b=right` (menu bar `First`), `/press?b=down` (opens the menu),
  `/press?b=down` x4 to `Menu Item with Checkbox`, `/press?b=down`.
- Expected: focus stays in the menu (wraps or stops).
- Actual: `NavigationViewItem|SankeyChart ... pop=true`: the menu stays open with focus in the
  pane. B then closes the menu and focus stays in the pane. The first item focused after the
  menu opens has no focus visual (`vis=false`).
- ![B09](images/gamepad-hunt/b09-menu.png)

### B10 Sample galleries: A on a card loses focus, B leaves the page instead of closing the sample

- Severity: major. Pages: CommandBar, ContentPage, CarouselPage, DrawerPage, NavigationPage,
  TabbedPage and other card galleries. General (catalog sample host and back handling).
- Steps: open CommandBar, `/press?b=right` (card `Overflow Menu`), `/press?b=a`, then
  `/press?b=b`.
- Expected: focus moves into the opened sample; B closes the sample and focus returns to its
  card.
- Actual: after A `focused_element` is `null`; the next Down goes to the title bar Back
  button. B with the sample open navigates the gallery back to the previous page
  (`page=TreemapChart`, focus `null`) instead of closing the sample.
- ![B10](images/gamepad-hunt/b10-sample-detail.png)

### B11 B (gallery back) leaves no focused element

- Severity: major. Any page. General (catalog back navigation).
- Steps: e.g. open CheckBox, `/press?b=right`, `/press?b=b`.
- Expected: focus on the restored page (or its pane item).
- Actual: `focused_element: null`, no ring anywhere; the next D-pad press goes to the title bar
  Back button.
- ![B11](images/gamepad-hunt/b11-back-no-focus.png)

### B12 Lists and grids lose the focus visual after the first D-pad move

- Severity: major. Pages: ListBox, ListView, TableView, TreeDataGrid, Cursor, RefreshContainer.
  General.
- Steps: open ListBox, `/press?b=right` (an item, `vis=true`), `/press?b=down`.
- Actual: the next item is focused with `focus_visible=false`; no ring is drawn. In ListBox the
  selection follows focus so the position is still visible; in ListView (Memory items),
  TableView and TreeDataGrid nothing shows where focus is.
- ![B12](images/gamepad-hunt/b12-list-ring.png)

### B13 NumberBox, NumericUpDown and RatingControl take the vertical D-pad

- Severity: major. Pages: NumberBox, NumericUpDown, PagerControl, Flex Panel, RatingControl.
  General (these controls step their value on Up/Down; there is no engagement model for the
  gamepad).
- Steps: open NumberBox, `/press?b=right`, `/press?b=down` x2 (input box, value 42), then
  `/press?b=down` x40.
- Actual: the value goes 42, 41, 40 ... and focus never leaves; Left twice (caret, then out)
  is the only way out. RatingControl takes all four directions (focus never moves off it).

### B14 Focus ring is hidden after a popup or dialog closes

- Severity: minor. Pages: ComboBox, ContentDialog. General.
- Steps: ComboBox: `/press?b=a`, `/press?b=down` x2, `/press?b=a`. ContentDialog: A on `Show
  dialog`, then B or A.
- Actual: focus returns to the ComboBox / `Show dialog`, but with `focus_visible=false`. When
  the dialog opens, `Save` is focused without a ring as well.

### B15 Validation errors show a Rust type name

- Severity: minor. Pages: Slider, NumericUpDown. General (validation message formatting).
- Actual: the error text under a slider and a NumericUpDown reads
  `ferroui_base::data::binding_value::BindingError`.
- ![B15](images/gamepad-hunt/b15-binding-error.png)

### B16 DatePicker and TimePicker: the flyout opens but cannot be used

- Severity: blocker. Pages: DatePicker, TimePicker (Date & Time). General (picker flyout focus).
- Steps: open DatePicker, move to the first picker button, `/press?b=a`, then `/press?b=up`,
  `/press?b=down`, `/press?b=right`.
- Expected: focus moves into the flyout's looping lists; Up/Down change the value; A accepts,
  B cancels.
- Actual: the flyout opens (`pop=true`) but focus stays on the picker button on the page. The
  D-pad moves to the other pickers, and A on them opens further flyouts stacked on top of each
  other. The value cannot be changed. B closes one flyout per press. The flyout's accept and
  dismiss buttons are drawn at y about 1058, below the TV safe area.
- ![B16](images/gamepad-hunt/b16-datepicker.png)

### B17 CalendarDatePicker: no date can be picked

- Severity: blocker. Page: CalendarDatePicker. General.
- Steps: open CalendarDatePicker, Right/Down to the date text box, `/press?b=a`, `/press?b=right`.
- Expected: A (or Right to the calendar button, then A) opens the calendar flyout.
- Actual: A in the text box does nothing, and the calendar button next to it never receives
  focus. The page title also reads `CalenderDatePicker` (typo).
- ![B17](images/gamepad-hunt/b17-calendardatepicker.png)

### B18 No text entry with the controller

- Severity: blocker (for text input). Pages: TextBox, FerroBoard, search box, every text field.
  Partly host-specific (no system on-screen keyboard is raised on Xbox); partly general.
- Steps: open FerroBoard, Right into the text box, `/press?b=a`, then the D-pad toward the keys.
- Expected: A in a text field brings up an on-screen keyboard (the system one or FerroBoard)
  whose keys can be reached with the D-pad.
- Actual: A inserts a line break into the text box (FerroBoard shows the received `\r\n`
  message). FerroBoard keys are not focusable, so the D-pad skips them. A in the title-bar
  search box does nothing. Text cannot be typed at all with the controller.
- ![B18](images/gamepad-hunt/b18-ferroboard.png)

### B19 Open drop-downs and menu flyouts do not keep focus

- Severity: major. Pages: Settings, SplitView, Carousel (ComboBox), Flyouts (MenuFlyout), and
  Menu (B09). General (popup focus containment, as in B09).
- Steps (Settings): open Settings, focus the `Theme Variant` ComboBox (`1621,324`),
  `/press?b=a` (opens; focus on `Dark`, the last item), `/press?b=down`, `/press?b=a`.
- Expected: focus stays in the drop-down (stops or wraps at the last item).
- Actual: Down moves focus to the next ComboBox on the page while the first drop-down stays
  open (`ComboBox|1621,452 ... pop=true`); A then opens a second drop-down, so two are open at
  once. Up past the first item does the same upward. Left from an open drop-down (SplitView,
  Carousel) or from a MenuFlyout item (Flyouts page) moves to the pane with the popup still open;
  B then collapses that pane section (`260x760` to `260x40`) and the popup is still open
  (`pop=true`). A second B closes it. The first item focused when a drop-down opens has no
  ring (`vis=false`).
- ![B19](images/gamepad-hunt/b19-combobox-escape.png)
  ![B19 MenuFlyout](images/gamepad-hunt/b19-menuflyout-left.png)

### B20 Left from the page focuses the whole pane section and the next Left collapses it

- Severity: minor. Any page under an expanded pane section. General (NavigationView).
- Steps: on a page under an expanded section, `/press?b=right`, `/press?b=left`, `/press?b=left`.
- Actual: the first Left focuses the expanded parent section (`NavigationViewItem` of the
  section, with a ring around the whole section, 260 x several hundred DIPs) rather than
  the selected page's item. The next Left collapses the section, so the selected item
  disappears from view.
- ![B20](images/gamepad-hunt/b20-left-to-section.png)

### B21 Memory grows on every round of page visits (possible leak)

- Severity: major (possible). All pages; strongest on GeoMap. General, or cache growth.
- Steps: visit ten heavy pages (charts, GeoMap, 3D, effects) from the pane and come back to
  Home; repeat seven times, reading `app_memory_usage_bytes` on Home after each round.
- Actual: 146 MiB at start, then 219, 230, 239, 250, 259, 270, 278 MiB: about 9 to 10 MiB
  per round with no plateau. Single-page loops: GeoMap 0.75 MiB per visit, Buttons 0.17,
  CheckBox 0.08. The 1024 MiB limit would be reached after about 80 rounds. Not confirmed as a
  leak: caches (glyphs, tiles, compiled shaders) could explain part of it.

### B22 Platform Information says "Desktop (native)" on the Xbox

- Severity: minor. Page: Platform Information. Xbox-host-specific.
- Actual: the form factor reads `Desktop (native)`; on the console it should report a TV or
  Xbox form factor.
- ![B22](images/gamepad-hunt/b22-platform-info.png)

### B23 Missing page titles

- Severity: minor. Pages: ComboBox, Flex Panel, Composition overview. Catalog.
- Actual: these pages have no title at the top, unlike all others (CalendarDatePicker's title is
  misspelt, see B17).
- ![B23](images/gamepad-hunt/b23-missing-title.png)

### B24 RepeatButton held with A clicks only once

- Severity: minor. Page: RepeatButton (Buttons). Xbox-host-specific (the host drops key
  repeats of A, which is right for normal buttons).
- Steps: focus the RepeatButton, `/hold?b=a&ms=3000`.
- Expected: repeated clicks while A is held.
- Actual: one click.

### B25 Whole-page focus stops on ScrollViewer and Composition pages

- Severity: minor. Pages: ScrollViewer, Composition. General.
- Actual: focus lands on a page-sized element with a large ring. On ScrollViewer the demo
  content cannot be scrolled with the D-pad or the left stick (holding Down for 3 s did not move
  it).

### B26 NumericUpDown shows the generic currency sign

- Severity: minor. Page: NumericUpDown. General (number formatting on this locale).
- Actual: the currency example reads `¤0.00`.

### B27 TabView: Down from a tab does not enter its content

- Severity: minor (unsure). Page: TabView. General.
- Steps: open TabView, Right to `Document 1`, `/press?b=down` x2, `/press?b=a`.
- Actual: focus stays on the tab and loses its ring (`vis=false`). Right reaches the tab's close
  button. It is unclear whether the tab content has anything focusable.

## Upstream fixes (#1660, #1661)

- #1661 (CommandBar overflow): fixed on the console. In the `Overflow Menu` sample, A on the
  overflow button opens it, Left stays in the overflow, B closes it and focus returns to the
  overflow button with its ring. The same containment is missing for Menu (B09) and
  ContentDialog (B01).
- #1660 (Up from a scrolled page): fixed on the console. On Buttons, after walking Down to the
  bottom of the scrolled page, Up goes back through the rows one by one to the top and the page
  scrolls with the focus.

## Works well

- Pane navigation: Up/Down through items, Right expands a section, A opens a page; the pane
  toggle and the title bar Back button work with A.
- Buttons page: D-pad through the buttons, ring visible (`ref-buttons`); Up from the scrolled
  page (#1660).
- CommandBar overflow (#1661): opens, keeps focus, B returns to the overflow button with ring.
- ComboBox page: A opens, Down moves through items, A selects, B closes (`ref-combobox`), as
  long as focus does not run past the first or last item (B19).
- ContentDialog button row with A and B (apart from B01, B14).
- TreeView: Right expands, Down enters the children, Left goes to the parent, A toggles.
- Pivot (Right switches the header), Expander (A toggles), CheckBox, ToggleSwitch and
  RadioButton (A toggles).
- Hold A clicks once (`Click raised 1 time.`); hold B goes back once.
- The left stick navigates like the D-pad in all four directions; a small diagonal stays inside
  the deadzone.
- Unmapped buttons X, Y, LB, RB, Menu, LS, RS, both triggers and the right stick: no effect, no
  crash, also with popups open.
- Combos: A+B clicks and goes back; LB+RB, Up+Down and Left+Right do nothing harmful.
- View closes the app cleanly (log: `GamepadView pressed: shutting down`, exit code 0).
- No crash and no panic in any of the logs of the run; no warning in the last session's log.

## Not tested

- The Guide button (cannot be injected), rumble, the analogue feel of sticks and triggers.
- Pages that need a pointer, pen or touch to do anything (InkCanvas drawing, gestures, drag
  and drop) were only walked with the D-pad.
- Window state changes and other settings that would alter the console session were not
  applied.

## Keyboard reproduction

- Date: 2026-12-04. No console: each bug was replayed headlessly on Linux, once with the keys the
  Xbox host makes of the controller and once with keyboard keys.
- Harness: `samples/ControlCatalog/tests/keyboard_repro.rs` mounts the catalog's real `MainView`
  (the `App` of `App.xaml`, dark theme) in a 1920x1080 DIP window with the host's 48 DIP margin,
  frame cache size 0, popups in the overlay layer (no popup windows, as on the host) and the Home
  pane item focused at start. Positions match the console's except for a vertical offset of the
  title bar (the ColorPicker drop-downs are at the same x, 48 DIPs higher).
- Gamepad press: the framework key that `ferroui_uwp::resolve_key_event` makes of the gamepad
  virtual key (D-pad as `Up`/`Down`/`Left`/`Right`, A as `Enter`, B as `Escape`), with
  `KeyDeviceType::Gamepad` and no physical key; an unhandled B runs a copy of the host's gallery
  back (`go_back` in `samples/ControlCatalog.Xbox/host.rs`).
- Keyboard press: the same keys with their physical key and `KeyDeviceType::Keyboard`, plus Tab,
  Shift+Tab, Ctrl+Tab and Alt+Down. The Xbox host has no back key for the keyboard (its gallery
  back listens to `GamepadB` only): Escape is only what the focused control does with it.
- Tests: `samples/ControlCatalog/tests/keyboard_repro_bugs.rs`, and
  `samples/XboxController/tests/keyboard_repro.rs` for B24. Each test asserts the correct
  behaviour; those that show a bug today carry `#[ignore = "Bxx: ..."]`, fail with
  `cargo nextest run -p control-catalog --lib --run-ignored only keyboard_repro_bugs` (41 of 41
  fail, each for its stated reason) and pass once fixed. The others pass (13 of 13).

Classes: **keyboard too** (the same bug, or the same failure in another form, with the keyboard);
**keyboard differs** (the keyboard works, or fails differently); **gamepad only**;
**input-independent**; **not testable headless**.

| Bug | Gamepad headless | Keyboard result | Keys used | Note | Tests |
|---|---|---|---|---|---|
| B01 | yes | keyboard differs (works) | arrows, Tab x4, Shift+Tab x4, Escape | Gamepad Left goes to the pane (`Navigation & Pages`) with the dialog open. Every keyboard key stays in the dialog; Escape closes it. | `b01_gamepad_dialog_keeps_focus`, `b01_keyboard_dialog_keeps_focus` |
| B02 | yes | keyboard differs | Tab, Shift+Tab, Escape, Ctrl+Tab | Tab indents, Shift+Tab outdents, Escape is swallowed; only Ctrl+Tab leaves the editor. | `b02_gamepad_editor_can_be_left`, `b02_keyboard_editor_can_be_left` |
| B03 | yes | keyboard too (other form) | Tab | The arrows moving the day is right for a keyboard, but every day button is a tab stop: Tab needs 42 presses to leave the calendar. | `b03_gamepad_right_leaves_the_calendar`, `b03_keyboard_tab_leaves_the_calendar` |
| B04 | yes | keyboard differs | Up/Down, Tab, Shift+Tab | The arrows cycle through the toolbar as the D-pad does; Tab and Shift+Tab leave it. | `b04_gamepad_up_down_leave_the_toolbar`, `b04_keyboard_up_down_leave_the_toolbar`, `b04_keyboard_tab_leaves_the_toolbar` |
| B05 | yes | keyboard too | Tab, Shift+Tab, Ctrl+Tab, Escape (x20 each) | Nothing leaves the RichEditBox. | `b05_gamepad_editor_can_be_left`, `b05_keyboard_editor_can_be_left` |
| B06 | yes | keyboard too | Down | Down from the second card goes to the title bar's `TogglePaneButton` with both inputs (the card grid enables XY navigation for the keyboard). | `b06_gamepad_down_reaches_the_card_below`, `b06_keyboard_down_reaches_the_card_below` |
| B07 | yes | keyboard differs (works) | Down | Gamepad Down goes to the pane item `ToggleSwitch`; keyboard Down stays in the page (no XY navigation for the keyboard there). | `b07_gamepad_down_stays_in_the_page`, `b07_keyboard_down_stays_in_the_page` |
| B08 | yes | keyboard too | Right, Tab | Right does not move with either input; Tab goes to the next pane item (`Layout`), so the page is reached only after the whole pane. | `b08_gamepad_right_enters_the_page`, `b08_keyboard_right_enters_the_page`, `b08_keyboard_tab_enters_the_page` |
| B09 | yes | keyboard differs (works) | Down x7 | Gamepad Down past the last item goes to the pane with the menu open; keyboard Down stays in the menu. | `b09_gamepad_focus_stays_in_the_menu`, `b09_keyboard_focus_stays_in_the_menu` |
| B10 | yes | keyboard too | Enter | No focused element after the card opens its sample, with either input. B/Escape not reached. | `b10_gamepad_sample_gets_and_returns_focus`, `b10_keyboard_sample_gets_and_returns_focus` |
| B11 | yes | keyboard too | Enter on the Back button; Escape | Going back (B, or Enter on the title bar's Back button) leaves no focused element. Escape on a keyboard does not go back at all. | `b11_gamepad_back_keeps_a_focused_element`, `b11_keyboard_back_keeps_a_focused_element`, `b11_keyboard_escape_does_not_go_back` |
| B12 | yes | keyboard too | Down | The next ListBox item is focused without `:focus-visible` with both inputs. | `b12_gamepad_list_item_shows_focus`, `b12_keyboard_list_item_shows_focus` |
| B13 | yes | keyboard differs (works) | Tab | The arrows stepping the value is right for a keyboard, and Tab leaves both the NumberBox and the RatingControl; the gamepad has no way out but Left. | `b13_gamepad_down_leaves_the_number_box`, `b13_gamepad_down_leaves_the_rating_control`, `b13_keyboard_tab_leaves_the_number_box`, `b13_keyboard_tab_leaves_the_rating_control` |
| B14 | yes | keyboard too | Alt+Down, Down x2, Enter; Enter, Escape | Combo box and dialog: focus without `:focus-visible` after close (and on the dialog's first button) with both inputs. | `b14_gamepad_combo_box_focus_visible_after_close`, `b14_keyboard_combo_box_focus_visible_after_close`, `b14_gamepad_dialog_focus_visible`, `b14_keyboard_dialog_focus_visible` |
| B15 | no | input-independent | none | Headlessly the Slider and NumericUpDown pages show no validation message at load, so the test passes without reproducing it. | `b15_validation_messages_have_no_type_name` |
| B16 | yes | keyboard too | Enter | The flyout opens (`pop=true`) but the focus stays on `PART_FlyoutButton`. | `b16_gamepad_date_picker_flyout_takes_focus`, `b16_keyboard_date_picker_flyout_takes_focus` |
| B17 | yes | keyboard differs (works) | Alt+Down | A (Enter) in the date text box opens nothing; Alt+Down opens the calendar, which the controller cannot send. Title typo: B23. | `b17_gamepad_a_opens_the_calendar`, `b17_keyboard_alt_down_opens_the_calendar` |
| B18 | yes (line break) | gamepad only | none | A arrives as Enter and types a line break; a keyboard types text. The on-screen keyboard part is not testable headless. | `b18_gamepad_a_does_not_type_into_a_text_box` |
| B19 | yes | keyboard differs (works) | Alt+Down, Down x(items+2) | Gamepad Down moves to the next combo box with the drop-down open; keyboard Down stays in the drop-down. | `b19_gamepad_drop_down_keeps_focus`, `b19_keyboard_drop_down_keeps_focus` |
| B20 | yes (other target) | keyboard too (other form) | Left, Shift+Tab | Gamepad Left goes to the pane's search box headlessly (the console: the whole section). Keyboard Left does not reach the pane; Shift+Tab goes to the last pane item (`Settings`), not the selected one. | `b20_gamepad_left_focuses_the_selected_item`, `b20_keyboard_left_focuses_the_selected_item`, `b20_keyboard_shift_tab_focuses_the_selected_item` |
| B21 | not tested | not testable headless | none | Memory growth depends on the real renderer's caches and the console's allocator. | none |
| B22 | not tested | not testable headless | none | Form factor comes from the Xbox host. | none |
| B23 | yes | input-independent | none | ComboBox has no title (Flex Panel and Composition overview are checked after it), CalendarDatePicker's reads `CalenderDatePicker`. | `b23_pages_have_their_title` |
| B24 | yes (host code) | gamepad only | Enter, Space repeats | The host drops every repeat of `GamepadA`; keyboard Enter and Space repeats reach the framework. | `b24_gamepad_a_repeats_reach_the_framework`, `b24_keyboard_repeats_reach_the_framework` |
| B25 | yes | keyboard too | Shift+Tab, Tab | Gamepad Right from the pane and keyboard Shift+Tab from the first control both focus the whole `ScrollViewerPage` (923x935). Tab forward does not land on it. Scrolling the demo was not checked headlessly. | `b25_gamepad_right_from_the_pane`, `b25_keyboard_shift_tab_through_the_page`, `b25_keyboard_tab_through_the_page` |
| B26 | yes | input-independent | none | The currency examples read `¤0.00` headlessly too. | `b26_numeric_up_down_has_no_generic_currency_sign` |
| B27 | yes (ring kept) | keyboard differs | Down, Tab x3 | Down keeps the focus on the tab with both inputs (headlessly the ring stays); Tab enters the content, which the controller cannot send. | `b27_gamepad_down_enters_the_tab_content`, `b27_keyboard_down_enters_the_tab_content`, `b27_keyboard_tab_enters_the_tab_content` |

What the pattern says:

- **Keyboard too (B03, B05, B06, B08, B10, B11, B12, B14, B16, B20, B25):** these are in shared
  focus code or controls, not in the gamepad routing: focus lost after navigation (B10, B11),
  focus given without a navigation method so no focus visual (B12, B14: `ContentDialog` and
  `ComboBox` call `focus()` when they open and close), a flyout that never takes the focus
  (B16: `DatePicker` opens its popup without focusing the presenter), tab stops that are too many
  or too big (B03 every day button, B25 the page itself, B08 every pane item), and an editor that
  swallows every exit key (B05). Fixing them fixes both inputs.
- **Keyboard differs (B01, B07, B09, B19):** the gamepad escapes a dialog, a menu, a drop-down or
  the page because XY navigation is on for `Gamepad` and `Remote` only
  (`XYFocus::navigation_modes_property` default) and its search root is the whole window
  (`XYFocusHelpers::find_xy_search_root`): a modal dialog or an open popup does not bound it, while
  Tab honours their cycle. The keyboard's arrows do no XY navigation there, so it stays inside.
  The fix for the CommandBar overflow (#1661) handled the arrows in that one popup; the general fix
  is to make dialogs and open popups XY search roots.
- **Keyboard differs because the keyboard has more keys (B02, B04, B13, B17, B27):** the control
  takes the arrows (or Enter) by design, and the keyboard leaves or opens with Tab, Ctrl+Tab or
  Alt+Down. The controller has no such key: these need a gamepad engagement model (B as the way
  out, A to open) rather than a focus fix.
- **Gamepad only (B18, B24):** the host maps A to Enter (it types a line break) and drops A's
  repeats; text entry needs the on-screen keyboard.
