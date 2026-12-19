//! Gate: `glass`, a glass that `passes_presses` and a `glass_container` draw on any macOS
//! native-gpui runs on. With Liquid Glass (macOS 26 and later) they are the stock glass
//! views; without it (macOS 15) a glass is an `NSVisualEffectView` and the container
//! places no view, where making either glass class would panic. Either way the plain
//! glass takes a press and the passing one lets it through to GPUI. Exits 0 pass, 1 fail.

#[path = "support/hit_probe.rs"]
mod hit_probe;

use std::process::ExitCode;

use gpui::{Context, Render, Window, div, prelude::*, px};
use hit_probe::{centre_in, class_of, covers, fail, find, gpui_view, hit_rows, report_due};
use native_gpui::{glass, glass_available, glass_container, native_root};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::NSView;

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
            div()
                .size_full()
                .child(
                    div()
                        .absolute()
                        .left(px(20.))
                        .top(px(20.))
                        .w(px(100.))
                        .h(px(40.))
                        .child(glass("plain").corner_radius(px(20.))),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(140.))
                        .top(px(20.))
                        .w(px(100.))
                        .h(px(40.))
                        .child(glass("passing").passes_presses().corner_radius(px(20.))),
                )
                .child(
                    glass_container("batch").child(
                        div()
                            .absolute()
                            .left(px(20.))
                            .top(px(100.))
                            .w(px(100.))
                            .h(px(40.))
                            .child(glass("member")),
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
    let (Some(passing), Some(container)) = (
        find(&content, passing_class),
        Some(find(&content, "NSGlassEffectContainerView")),
    ) else {
        fail(&format!(
            "the library placed no {passing_class} for the passing glass"
        ));
        return;
    };
    match (available, &container) {
        (true, None) => fail("the library placed no glass container on a Mac with Liquid Glass"),
        (false, Some(_)) => fail("a glass container was placed on a Mac without Liquid Glass"),
        _ => {}
    }
    // The plain glass is the other view of the glass's kind on the passing glass's row:
    // the member sits on the row below. By ancestry, as `find` matches, since AppKit
    // observes a stock glass through a KVO subclass of its own.
    let row = centre_in(&passing, &content).y;
    let plain = descendants(&content).into_iter().find(|view| {
        !std::ptr::eq(&**view, &*passing)
            && is_kind(view, glass_class)
            && (centre_in(view, &content).y - row).abs() < 1.
    });
    let Some(plain) = plain else {
        fail(&format!(
            "the library placed no {glass_class} for the plain glass"
        ));
        return;
    };
    // The passing glass's row means something only if no other hosted view is there.
    let passing_at = centre_in(&passing, &content);
    if covers(&plain, &content, passing_at) {
        fail("the plain glass covers the passing glass's point; move one of them");
        return;
    }
    println!(
        "plain: {}, passing: {}, container: {}",
        class_of(&plain),
        class_of(&passing),
        container
            .as_ref()
            .map_or("none".into(), |view| class_of(view))
    );

    hit_rows(
        &gpui,
        &[
            (
                "over the plain glass",
                centre_in(&plain, &content),
                &plain,
                false,
            ),
            ("over the passing glass", passing_at, &gpui, true),
        ],
        28,
        24,
    );
}

fn is_kind(view: &NSView, name: &str) -> bool {
    let object: &AnyObject = view.as_ref();
    std::iter::successors(Some(object.class()), |class| class.superclass())
        .any(|class| class.name().to_string_lossy() == name)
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
    hit_probe::run(260., 170., || Probe { frames: 0 })
}
