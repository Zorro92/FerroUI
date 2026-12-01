//! The focus ring of button 5 as pixels: the view rendered by Skia on the headless platform, in an
//! `EmbeddableControlRoot` as the UWP host makes its root, under the WinUI theme in its dark
//! variant (docs/porting/uwp-xbox.md, section 3.6).
//!
//! The ring lies 3 px outside the button (`FocusVisualMargin` -3). A templated control clips to
//! its bounds, and an adorner is clipped by the clips of its adorned element and of its ancestors
//! unless `AdornerLayer.IsClipEnabled` is false, so the WinUI theme's focus adorners with an
//! outward margin turn clipping off; with it on, the ring was cut away but for the corners (build
//! 0.1.14 on the console). The ring is checked after the focus comes, once the first frames are
//! drawn without it (the console's order), and again after later changes elsewhere that redraw
//! only their own area (the status line). The test has a process of its own: an application is
//! set up once for a process.
//!
//! With `FERROUI_FOCUS_RING_PNG` set to a directory, every frame the test reads is saved there.

use ferroui_base::input::InputElement;
use ferroui_base::media::imaging::{PngBitmapEncoderOptions, WriteableBitmap};
use ferroui_base::styling::ThemeVariant;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, PixelRect, Point, Ref, Size,
    StyledElement,
};
use ferroui_controls::embedding::EmbeddableControlRoot;
use ferroui_controls::platform::{ITopLevelImpl, PlatformManager};
use ferroui_controls::{
    AppBuilder, Application, ApplicationImpl, Button, Control, NewApplication, TopLevel,
    WindowResizeReason,
};
use ferroui_headless::{
    FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions, HeadlessWindowExtensions,
};
use ferroui_skia::SkiaApplicationExtensions;
use ferroui_view::Owner;
use std::rc::Rc;
use xbox_controller::{xbox_controller_view, ControllerState, DESIGN_HEIGHT, DESIGN_WIDTH};

#[repr(C)]
struct App {
    base: Application,
}

ferro_class!(App: Application);
ferro_impl_classes!(App: FerroObjectImpl);

impl NewApplication for App {
    fn new_application() -> Ref<Self> {
        let this = instantiate(Self {
            base: Application::construct(),
        });
        this.styles()
            .add(ferroui_themes_winui::WinUITheme::new().as_style());
        this.set_requested_theme_variant(Some(ThemeVariant::dark()));
        this
    }
}

impl ApplicationImpl for App {}

fn find_button(root: &Ref<Control>, name: &str) -> Ref<Button> {
    fn search(element: &Ref<StyledElement>, name: &str) -> Option<Ref<StyledElement>> {
        if element.name().as_deref() == Some(name) {
            return Some(element.clone());
        }
        element
            .logical_children()
            .to_vec()
            .iter()
            .find_map(|child| search(child, name))
    }
    let element: Ref<StyledElement> = root.clone().upcast();
    search(&element, name)
        .and_then(|found| found.cast::<Button>())
        .unwrap_or_else(|| panic!("no `{name}`"))
}

/// The pixel at `(x, y)` of the frame (the test compares grey and white only, so the order of the
/// channels does not matter).
fn pixel(frame: &WriteableBitmap, x: f64, y: f64, name: &str) -> [u8; 4] {
    if let Some(directory) = std::env::var_os("FERROUI_FOCUS_RING_PNG") {
        let path = std::path::Path::new(&directory).join(format!("{name}.png"));
        frame
            .save_to_file(
                &path.to_string_lossy(),
                &PngBitmapEncoderOptions::DEFAULT.into(),
            )
            .expect("the frame saved");
    }
    let mut pixel = [0u8; 4];
    frame.copy_pixels(PixelRect::new(x as i32, y as i32, 1, 1), &mut pixel, 4);
    pixel
}

/// The white of the outer line of the ring in the dark variant, not the grey of the background.
fn is_ring(pixel: [u8; 4]) -> bool {
    pixel[..3].iter().all(|channel| *channel > 200)
}

#[test]
fn the_focus_ring_is_drawn_outside_the_button_when_the_focus_comes_after_the_first_frames() {
    AppBuilder::configure::<App>()
        .use_skia()
        .use_headless(FerroHeadlessPlatformOptions {
            use_headless_drawing: false,
            ..Default::default()
        })
        .setup_without_starting();

    // As the host's lifetime makes its root (uwp_platform.rs, `ensure_top_level`).
    let window_impl = PlatformManager::create_window();
    window_impl.resize(
        Size::new(DESIGN_WIDTH, DESIGN_HEIGHT),
        WindowResizeReason::Application,
    );
    let platform_impl: Rc<dyn ITopLevelImpl> = window_impl;
    let top_level = EmbeddableControlRoot::with_impl(platform_impl);
    top_level.prepare();
    top_level.start_rendering();
    let scope: Ref<InputElement> = top_level.clone().upcast();
    top_level.focus_manager().set_focus_scope(&scope);

    let owner = Owner::new_root();
    let (root, state) = owner.with(|| {
        let state = ControllerState::new();
        (xbox_controller_view(state).mount(), state)
    });
    top_level.set_content(Some(Control::boxed(&root)));
    let top_level_ref: &TopLevel = &top_level;
    let capture = || {
        top_level_ref
            .capture_rendered_frame()
            .expect("a rendered frame")
    };

    // The first frames, without the focus.
    let frame = capture();
    let button5 = find_button(&root, "Button5");
    let place = button5
        .translate_point(Point::new(0.0, 0.0), &top_level)
        .expect("in the root");
    let size = button5.bounds().size();
    // The outer line of the ring (2 px, from 3 px to 1 px outside the button), at the middle of
    // the left side and of the top side.
    let left = (place.x - 2.0, place.y + size.height / 2.0);
    let top = (place.x + size.width / 2.0, place.y - 2.0);
    let before = pixel(&frame, left.0, left.1, "1-before-focus");
    assert!(!is_ring(before), "no ring before the focus: {before:?}");

    // The focus comes once the window has the input, after the first frames.
    assert!(state.focus_initial_button());
    assert!(button5.classes().contains(":focus-visible"));
    let frame = capture();
    for (name, (x, y)) in [("left", left), ("top", top)] {
        let ring = pixel(&frame, x, y, "2-focus");
        assert!(
            is_ring(ring),
            "the ring of button 5 on its {name} side after the focus: {ring:?}"
        );
    }

    // Later changes elsewhere: the status line, as the memory figure changes once a second.
    for mib in 100..103 {
        state.memory_mib.set(Some(mib));
        let ring = pixel(&capture(), left.0, left.1, &format!("3-status-{mib}"));
        assert!(
            is_ring(ring),
            "the ring after the status line changed to {mib} MiB: {ring:?}"
        );
    }

    owner.dispose();
}
