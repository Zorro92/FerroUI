//! B01 to B27 of the gamepad bug hunt (docs/porting/uwp-xbox-gamepad-bugs.md), each replayed with
//! the gamepad keys and with the keyboard keys on the shell of `keyboard_repro.rs`. Every test
//! asserts the correct behaviour; one that shows the bug today is ignored with the bug's number.
//! The table "Keyboard reproduction" of the document sums the results up.

use super::keyboard_repro::{describe, is_focus_visible, text_of, type_name, Console, Input, Press};
use ferroui_base::input::InputElement;
use ferroui_base::metadata::from_markup_value;
use ferroui_base::{Ref, Visual};
use ferroui_controls::primitives::{OverlayLayer, OverlayPopupHost};
use ferroui_controls::{ComboBox, ContentDialog, Page, TextBlock, TextBox};
use Input::{Gamepad, Keyboard};
use Press::*;

fn has_name(element: &InputElement, name: &str) -> bool {
    element.name().as_deref() == Some(name)
}

/// Whether a text block below `root` shows `text`.
fn shows_text(root: &Visual, text: &str) -> bool {
    root.get_visual_descendants()
        .filter_map(|visual| visual.cast::<TextBlock>())
        .any(|block| block.text().as_deref() == Some(text))
}

/// The visual of the page named `name`, focusable or not.
fn named(console: &Console, name: &str) -> Ref<Visual> {
    console
        .page()
        .get_visual_descendants()
        .find(|visual| visual.name().as_deref() == Some(name))
        .unwrap_or_else(|| panic!("no {name} on {}", console.page_header()))
}

fn open_dialog(console: &Console) -> Option<Ref<ContentDialog>> {
    OverlayLayer::get_overlay_layer(&console.view)?
        .children()
        .snapshot()
        .iter()
        .find_map(|child| child.cast::<ContentDialog>().filter(|dialog| dialog.is_open()))
}

/// Whether the focus is inside an open popup of the overlay.
fn focus_in_popup(console: &Console) -> bool {
    console.focused().is_some_and(|element| {
        element.get_self_and_visual_ancestors().any(|visual| visual.cast::<OverlayPopupHost>().is_some())
    })
}

fn focused_is(console: &Console, element: &InputElement) -> bool {
    console.focused().is_some_and(|focused| std::ptr::eq(&*focused, element))
}

/// Focuses `element`, presses `press` once and says whether the focus left `root`.
fn leaves(console: &Console, element: &InputElement, root: &Visual, press: Press) -> bool {
    console.focus(element);
    console.press(press);
    !console.focus_within(root)
}

// B01: a modal ContentDialog keeps the focus, and B (Escape) closes it.
fn b01(input: Input) {
    let console = Console::start(input);
    console.open("ContentDialog");
    let show = console.find(|element| has_name(element, "ShowDialog"));
    console.focus(&show);
    console.press(Activate);
    let dialog = open_dialog(&console).unwrap_or_else(|| panic!("the dialog opens: {}", console.state()));
    let presses: &[Press] = match input {
        Gamepad => &[Left, Up, Down, Right, Right, Right],
        Keyboard => &[Left, Up, Down, Right, Tab, Tab, Tab, Tab, ShiftTab, ShiftTab, ShiftTab, ShiftTab],
    };
    for &press in presses {
        console.press(press);
        assert!(console.focus_within(&dialog), "{input:?} {press:?} keeps the focus in the dialog: {}", console.state());
    }
    console.press(Back);
    assert!(!console.dialog_open(), "{input:?} Back closes the dialog: {}", console.state());
    assert_eq!("ContentDialog", console.page_header(), "{input:?} Back leaves the page alone");
}

#[test]
#[ignore = "B01: Left moves the focus from the dialog into the pane"]
fn b01_gamepad_dialog_keeps_focus() {
    b01(Gamepad)
}

#[test]
fn b01_keyboard_dialog_keeps_focus() {
    b01(Keyboard)
}

