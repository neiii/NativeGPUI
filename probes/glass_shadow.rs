//! Gate: a glass's clip leaves room for the shadow it draws past its frame in a key window, cut
//! at the window, and a press in that room still reaches GPUI. Exits 0 pass, 1 fail.

#[path = "support/hit_probe.rs"]
mod hit_probe;

use std::process::ExitCode;

use gpui::{Context, Render, Window, div, prelude::*, px};
use hit_probe::{centre_in, class_of, covers, fail, find, gpui_view, hit_rows, report_due};
use native_gpui::{glass, native_root};
use objc2_foundation::NSPoint;

struct Probe {
    frames: usize,
}

impl Render for Probe {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.frames += 1;
        if report_due(self.frames) {
            report(window);
        }
        native_root(
            div().size_full().child(
                div()
                    .absolute()
                    .left(px(20.))
                    .top(px(20.))
                    .w(px(100.))
                    .h(px(40.))
                    .child(glass("panel").corner_radius(px(20.))),
            ),
        )
    }
}

fn report(window: &Window) {
    let gpui = gpui_view(window);
    let content = unsafe { gpui.superview() }.expect("gpui's view is inside a content view");
    content.layoutSubtreeIfNeeded();
    content.displayIfNeeded();

    let Some(panel) = find(&content, "NSGlassEffectView") else {
        fail("the library placed no glass");
        return;
    };
    let Some(clip) = (unsafe { panel.superview() }) else {
        fail("the glass has no clip view");
        return;
    };
    // The glass spans 20 to 120 across and 20 to 60 down; 40 points of room, cut at the window's
    // edge, span 0 to 160 and 0 to 100.
    let size = clip.frame().size;
    println!(
        "glass: {}, clip: {} x {}",
        class_of(&panel),
        size.width,
        size.height
    );
    if (size.width - 160.).abs() > 0.5 || (size.height - 100.).abs() > 0.5 {
        fail(&format!(
            "the glass's clip is {} x {}, not 160 x 100",
            size.width, size.height
        ));
    }

    let panel_at = centre_in(&panel, &content);
    let room_at = NSPoint::new(panel_at.x + 60., panel_at.y);
    if covers(&panel, &content, room_at) {
        fail("the room's point is on the glass; move it");
        return;
    }
    hit_rows(
        &gpui,
        &[
            ("over the glass", panel_at, &panel, false),
            ("in the glass's shadow room", room_at, &gpui, true),
        ],
        30,
        24,
    );
}

fn main() -> ExitCode {
    hit_probe::run(260., 260., || Probe { frames: 0 })
}
