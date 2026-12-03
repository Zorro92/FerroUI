//! Not from upstream: gamepad Up in a scrolled `ScrollViewer` moves focus to the row above before
//! it leaves the scroll viewer (#1660).
//!
//! A header button sits above a scroll viewer with a column of twelve rows (`Row0` to `Row11`), all
//! left-aligned. `Row4` is focused and scrolled to the top of the viewport, so `Row3` is clipped
//! above it, 10 away, while the header touches it. The header and the rows are aligned: with the
//! header 6 or more to the right of the rows, `Row3` scores higher and the test passes.

mod gamepad;

use ferroui_base::input::{Key, KeyModifiers, NavigationMethod};
use ferroui_base::layout::HorizontalAlignment;
use ferroui_base::{Ref, Vector};
use ferroui_controls::{Button, Control, Dock, DockPanel, ScrollViewer, StackPanel, Window};
use gamepad::{focused_name, press, run, settle, show};

struct Page {
    window: Ref<Window>,
    header: Ref<Button>,
    rows: Vec<Ref<Button>>,
    scroll: Ref<ScrollViewer>,
}

fn named_button(name: String) -> Ref<Button> {
    let button = Button::new();
    button.set_name(Some(name));
    button.set_width(180.0);
    button.set_height(40.0);
    button.set_horizontal_alignment(HorizontalAlignment::Left);
    button
}

/// The page with `Row4` focused and scrolled to the top: rows are 50 apart.
fn page_with_row4_at_the_top(header_is_focusable: bool) -> Page {
    let header = named_button("Header".into());
    header.set_focusable(header_is_focusable);
    DockPanel::set_dock(&header, Dock::Top);
    let column = StackPanel::new();
    column.set_spacing(10.0);
    let rows: Vec<_> = (0..12).map(|index| named_button(format!("Row{index}"))).collect();
    for row in &rows {
        column.children().add(row.clone());
    }
    let scroll = ScrollViewer::new();
    scroll.set_content(Some(Control::boxed(&column)));
    let page = DockPanel::new();
    page.children().add(header.clone());
    page.children().add(scroll.clone());
    let window = show(&page.upcast());

    assert!(rows[4].focus_with(NavigationMethod::Directional, KeyModifiers::NONE));
    scroll.set_offset(Vector::new(0.0, 200.0));
    settle();
    assert_eq!(scroll.offset().y, 200.0, "Row3 is clipped above the viewport");
    Page { window, header, rows, scroll }
}

#[test]
fn gamepad_up_moves_to_the_clipped_row_above_before_leaving_the_scroll_viewer() {
    run(true, || {
        let page = page_with_row4_at_the_top(true);

        press(&page.window, Key::Up);

        assert!(
            page.rows[3].is_focused(),
            "gamepad Up from Row4: expected focus on Row3 (clipped, inside the scroll viewer), actual focus on {:?}",
            focused_name(&page.window)
        );
        assert!(page.scroll.offset().y < 200.0, "Row3 is scrolled into view");
    });
}

#[test]
fn gamepad_up_reaches_the_clipped_row_when_the_header_is_not_focusable() {
    run(true, || {
        let page = page_with_row4_at_the_top(false);

        press(&page.window, Key::Up);

        assert!(page.rows[3].is_focused(), "focus after Up: {:?}", focused_name(&page.window));
        assert!(page.scroll.offset().y < 200.0, "Row3 is scrolled into view");
        assert!(!page.header.is_focused());
    });
}