// B02: some input leaves the FerroEdit editor.
fn b02(input: Input) {
    let console = Console::start(input);
    console.open("FerroEdit");
    let editor = console.find(|element| type_name(element) == "TextArea");
    let presses: &[Press] = match input {
        Gamepad => &[Left, Up, Back],
        Keyboard => &[Tab, ShiftTab, CtrlTab, Back],
    };
    let left = presses.iter().filter(|&&press| leaves(&console, &editor, &editor, press)).count();
    assert!(left > 0, "{input:?}: none of {presses:?} leaves the editor: {}", console.state());
}

#[test]
#[ignore = "B02: Left, Up and B all stay in the editor"]
fn b02_gamepad_editor_can_be_left() {
    b02(Gamepad)
}

#[test]
fn b02_keyboard_editor_can_be_left() {
    b02(Keyboard)
}

// B03: the D-pad leaves the month grid at its edge; Tab leaves the calendar at once.
fn b03(input: Input, press: Press, count: usize) {
    let console = Console::start(input);
    console.open("Calendar");
    let day = console.find(|element| type_name(element) == "CalendarDayButton");
    let calendar = day.find_ancestor_of_type::<ferroui_controls::Calendar>(false).expect("the calendar");
    console.focus(&day);
    let needed = (1..=60).find(|_| {
        console.press(press);
        !console.focus_within(&calendar)
    });
    assert!(
        needed.is_some_and(|needed| needed <= count),
        "{input:?} {press:?} leaves the calendar within {count} presses, it took {needed:?} (None: more than 60): {}",
        console.state()
    );
}

#[test]
#[ignore = "B03: Right moves the day across months and never leaves the calendar"]
fn b03_gamepad_right_leaves_the_calendar() {
    b03(Gamepad, Right, 7)
}

#[test]
#[ignore = "B03 (keyboard): every day is a tab stop, Tab takes 42 presses to leave"]
fn b03_keyboard_tab_leaves_the_calendar() {
    b03(Keyboard, Tab, 1)
}

// B04: Up and Down leave the InkToolbar.
fn b04(input: Input, presses: &[Press]) {
    let console = Console::start(input);
    console.open("InkToolbar");
    let pen = console.find(|element| type_name(element) == "InkToolbarBallpointPenButton");
    let toolbar = named(&console, "Toolbar");
    for &press in presses {
        assert!(leaves(&console, &pen, &toolbar, press), "{input:?} {press:?} leaves the toolbar: {}", console.state());
    }
}

#[test]
#[ignore = "B04: Down cycles to the next toolbar button"]
fn b04_gamepad_up_down_leave_the_toolbar() {
    b04(Gamepad, &[Down, Up])
}

#[test]
#[ignore = "B04 (keyboard): the arrows cycle through the toolbar too (Tab leaves)"]
fn b04_keyboard_up_down_leave_the_toolbar() {
    b04(Keyboard, &[Down, Up])
}

#[test]
fn b04_keyboard_tab_leaves_the_toolbar() {
    b04(Keyboard, &[Tab, ShiftTab])
}

// B05: the RichEditBox can be left.
fn b05(input: Input, presses: &[Press]) {
    let console = Console::start(input);
    console.open("RichEditBox");
    let editor = console.find(|element| has_name(element, "Editor"));
    let left = presses.iter().filter(|&&press| {
        console.focus(&editor);
        console.press_n(press, 20);
        !console.focus_within(&editor)
    });
    assert!(left.count() > 0, "{input:?}: none of {presses:?} (x20) leaves the editor: {}", console.state());
}

#[test]
#[ignore = "B05: Up and Left stay in the editor"]
fn b05_gamepad_editor_can_be_left() {
    b05(Gamepad, &[Up, Left])
}

#[test]
#[ignore = "B05 (keyboard): Tab, Shift+Tab, Ctrl+Tab and Escape stay in the editor"]
fn b05_keyboard_editor_can_be_left() {
    b05(Keyboard, &[Tab, ShiftTab, CtrlTab, Back])
}

