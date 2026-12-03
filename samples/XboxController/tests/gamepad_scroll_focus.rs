//! XY focus in a scrolled page under the WinUI theme.

#[path = "common/gamepad_focus.rs"]
mod gamepad_focus;

use ferroui_base::Vector;
use ferroui_controls::{Button, Control, Dock, DockPanel, ScrollViewer, StackPanel};
use ferroui_uwp::virtual_keys::{GAMEPAD_DPAD_DOWN, GAMEPAD_DPAD_UP};
use gamepad_focus::{focus, focused_name, mount, press, settle};

#[test]
#[ignore = "reason: D-pad Up can rank the header ahead of a clipped row"]
fn dpad_up_reaches_the_previous_row_before_the_header() {
    let header = Button::new();
    header.set_name(Some("Header".into()));
    header.set_height(40.0);
    header.set_width(180.0);
    DockPanel::set_dock(&header, Dock::Top);

    let column = StackPanel::new();
    column.set_spacing(10.0);
    let rows: Vec<_> = (0..12)
        .map(|index| {
            let row = Button::new();
            row.set_name(Some(format!("Row{index}")));
            row.set_height(40.0);
            row.set_width(180.0);
            column.children().add(row.clone());
            row
        })
        .collect();
    let scroll = ScrollViewer::new();
    scroll.set_content(Some(Control::boxed(&column)));
    let page = DockPanel::new();
    page.children().add(header.clone());
    page.children().add(scroll.clone());

    let root = mount(&page.upcast());
    // A clipped row is reachable when there is no competing header.
    header.set_focusable(false);
    focus(&rows[4]);
    scroll.set_offset(Vector::new(0.0, 200.0));
    settle();
    assert!(press(&root, GAMEPAD_DPAD_UP));
    assert!(
        rows[3].is_focused(),
        "focus with the header disabled: {:?}",
        focused_name(&root)
    );
    assert!(scroll.offset().y < 200.0);

    header.set_focusable(true);
    focus(&rows[4]);
    scroll.set_offset(Vector::new(0.0, 200.0));
    settle();
    assert_eq!(scroll.offset().y, 200.0);

    assert!(press(&root, GAMEPAD_DPAD_DOWN));
    assert!(
        rows[5].is_focused(),
        "focus after Down: {:?}",
        focused_name(&root)
    );
    assert!(press(&root, GAMEPAD_DPAD_UP));
    assert!(
        rows[4].is_focused(),
        "focus after first Up: {:?}",
        focused_name(&root)
    );

    assert!(press(&root, GAMEPAD_DPAD_UP));
    assert!(
        rows[3].is_focused(),
        "focus after second Up: {:?}",
        focused_name(&root)
    );
    assert!(scroll.offset().y < 200.0);
}
