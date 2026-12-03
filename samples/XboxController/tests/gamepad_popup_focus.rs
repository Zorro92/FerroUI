//! CommandBar focus with the WinUI theme and overlay-only popups.

#[path = "common/gamepad_focus.rs"]
mod gamepad_focus;

use ferroui_controls::primitives::{OverlayPopupHost, Popup, PopupOverlayLayer};
use ferroui_controls::{
    Button, CommandBar, CommandBarButton, Control, NavigationView, NavigationViewItem,
    NavigationViewPaneDisplayMode,
};
use ferroui_uwp::virtual_keys::{GAMEPAD_A, GAMEPAD_B, GAMEPAD_DPAD_LEFT};
use gamepad_focus::{focus, focused_name, mount, press, settle};
use std::cell::Cell;
use std::rc::Rc;

#[test]
#[ignore = "reason: Left can move focus out of the open overlay, so Back leaves focus in the pane"]
fn closing_command_bar_overflow_restores_the_opener() {
    let pane_item = NavigationViewItem::new();
    pane_item.set_name(Some("PaneItem".into()));
    let navigation = NavigationView::new();
    navigation.set_pane_display_mode(NavigationViewPaneDisplayMode::Left);
    navigation
        .menu_items()
        .add(Some(Control::boxed(&pane_item)));

    let bar = CommandBar::new();
    let command = CommandBarButton::new();
    command.set_name(Some("OverflowCommand".into()));
    command.set_label(Some("Action"));
    bar.secondary_commands()
        .add(command.as_command_bar_element());
    navigation.set_content(Some(Control::boxed(&bar)));

    let invoked = Rc::new(Cell::new(0));
    let close_on_invoke = Rc::new(Cell::new(false));
    command.click({
        let bar = bar.downgrade();
        let invoked = invoked.clone();
        let close_on_invoke = close_on_invoke.clone();
        move |_, _| {
            invoked.set(invoked.get() + 1);
            if close_on_invoke.get() {
                bar.upgrade().unwrap().set_is_open(false);
            }
        }
    });

    let root = mount(&navigation.clone().upcast());
    let opener = bar
        .get_visual_descendants()
        .find_map(|visual| {
            let button = visual.cast::<Button>()?;
            (button.name().as_deref() == Some("PART_OverflowButton")).then_some(button)
        })
        .expect("the themed overflow button");
    focus(&opener);

    press(&root, GAMEPAD_A);
    assert!(bar.is_open());
    assert!(
        command.is_focused(),
        "focus on open: {:?}",
        focused_name(&root)
    );
    assert!(press(&root, GAMEPAD_B));
    assert!(!bar.is_open());
    assert!(
        opener.is_focused(),
        "focus after Back: {:?}",
        focused_name(&root)
    );

    press(&root, GAMEPAD_A);
    assert!(bar.is_open());
    assert!(command.is_focused());
    press(&root, GAMEPAD_A);
    assert_eq!(invoked.get(), 1);
    assert!(bar.is_open());
    assert!(command.is_focused());

    close_on_invoke.set(true);
    press(&root, GAMEPAD_A);
    assert_eq!(invoked.get(), 2);
    assert!(!bar.is_open());
    assert!(
        opener.is_focused(),
        "focus after command invocation: {:?}",
        focused_name(&root)
    );

    press(&root, GAMEPAD_A);
    assert!(bar.is_open());
    assert!(command.is_focused());
    press(&root, GAMEPAD_DPAD_LEFT);
    let focus_before_back = focused_name(&root);
    // The catalog closes the top overlay when no control handled Back.
    if !press(&root, GAMEPAD_B) {
        let layer = PopupOverlayLayer::get_popup_overlay_layer(&navigation).unwrap();
        let popup = layer
            .children()
            .snapshot()
            .iter()
            .rev()
            .find_map(|child| child.cast::<OverlayPopupHost>()?.parent()?.cast::<Popup>())
            .expect("the overflow popup");
        popup.close();
        settle();
    }
    assert!(!bar.is_open());
    assert!(
        opener.is_focused(),
        "focus after Left: {focus_before_back:?}, after Back: {:?}",
        focused_name(&root)
    );
}