// B06: Down from a card of the first row of Home goes to the card below.
fn b06(input: Input) {
    let console = Console::start(input);
    console.open("Home");
    let cards: Vec<_> =
        console.focusables(&console.page()).into_iter().filter(|element| type_name(element) == "Button").collect();
    let first = console.bounds_of(&cards[0]);
    let second = cards.iter().find(|card| console.bounds_of(card).x > first.x + 1.0).expect("a second column");
    let column = console.bounds_of(second).x;
    let below = cards
        .iter()
        .find(|card| console.bounds_of(card).x == column && console.bounds_of(card).y > first.y + 1.0)
        .expect("the card below");
    let expected = describe(below);
    console.focus(second);
    console.press(Down);
    assert!(focused_is(&console, below), "{input:?} Down goes to {expected}: {}", console.state());
}

#[test]
#[ignore = "B06: Down goes to the title bar's pane toggle button"]
fn b06_gamepad_down_reaches_the_card_below() {
    b06(Gamepad)
}

#[test]
#[ignore = "B06 (keyboard): Down goes to the title bar's pane toggle button too"]
fn b06_keyboard_down_reaches_the_card_below() {
    b06(Keyboard)
}

// B07: Down from the last control of a page does not go to the pane.
fn b07(input: Input) {
    let console = Console::start(input);
    console.open("ColorPicker");
    let last = console
        .focusables(&console.page())
        .into_iter()
        .filter(|element| type_name(element) == "DropDownButton")
        .max_by(|a, b| console.bounds_of(a).x.total_cmp(&console.bounds_of(b).x))
        .expect("the blue drop-down");
    console.focus(&last);
    console.press(Down);
    assert!(!console.focus_in_pane(), "{input:?} Down stays in the page: {}", console.state());
}

#[test]
#[ignore = "B07: Down from the last row goes to the pane item at that height"]
fn b07_gamepad_down_stays_in_the_page() {
    b07(Gamepad)
}

#[test]
fn b07_keyboard_down_stays_in_the_page() {
    b07(Keyboard)
}

// B08: from the selected pane item the input reaches the page.
fn b08(input: Input, press: Press) {
    let console = Console::start(input);
    console.open("ContentDialog");
    let page = console.page();
    console.press(press);
    assert!(console.focus_within(&page), "{input:?} {press:?} from the pane enters the page: {}", console.state());
}

#[test]
#[ignore = "B08: Right from the pane item does not move"]
fn b08_gamepad_right_enters_the_page() {
    b08(Gamepad, Right)
}

#[test]
#[ignore = "B08 (keyboard): Right does not move either"]
fn b08_keyboard_right_enters_the_page() {
    b08(Keyboard, Right)
}

#[test]
#[ignore = "B08 (keyboard): Tab goes to the next pane item, not into the page"]
fn b08_keyboard_tab_enters_the_page() {
    b08(Keyboard, Tab)
}

// B09: the focus stays in an open menu.
fn b09(input: Input) {
    let console = Console::start(input);
    console.open("Menu");
    let first = console.find(|element| type_name(element) == "MenuItem");
    console.focus(&first);
    console.press(Down);
    assert!(console.popup_open(), "{input:?} Down opens the menu: {}", console.state());
    for step in 0..6 {
        console.press(Down);
        assert!(
            !console.popup_open() || focus_in_popup(&console),
            "{input:?} Down #{step} keeps the focus in the open menu: {}",
            console.state()
        );
    }
}

#[test]
#[ignore = "B09: Down past the last item moves to the pane with the menu open"]
fn b09_gamepad_focus_stays_in_the_menu() {
    b09(Gamepad)
}

#[test]
fn b09_keyboard_focus_stays_in_the_menu() {
    b09(Keyboard)
}

