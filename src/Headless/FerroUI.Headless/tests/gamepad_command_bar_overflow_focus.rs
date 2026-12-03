//! Not from upstream: gamepad focus in the open overflow of a `CommandBar` (#1661).
//!
//! A button sits to the left of a command bar with one secondary command. A on the overflow button
//! opens the overflow and focuses the command; B closes it. With popups in the overlay layer of the
//! window, Left leaves the open overflow; with popup windows it does not. B restores the overflow
//! button without its focus visual with either kind of popup.

mod gamepad;

use ferroui_base::input::{Key, KeyModifiers, NavigationMethod};
use ferroui_base::{Ref, StyledElement};
use ferroui_controls::{Button, CommandBar, CommandBarButton, Dock, DockPanel, Window};
use gamepad::{focused_name, press, run, show};

struct Page {
    window: Ref<Window>,
    bar: Ref<CommandBar>,
    command: Ref<CommandBarButton>,
    opener: Ref<Button>,
}

/// The page with the overflow opened by A on its button.
fn page_with_the_open_overflow() -> Page {
    let pane = Button::new();
    pane.set_name(Some("Pane".into()));
    pane.set_width(120.0);
    DockPanel::set_dock(&pane, Dock::Left);
    let command = CommandBarButton::new();
    command.set_name(Some("OverflowCommand".into()));
    command.set_label(Some("Action"));
    let bar = CommandBar::new();
    bar.secondary_commands().add(command.as_command_bar_element());
    let page = DockPanel::new();
    page.children().add(pane.clone());
    page.children().add(bar.clone());
    let window = show(&page.upcast());

    let opener = bar
        .get_visual_descendants()
        .filter_map(|visual| visual.cast::<Button>())
        .find(|button| button.name().as_deref() == Some("PART_OverflowButton"))
        .expect("the overflow button of the template");
    assert!(opener.focus_with(NavigationMethod::Directional, KeyModifiers::NONE));
    press(&window, Key::Enter);
    assert!(bar.is_open(), "A opens the overflow");
    assert!(command.is_focused(), "focus after A: {:?}", focused_name(&window));
    Page { window, bar, command, opener }
}

fn focus_visible(element: &StyledElement) -> bool {
    element.classes().contains(":focus-visible")
}

#[test]
fn gamepad_left_keeps_focus_inside_the_open_overflow_with_overlay_popups() {
    run(true, || {
        let page = page_with_the_open_overflow();

        press(&page.window, Key::Left);

        assert!(
            page.command.is_focused(),
            "gamepad Left in the open overflow: expected focus on OverflowCommand, actual focus on {:?}",
            focused_name(&page.window)
        );
    });
}

#[test]
fn gamepad_back_after_left_closes_the_overflow_and_focuses_its_button_with_overlay_popups() {
    run(true, || {
        let page = page_with_the_open_overflow();
        press(&page.window, Key::Left);
        let after_left = focused_name(&page.window);

        press(&page.window, Key::Escape);

        assert!(
            !page.bar.is_open() && page.opener.is_focused(),
            "gamepad B after Left (focus after Left: {after_left:?}): expected the overflow closed and focus on \
             PART_OverflowButton, actual overflow open: {}, focus on {:?}",
            page.bar.is_open(),
            focused_name(&page.window)
        );
    });
}

#[test]
fn gamepad_back_shows_the_focus_visual_of_the_overflow_button() {
    run(true, || {
        let page = page_with_the_open_overflow();

        press(&page.window, Key::Escape);

        assert!(!page.bar.is_open(), "B closes the overflow");
        assert!(page.opener.is_focused(), "focus after B: {:?}", focused_name(&page.window));
        assert!(
            focus_visible(&page.opener),
            "gamepad B: expected focus on PART_OverflowButton with :focus-visible, actual focus on it without \
             :focus-visible"
        );
    });
}

#[test]
fn gamepad_left_and_back_keep_focus_in_the_command_bar_with_popup_windows() {
    run(false, || {
        let page = page_with_the_open_overflow();

        press(&page.window, Key::Left);
        assert!(page.command.is_focused(), "focus after Left: {:?}", focused_name(&page.window));

        press(&page.window, Key::Escape);
        assert!(!page.bar.is_open(), "B closes the overflow");
        assert!(page.opener.is_focused(), "focus after B: {:?}", focused_name(&page.window));
    });
}
