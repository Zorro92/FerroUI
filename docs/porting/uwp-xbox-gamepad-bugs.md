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
