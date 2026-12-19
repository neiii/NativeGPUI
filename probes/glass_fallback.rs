//! Gate: `glass`, a glass that `passes_presses` and `glass_container` draw on any macOS
//! native-gpui runs on. With Liquid Glass (macOS 26 and later) they are the stock glass
//! views; without it (macOS 15) a glass is an `NSVisualEffectView` and a container
//! places no view, where making either glass class would panic. Either way the plain
//! glass takes a press, the passing one lets it through to GPUI, and a member of a
//! container that frosts the desktop sits under GPUI with it, taking none. Liquid Glass's
//! clip leaves room for its shadow, which a press there passes through to GPUI. Exits 0
//! pass, 1 fail.

#[path = "support/hit_probe.rs"]
mod hit_probe;

use std::process::ExitCode;

use gpui::{Context, Render, Window, div, prelude::*, px};
use hit_probe::{
    centre_in, class_of, covers, fail, find, gpui_view, hit_rows, is_kind, report_due,
};
use native_gpui::{glass, glass_available, glass_container, native_root};
use objc2::rc::Retained;
use objc2_app_kit::NSView;
use objc2_foundation::NSPoint;

/// Where each glass sits: the plain and passing glasses on the first row, a member of a
/// container frosting GPUI on the second, one of a container frosting the desktop on
/// the third.
const ROWS: [f32; 3] = [20., 80., 140.];

struct Probe {
    frames: usize,
}

fn slot(left: f32, top: f32) -> gpui::Div {
    div()
        .absolute()
        .left(px(left))
        .top(px(top))
        .w(px(100.))
        .h(px(40.))
}

impl Render for Probe {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.frames += 1;
        if report_due(self.frames) {
            report(window);
        }
        native_root(
            div()
                .size_full()
                .child(slot(20., ROWS[0]).child(glass("plain").corner_radius(px(20.))))
                .child(
                    slot(140., ROWS[0])
                        .child(glass("passing").passes_presses().corner_radius(px(20.))),
                )
                // Each container fills the window, so each gets a box of its own, or
                // layout would stack the second below the first.
                .child(
                    div()
                        .absolute()
                        .size_full()
                        .child(glass_container("over").child(slot(20., ROWS[1]).child(glass("member")))),
                )
                .child(
                    div().absolute().size_full().child(
                        glass_container("under")
                            .frosting_desktop()
                            .child(slot(20., ROWS[2]).child(glass("desktop member"))),
                    ),
                ),
        )
    }
}

fn report(window: &Window) {
    let gpui = gpui_view(window);
    let content = unsafe { gpui.superview() }.expect("gpui's view is inside a content view");
    content.layoutSubtreeIfNeeded();
    content.displayIfNeeded();

    let available = glass_available();
    println!("Liquid Glass: {available}");
    let (glass_class, passing_class) = if available {
        ("NSGlassEffectView", "NGPassingGlass")
    } else {
        ("NSVisualEffectView", "NGBackdrop")
    };
    let Some(passing) = find(&content, passing_class) else {
        fail(&format!(
            "the library placed no {passing_class} for the passing glass"
        ));
        return;
    };
    let container = find(&content, "NSGlassEffectContainerView");
    match (available, &container) {
        (true, None) => fail("the library placed no glass container on a Mac with Liquid Glass"),
        (false, Some(_)) => fail("a glass container was placed on a Mac without Liquid Glass"),
        _ => {}
    }

    // Each row's glass is the view of the glass's kind there, by ancestry as `find`
    // matches, since AppKit observes a stock glass through a KVO subclass of its own; on
    // the first row, the one that isn't the passing glass.
    let views = descendants(&content);
    // GPUI's rows run down; the content view's y runs down only when it is flipped.
    let down = if content.isFlipped() { 1. } else { -1. };
    let row_y = |top: f32| centre_in(&passing, &content).y + down * f64::from(top - ROWS[0]);
    let on_row = |top: f32| {
        views.iter().find(|view| {
            !std::ptr::eq(&***view, &*passing)
                && is_kind(view, glass_class)
                && (centre_in(view, &content).y - row_y(top)).abs() < 1.
        })
    };
    let (Some(plain), Some(member), Some(desktop)) =
        (on_row(ROWS[0]), on_row(ROWS[1]), on_row(ROWS[2]))
    else {
        fail(&format!(
            "the library placed no {glass_class} for the plain glass or a container's member"
        ));
        return;
    };
    // The passing glass's row means something only if no other hosted view is there.
    let passing_at = centre_in(&passing, &content);
    if covers(plain, &content, passing_at) {
        fail("the plain glass covers the passing glass's point; move one of them");
        return;
    }
    // Liquid Glass's clip leaves its shadow 40 points of room, cut at the window: the plain
    // glass spans 20 to 120 across and 20 to 60 down a 260-point window, so its clip spans
    // 0 to 160 and 0 to 100. A material has no shadow, and its clip is its frame.
    // The passing glass, 140 to 240 across, is cut at the window's right edge the same way,
    // so its clip is the same size: it is the branch FAIM's toast takes.
    let want = if available { (160., 100.) } else { (100., 40.) };
    for (name, glass) in [("plain", plain), ("passing", &passing)] {
        let Some(clip) = (unsafe { glass.superview() }) else {
            fail(&format!("the {name} glass has no clip view"));
            return;
        };
        let got = clip.frame().size;
        println!("{name} glass's clip: {} x {}", got.width, got.height);
        if (got.width - want.0).abs() > 0.5 || (got.height - want.1).abs() > 0.5 {
            fail(&format!(
                "the {name} glass's clip is {} x {}, not {} x {}",
                got.width, got.height, want.0, want.1
            ));
        }
    }
    // Between the plain glass and the passing one, inside the plain glass's room.
    let room_at = NSPoint::new(centre_in(plain, &content).x + 60., passing_at.y);
    println!(
        "plain: {}, passing: {}, members: {} and {}, container: {}",
        class_of(plain),
        class_of(&passing),
        class_of(member),
        class_of(desktop),
        container
            .as_ref()
            .map_or("none".into(), |view| class_of(view))
    );

    hit_rows(
        &gpui,
        &[
            (
                "over the plain glass",
                centre_in(plain, &content),
                plain,
                false,
            ),
            ("over the passing glass", passing_at, &gpui, true),
            ("in the plain glass's shadow room", room_at, &gpui, true),
            (
                "over the member frosting GPUI",
                centre_in(member, &content),
                member,
                false,
            ),
            (
                "over the member frosting the desktop",
                centre_in(desktop, &content),
                &gpui,
                true,
            ),
        ],
        38,
        24,
    );
}

fn descendants(root: &NSView) -> Vec<Retained<NSView>> {
    root.subviews()
        .iter()
        .flat_map(|sub| {
            let below = descendants(&sub);
            std::iter::once(sub).chain(below)
        })
        .collect()
}

fn main() -> ExitCode {
    hit_probe::run(260., 260., || Probe { frames: 0 })
}