// B10: A on a sample card focuses the sample, B closes it and focuses the card again.
fn b10(input: Input) {
    let console = Console::start(input);
    console.open("CommandBar");
    let card = console.find(|element| type_name(element) == "Button" && shows_text(element, "Overflow Menu"));
    console.focus(&card);
    console.press(Activate);
    let sample = console.page();
    assert!(console.focus_within(&sample), "{input:?} A focuses the opened sample: {}", console.state());
    console.press(Back);
    assert_eq!("CommandBar", console.page_header(), "{input:?} Back stays on the gallery: {}", console.state());
    assert!(console.focused().is_some(), "{input:?} Back leaves a focused element: {}", console.state());
}

#[test]
#[ignore = "B10: no focused element after A on a card"]
fn b10_gamepad_sample_gets_and_returns_focus() {
    b10(Gamepad)
}

#[test]
#[ignore = "B10 (keyboard): no focused element after Enter on a card"]
fn b10_keyboard_sample_gets_and_returns_focus() {
    b10(Keyboard)
}

// B11: going back leaves a focused element.
fn b11(input: Input) {
    let console = Console::start(input);
    console.open("CheckBox");
    let check_box = console.find(|element| type_name(element) == "CheckBox");
    console.focus(&check_box);
    match input {
        Gamepad => console.press(Back),
        Keyboard => {
            // The keyboard has no back key on the Xbox host: the title bar's Back button.
            let back = console
                .view
                .get_visual_descendants()
                .filter_map(|visual| visual.cast::<InputElement>())
                .find(|element| has_name(element, "NavigationViewBackButton") && element.is_effectively_visible())
                .expect("the Back button of the title bar");
            console.focus(&back);
            console.press(Activate);
        }
    }
    assert_eq!("Home", console.page_header(), "{input:?} goes back: {}", console.state());
    assert!(console.focused().is_some(), "{input:?} back leaves a focused element: {}", console.state());
}

#[test]
#[ignore = "B11: no focused element after B"]
fn b11_gamepad_back_keeps_a_focused_element() {
    b11(Gamepad)
}

#[test]
#[ignore = "B11 (keyboard): no focused element after Enter on the title bar's Back button"]
fn b11_keyboard_back_keeps_a_focused_element() {
    b11(Keyboard)
}

#[test]
fn b11_keyboard_escape_does_not_go_back() {
    let console = Console::start(Keyboard);
    console.open("CheckBox");
    let check_box = console.find(|element| type_name(element) == "CheckBox");
    console.focus(&check_box);
    console.press(Back);
    assert_eq!("CheckBox", console.page_header(), "Escape is not a back key: {}", console.state());
}

// B12: the next list item focused with the D-pad or the arrows shows the focus visual.
fn b12(input: Input, header: &str, item_type: &str) {
    let console = Console::start(input);
    console.open(header);
    let item = console.find(|element| type_name(element) == item_type);
    console.focus(&item);
    console.press(Down);
    let focused = console.focused().expect("a focused element");
    assert!(!focused_is(&console, &item), "{input:?} Down moves in the list: {}", console.state());
    assert!(is_focus_visible(&focused), "{input:?} the next item shows the focus visual: {}", console.state());
}

#[test]
#[ignore = "B12: the next item is focused without :focus-visible"]
fn b12_gamepad_list_item_shows_focus() {
    b12(Gamepad, "ListBox", "ListBoxItem")
}

#[test]
#[ignore = "B12 (keyboard): the next item is focused without :focus-visible"]
fn b12_keyboard_list_item_shows_focus() {
    b12(Keyboard, "ListBox", "ListBoxItem")
}

// B13: the vertical D-pad leaves a NumberBox and a RatingControl; for the keyboard the arrows change
// the value as designed and Tab leaves.
fn b13(input: Input, header: &str, matches: impl Fn(&InputElement) -> bool, press: Press) {
    let console = Console::start(input);
    console.open(header);
    let control = console.find(matches);
    console.focus(&control);
    console.press_n(press, 3);
    assert!(!console.focus_within(&control), "{input:?} 3x {press:?} leaves {header}: {}", console.state());
}

#[test]
#[ignore = "B13: Down steps the value and never leaves the NumberBox"]
fn b13_gamepad_down_leaves_the_number_box() {
    b13(Gamepad, "NumberBox", |element| has_name(element, "InputBox"), Down)
}

