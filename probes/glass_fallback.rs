//! Gate: `glass` and `glass_container` draw on a Mac with or without Liquid Glass. With it (macOS
//! 26 and later) they are the stock glass views; without it a glass is an `NSVisualEffectView`
//! and a container places no view, where making either glass class would panic. Either way a
//! glass takes a press, and a member of a container that frosts the desktop sits under GPUI and
//! takes none. Exits 0 pass, 1 fail.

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

/// Each glass's top: a plain glass, a member of a container frosting GPUI, and one of a container
/// frosting the desktop.
const ROWS: [f32; 3] = [20., 80., 140.];
const HEIGHT: f32 = 40.;

struct Probe {
    frames: usize,
}

fn slot(top: f32) -> gpui::Div {
    div()
        .absolute()
        .left(px(20.))
        .top(px(top))
        .w(px(100.))
        .h(px(HEIGHT))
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
                .child(slot(ROWS[0]).child(glass("plain").corner_radius(px(20.))))
                // A container fills its parent, so each gets a box of its own, or layout would
                // stack the second below the first.
                .child(
                    div()
                        .absolute()
                        .size_full()
                        .child(glass_container("over").child(slot(ROWS[1]).child(glass("member")))),
                )
                .child(
                    div().absolute().size_full().child(
                        glass_container("under")
                            .frosting_desktop()
                            .child(slot(ROWS[2]).child(glass("desktop member"))),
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
    let glass_class = if available {
        "NSGlassEffectView"
    } else {
        "NSVisualEffectView"
    };
    let container = find(&content, "NSGlassEffectContainerView");
    match (available, &container) {
        (true, None) => fail("the library placed no glass container on a Mac with Liquid Glass"),
        (false, Some(_)) => fail("a glass container was placed on a Mac without Liquid Glass"),
        _ => {}
    }

    // A row's glass is the view of the glass's kind centred on it, since AppKit adds views of its
    // own inside a stock glass. GPUI's rows run down from its view's top; the content view's y
    // runs down only when it is flipped.
    let views = descendants(&content);
    let middle = centre_in(&gpui, &content).y;
    let half = gpui.bounds().size.height / 2.;
    let down = if content.isFlipped() { 1. } else { -1. };
    let on_row = |top: f32| {
        let y = middle + down * (f64::from(top + HEIGHT / 2.) - half);
        views
            .iter()
            .find(|view| is_kind(view, glass_class) && (centre_in(view, &content).y - y).abs() < 1.)
    };
    let (Some(plain), Some(member), Some(desktop)) =
        (on_row(ROWS[0]), on_row(ROWS[1]), on_row(ROWS[2]))
    else {
        fail(&format!(
            "the library placed no {glass_class} for the plain glass or a container's member"
        ));
        return;
    };
    // The desktop member's verdict is an absence: it means something only where no other glass is.
    let desktop_at = centre_in(desktop, &content);
    if covers(plain, &content, desktop_at) || covers(member, &content, desktop_at) {
        fail("another glass covers the desktop member's point; move one of them");
        return;
    }
    println!(
        "plain: {}, members: {} and {}, container: {}",
        class_of(plain),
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
            (
                "over the member frosting GPUI",
                centre_in(member, &content),
                member,
                false,
            ),
            (
                "over the member frosting the desktop",
                desktop_at,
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
    hit_probe::run(260., 220., || Probe { frames: 0 })
}