#[test]
#[ignore = "B13: the D-pad never leaves the RatingControl"]
fn b13_gamepad_down_leaves_the_rating_control() {
    b13(Gamepad, "RatingControl", |element| type_name(element) == "RatingControl", Down)
}

#[test]
fn b13_keyboard_tab_leaves_the_number_box() {
    b13(Keyboard, "NumberBox", |element| has_name(element, "InputBox"), Tab)
}

#[test]
fn b13_keyboard_tab_leaves_the_rating_control() {
    b13(Keyboard, "RatingControl", |element| type_name(element) == "RatingControl", Tab)
}

// B14: the focus visual comes back with the focus after a drop-down or a dialog closes.
fn b14_combo(input: Input, open: Press) {
    let console = Console::start(input);
    console.open("ComboBox");
    let combo = console.find(|element| type_name(element) == "ComboBox");
    console.focus(&combo);
    console.press(open);
    assert!(console.popup_open(), "{input:?} {open:?} opens the drop-down: {}", console.state());
    console.press_n(Down, 2);
    console.press(Activate);
    assert!(!console.popup_open(), "{input:?} A selects and closes: {}", console.state());
    assert!(focused_is(&console, &combo), "{input:?} focus returns to the combo box: {}", console.state());
    assert!(is_focus_visible(&combo), "{input:?} with its focus visual: {}", console.state());
}

#[test]
#[ignore = "B14: the combo box gets the focus back without :focus-visible"]
fn b14_gamepad_combo_box_focus_visible_after_close() {
    b14_combo(Gamepad, Activate)
}

#[test]
#[ignore = "B14 (keyboard): the combo box gets the focus back without :focus-visible"]
fn b14_keyboard_combo_box_focus_visible_after_close() {
    b14_combo(Keyboard, AltDown)
}

fn b14_dialog(input: Input) {
    let console = Console::start(input);
    console.open("ContentDialog");
    let show = console.find(|element| has_name(element, "ShowDialog"));
    console.focus(&show);
    console.press(Activate);
    let first = console.focused().expect("a focused element in the dialog");
    assert!(is_focus_visible(&first), "{input:?} the first button of the dialog shows the focus: {}", console.state());
    console.press(Back);
    assert!(focused_is(&console, &show), "{input:?} the focus returns to Show dialog: {}", console.state());
    assert!(is_focus_visible(&show), "{input:?} with its focus visual: {}", console.state());
}

#[test]
#[ignore = "B14: the dialog's first button and Show dialog are focused without :focus-visible"]
fn b14_gamepad_dialog_focus_visible() {
    b14_dialog(Gamepad)
}

#[test]
#[ignore = "B14 (keyboard): the dialog's first button and Show dialog are focused without :focus-visible"]
fn b14_keyboard_dialog_focus_visible() {
    b14_dialog(Keyboard)
}

/// The texts a page shows: its text blocks and text boxes.
fn page_texts(console: &Console) -> Vec<String> {
    let page = console.page();
    page.get_visual_descendants()
        .filter_map(|visual| {
            visual.cast::<TextBlock>().and_then(|block| block.text()).or_else(|| visual.cast::<TextBox>()?.text())
        })
        .collect()
}

// B15: no validation message names a Rust type (independent of the input). Headlessly the pages
// show no validation message at load, so this passes without reproducing the bug.
#[test]
fn b15_validation_messages_have_no_type_name() {
    let console = Console::start(Keyboard);
    for header in ["Slider", "NumericUpDown"] {
        console.open(header);
        let texts = page_texts(&console);
        assert!(!texts.iter().any(|text| text.contains("ferroui_")), "{header}: {texts:?}");
    }
}

// B16: a DatePicker's flyout takes the focus.
fn b16(input: Input, open: Press) {
    let console = Console::start(input);
    console.open("Date/Time Picker");
    let picker = console.find(|element| type_name(element) == "DatePicker" || element.find_ancestor_of_type::<ferroui_controls::DatePicker>(false).is_some());
    console.focus(&picker);
    console.press(open);
    assert!(console.popup_open(), "{input:?} {open:?} opens the flyout: {}", console.state());
    assert!(focus_in_popup(&console), "{input:?} the flyout has the focus: {}", console.state());
}

#[test]
#[ignore = "B16: the flyout opens but the focus stays on the picker button"]
fn b16_gamepad_date_picker_flyout_takes_focus() {
    b16(Gamepad, Activate)
}

#[test]
#[ignore = "B16 (keyboard): the flyout opens but the focus stays on the picker button"]
fn b16_keyboard_date_picker_flyout_takes_focus() {
    b16(Keyboard, Activate)
}

// B17: the calendar of a CalendarDatePicker can be opened.
fn b17(input: Input, open: Press) {
    let console = Console::start(input);
    console.open("CalendarDatePicker");
    let text_box = console.find(|element| has_name(element, "PART_TextBox"));
    console.focus(&text_box);
    console.press(open);
    assert!(console.popup_open(), "{input:?} {open:?} opens the calendar: {}", console.state());
}

#[test]
#[ignore = "B17: A in the date text box opens nothing, the calendar button cannot be focused"]
fn b17_gamepad_a_opens_the_calendar() {
    b17(Gamepad, Activate)
}

#[test]
fn b17_keyboard_alt_down_opens_the_calendar() {
    b17(Keyboard, AltDown)
}

// B18: A in a text field does not type a line break (the controller cannot type; a keyboard can).
#[test]
#[ignore = "B18: A arrives as Enter and inserts a line break"]
fn b18_gamepad_a_does_not_type_into_a_text_box() {
    let console = Console::start(Gamepad);
    console.open("FerroBoard");
    let text_box = console.find(|element| has_name(element, "KeyboardMessage"));
    console.focus(&text_box);
    let before = text_of(&text_box);
    console.press(Activate);
    assert_eq!(before, text_of(&text_box), "A changed the text: {}", console.state());
}

// B19: an open drop-down keeps the focus at its last item.
fn b19(input: Input, open: Press) {
    let console = Console::start(input);
    console.open("Settings");
    let combo = console.find(|element| type_name(element) == "ComboBox");
    console.focus(&combo);
    console.press(open);
    assert!(console.popup_open(), "{input:?} {open:?} opens the drop-down: {}", console.state());
    let count = combo.cast::<ComboBox>().map_or(0, |combo| combo.item_count());
    for step in 0..count + 2 {
        console.press(Down);
        assert!(
            focus_in_popup(&console) || (focused_is(&console, &combo) && !console.popup_open()),
            "{input:?} Down #{step} stays in the drop-down: {}",
            console.state()
        );
    }
}

#[test]
#[ignore = "B19: Down past the last item focuses the next combo box with the drop-down open"]
fn b19_gamepad_drop_down_keeps_focus() {
    b19(Gamepad, Activate)
}

#[test]
fn b19_keyboard_drop_down_keeps_focus() {
    b19(Keyboard, AltDown)
}

// B20: going from the page to the pane focuses the selected page's item.
fn b20(input: Input, press: Press) {
    let console = Console::start(input);
    console.open("CheckBox");
    let entry = console.view.entry_of(&console.item("CheckBox")).expect("the CheckBox entry");
    let check_box = console.find(|element| type_name(element) == "CheckBox");
    console.focus(&check_box);
    console.press(press);
    assert!(focused_is(&console, &entry), "{input:?} {press:?} focuses the CheckBox entry: {}", console.state());
}

#[test]
#[ignore = "B20: Left goes to the pane's search box, not the selected item"]
fn b20_gamepad_left_focuses_the_selected_item() {
    b20(Gamepad, Left)
}

#[test]
#[ignore = "B20 (keyboard): Left does not reach the pane"]
fn b20_keyboard_left_focuses_the_selected_item() {
    b20(Keyboard, Left)
}

#[test]
#[ignore = "B20 (keyboard): Shift+Tab goes to the last pane item (Settings)"]
fn b20_keyboard_shift_tab_focuses_the_selected_item() {
    b20(Keyboard, ShiftTab)
}

// B23: every page has a title, spelt as the page (independent of the input).
#[test]
#[ignore = "B23: ComboBox, Flex Panel and Composition overview have no title, CalendarDatePicker's is misspelt"]
fn b23_pages_have_their_title() {
    let console = Console::start(Keyboard);
    for header in ["ComboBox", "Flex Panel", "Composition overview", "CalendarDatePicker"] {
        console.open(header);
        let title = console.page().cast::<Page>().and_then(|page| from_markup_value::<String>(&page.header()));
        assert!(title.as_deref().is_some_and(|title| title.contains(header.split(' ').next().unwrap())), "{header}: {title:?}");
        if header == "CalendarDatePicker" {
            assert_eq!(Some("CalendarDatePicker"), title.as_deref());
        }
    }
}

// B25: no page-sized element is a focus stop (the ScrollViewer page itself takes the focus).
fn b25(input: Input, press: Press, count: usize) {
    let console = Console::start(input);
    console.open("ScrollViewer");
    if input == Keyboard {
        // From the page's first control, Tab and Shift+Tab walk the page's stops.
        let first = console.focusables(&console.page()).into_iter().next().expect("a control");
        console.focus(&first);
    }
    for step in 0..count {
        console.press(press);
        let focused = console.focused().expect("a focused element");
        let bounds = console.bounds_of(&focused);
        assert!(
            bounds.width * bounds.height < 600.0 * 400.0,
            "{input:?} {press:?} #{step} lands on a page-sized element: {}",
            console.state()
        );
    }
}

#[test]
#[ignore = "B25: Right from the pane focuses the whole ScrollViewerPage"]
fn b25_gamepad_right_from_the_pane() {
    b25(Gamepad, Right, 1)
}

#[test]
fn b25_keyboard_tab_through_the_page() {
    b25(Keyboard, Tab, 12)
}

#[test]
#[ignore = "B25 (keyboard): Shift+Tab from the first control focuses the whole ScrollViewerPage"]
fn b25_keyboard_shift_tab_through_the_page() {
    b25(Keyboard, ShiftTab, 12)
}

// B26: no generic currency sign (independent of the input).
#[test]
#[ignore = "B26: the currency examples read ¤0.00"]
fn b26_numeric_up_down_has_no_generic_currency_sign() {
    let console = Console::start(Keyboard);
    console.open("NumericUpDown");
    let texts = page_texts(&console);
    assert!(!texts.iter().any(|text| text.contains('¤')), "{texts:?}");
}

// B27: Down from a tab of the TabView enters its content (or the next control) with a focus visual.
fn b27(input: Input, press: Press, count: usize) {
    let console = Console::start(input);
    console.open("TabView");
    let tab = console.find(|element| type_name(element) == "TabViewItem" && shows_text(element, "Document 1"));
    let strip = |element: &InputElement| {
        matches!(type_name(element), "TabViewItem") || has_name(element, "CloseButton") || has_name(element, "AddButton")
    };
    console.focus(&tab);
    console.press_n(press, count);
    let focused = console.focused().expect("a focused element");
    assert!(!strip(&focused), "{input:?} {count}x {press:?} leaves the tab strip: {}", console.state());
    assert!(is_focus_visible(&focused), "{input:?} with a focus visual: {}", console.state());
}

#[test]
#[ignore = "B27: Down keeps the focus on the tab"]
fn b27_gamepad_down_enters_the_tab_content() {
    b27(Gamepad, Down, 1)
}

#[test]
#[ignore = "B27 (keyboard): Down keeps the focus on the tab too (Tab enters the content)"]
fn b27_keyboard_down_enters_the_tab_content() {
    b27(Keyboard, Down, 1)
}

#[test]
fn b27_keyboard_tab_enters_the_tab_content() {
    b27(Keyboard, Tab, 3)
}

