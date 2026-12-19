use std::cell::RefCell;
use std::collections::HashMap;
use std::panic::Location;
use std::ptr;
use std::sync::OnceLock;

use gpui::{
    AnyElement, App, Bounds, Display, Element, ElementId, GlobalElementId, Hsla,
    InspectorElementId, IntoElement, LayoutId, Pixels, Rgba, Size, Style, Window, point, px,
};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, NSObject};
use objc2::{MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSColor, NSGlassEffectContainerView, NSGlassEffectView, NSGlassEffectViewStyle, NSResponder,
    NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState,
    NSVisualEffectView,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect};

#[cfg(feature = "private-api")]
use super::glass_private::{GlassInteractionState, GlassSubvariant, GlassVariant, Private};
use super::material::{Backdrop, apply_corner_radius};
use crate::bridge::appkit::{Container, rects_equal, to_rect};
use crate::bridge::host::{Layer, NativeHost, Slot, element_key, full_size, hosted_element};
use crate::system::color::to_nscolor;

fn tint_color(color: Hsla) -> Retained<NSColor> {
    thread_local! {
        static CACHE: RefCell<HashMap<u32, Retained<NSColor>>> = RefCell::new(HashMap::new());
    }
    let rgba = Rgba::from(color);
    let byte = |c: f32| (c.clamp(0., 1.) * 255.).round() as u32;
    let key = byte(rgba.r) << 24 | byte(rgba.g) << 16 | byte(rgba.b) << 8 | byte(rgba.a);
    CACHE.with(|cache| {
        if let Some(color) = cache.borrow().get(&key) {
            return color.clone();
        }
        let color = to_nscolor(color);
        cache.borrow_mut().insert(key, color.clone());
        color
    })
}

/// A `glass_container` its members paint inside: the view they go in, and the layer
/// they take from it. Without Liquid Glass there is no view, only the layer.
struct OpenContainer {
    content: Option<Retained<NSView>>,
    layer: Layer,
}

thread_local! {
    static OPEN: RefCell<Vec<OpenContainer>> = const { RefCell::new(Vec::new()) };
}

/// How far past its frame Liquid Glass's shadow reaches, which it draws in a key window:
/// measured on macOS 26.6.2 round a 180 by 36 capsule, about 30 points to the sides and
/// above, and 40 below, where the shadow falls. Clipped at the frame, it showed as a grey
/// rectangle round the glass.
const SHADOW_ROOM: Pixels = px(40.);

/// Whether this Mac has Liquid Glass: `NSGlassEffectView` and
/// `NSGlassEffectContainerView` came with macOS 26, and objc2 panics making a view of a
/// class the runtime can't find, as it does registering a subclass of one. Without
/// them, [`glass`] draws an `NSVisualEffectView` and [`glass_container`] paints its
/// members as they are, so an app that runs on macOS 15 draws the material macOS 15 has.
pub fn glass_available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| {
        AnyClass::get(c"NSGlassEffectView").is_some()
            && AnyClass::get(c"NSGlassEffectContainerView").is_some()
    })
}

pub fn glass(id: impl Into<ElementId>) -> Glass {
    Glass {
        id: id.into(),
        layer: Layer::Above,
        corner_radius: None,
        tint: None,
        clear: false,
        passes_presses: false,
        #[cfg(feature = "private-api")]
        private: Private::default(),
    }
}

pub struct Glass {
    id: ElementId,
    layer: Layer,
    corner_radius: Option<Pixels>,
    tint: Option<Hsla>,
    clear: bool,
    passes_presses: bool,
    #[cfg(feature = "private-api")]
    private: Private,
}

impl Glass {
    pub fn frosting_gpui(mut self) -> Self {
        self.layer = Layer::Above;
        self
    }

    pub fn frosting_desktop(mut self) -> Self {
        self.layer = Layer::Below;
        self
    }

    pub fn corner_radius(mut self, radius: Pixels) -> Self {
        self.corner_radius = Some(radius);
        self
    }

    pub fn tint(mut self, color: impl Into<Hsla>) -> Self {
        self.tint = Some(color.into());
        self
    }

    pub fn clear(mut self, clear: bool) -> Self {
        self.clear = clear;
        self
    }

    /// Lets a press through to whatever is under the glass, as a surface that asks nothing
    /// of the pointer, such as a toast, needs. Stock, the glass takes every press across
    /// its bounds, GPUI's under it included.
    pub fn passes_presses(mut self) -> Self {
        self.passes_presses = true;
        self
    }

    fn layout(&self) -> Style {
        full_size()
    }

    fn paint(&mut self, slot: Slot, _: &mut Window, _: &mut App) {
        let container = OPEN.with(|open| {
            open.borrow()
                .last()
                .map(|open| (open.content.clone(), open.layer))
        });
        let layer = container.as_ref().map_or(self.layer, |&(_, layer)| layer);
        let parent = container
            .as_ref()
            .and_then(|(content, _)| content.as_deref());
        if !glass_available() {
            self.paint_material(&slot, layer, parent);
            return;
        }
        // A glass whose `passes_presses` changes is rebuilt, since the host keeps a slot's
        // view only while its type stays.
        let view: Retained<NSGlassEffectView> = if self.passes_presses {
            Retained::into_super(slot.host.place_with_room_in(
                slot.key,
                layer,
                parent,
                slot.bounds,
                SHADOW_ROOM,
                slot.mask,
                |mtm, _| PassingGlass::new(mtm),
            ))
        } else {
            slot.host.place_with_room_in(
                slot.key,
                layer,
                parent,
                slot.bounds,
                SHADOW_ROOM,
                slot.mask,
                |mtm, _| NSGlassEffectView::new(mtm),
            )
        };

        #[cfg(not(feature = "private-api"))]
        {
            let style = glass_style(self.clear);
            if view.style() != style {
                view.setStyle(style);
            }
        }
        #[cfg(feature = "private-api")]
        self.private.apply(&view, self.clear);
        if let Some(radius) = self.corner_radius {
            let radius = radius.to_f64();
            if view.cornerRadius() != radius {
                view.setCornerRadius(radius);
            }
        }
        let tint = self.tint.map(tint_color);
        if view.tintColor().as_deref() != tint.as_deref() {
            view.setTintColor(tint.as_deref());
        }
    }

    /// The glass on a Mac without Liquid Glass ([`glass_available`]): the material macOS
    /// draws popovers with, regular or clear, frosting GPUI's content or the desktop as
    /// the glass would, with its corners and whether it takes a press. A tint and the
    /// private-API settings have no counterpart on a material and are left out.
    fn paint_material(&self, slot: &Slot, layer: Layer, parent: Option<&NSView>) {
        let view: Retained<NSVisualEffectView> = if self.passes_presses {
            Retained::into_super(slot.host.place_in(
                slot.key,
                layer,
                parent,
                slot.bounds,
                slot.mask,
                |mtm, _| Backdrop::new(mtm),
            ))
        } else {
            slot.host
                .place_in(slot.key, layer, parent, slot.bounds, slot.mask, |mtm, _| {
                    NSVisualEffectView::new(mtm)
                })
        };
        let material = if self.clear {
            NSVisualEffectMaterial::FullScreenUI
        } else {
            NSVisualEffectMaterial::Popover
        };
        if view.material() != material {
            view.setMaterial(material);
        }
        let blending = match layer {
            Layer::Above => NSVisualEffectBlendingMode::WithinWindow,
            Layer::Below => NSVisualEffectBlendingMode::BehindWindow,
        };
        if view.blendingMode() != blending {
            view.setBlendingMode(blending);
        }
        if view.state() != NSVisualEffectState::Active {
            view.setState(NSVisualEffectState::Active);
        }
        apply_corner_radius(&view, self.corner_radius.map_or(0., Pixels::to_f64));
    }
}

hosted_element!(Glass);

#[cfg(feature = "private-api")]
impl Glass {
    /// Overrides [`Glass::clear`].
    pub fn variant(mut self, variant: GlassVariant) -> Self {
        self.private.variant = Some(variant);
        self
    }

    /// Sent only where [`GlassVariant::accepts`] the pairing.
    pub fn subvariant(mut self, subvariant: GlassSubvariant) -> Self {
        self.private.subvariant = subvariant;
        self
    }

    pub fn interaction_state(mut self, state: GlassInteractionState) -> Self {
        self.private.interaction = state;
        self
    }

    pub fn subdued(mut self, subdued: bool) -> Self {
        self.private.subdued = subdued;
        self
    }

    pub fn scrim(mut self, scrim: bool) -> Self {
        self.private.scrim = scrim;
        self
    }

    pub fn content_lensing(mut self, lensing: bool) -> Self {
        self.private.lensing = lensing;
        self
    }
}

define_class!(
    /// A glass that answers `hitTest:` with nothing, so a press goes to the view under it,
    /// as `NGBackdrop` does for a material.
    #[unsafe(super(NSGlassEffectView, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NGPassingGlass"]
    struct PassingGlass;

    impl PassingGlass {
        #[unsafe(method(hitTest:))]
        fn hit_test(&self, _point: NSPoint) -> *mut NSView {
            ptr::null_mut()
        }
    }
);

impl PassingGlass {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![Self::alloc(mtm), init] }
    }
}

pub(crate) fn glass_style(clear: bool) -> NSGlassEffectViewStyle {
    if clear {
        NSGlassEffectViewStyle::Clear
    } else {
        NSGlassEffectViewStyle::Regular
    }
}

define_class!(
    /// Stock, it answers `hitTest:` with itself across its whole bounds.
    #[unsafe(super(NSGlassEffectContainerView, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NGGlassContainer"]
    struct Batch;

    impl Batch {
        #[unsafe(method(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> *mut NSView {
            let Some(content) = self.contentView() else {
                return ptr::null_mut();
            };
            let local = unsafe { self.superview() }
                .map_or(point, |parent| self.convertPoint_fromView(point, Some(&parent)));
            unsafe { msg_send![&*content, hitTest: local] }
        }
    }
);

impl Batch {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![Self::alloc(mtm), init] }
    }
}

pub fn glass_container(id: impl Into<ElementId>) -> GlassContainer {
    GlassContainer {
        id: id.into(),
        layer: Layer::Above,
        spacing: None,
        children: Vec::new(),
    }
}

pub struct GlassContainer {
    id: ElementId,
    layer: Layer,
    spacing: Option<Pixels>,
    children: Vec<AnyElement>,
}

impl GlassContainer {
    pub fn frosting_gpui(mut self) -> Self {
        self.layer = Layer::Above;
        self
    }

    pub fn frosting_desktop(mut self) -> Self {
        self.layer = Layer::Below;
        self
    }

    pub fn spacing(mut self, spacing: Pixels) -> Self {
        self.spacing = Some(spacing);
        self
    }

    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.children.push(child.into_any_element());
        self
    }

    pub fn children(mut self, children: impl IntoIterator<Item = impl IntoElement>) -> Self {
        self.children
            .extend(children.into_iter().map(IntoElement::into_any_element));
        self
    }
}

impl Element for GlassContainer {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let children: Vec<LayoutId> = self
            .children
            .iter_mut()
            .map(|child| child.request_layout(window, cx))
            .collect();
        let style = Style {
            display: Display::Flex,
            size: Size::full(),
            ..Default::default()
        };
        (window.request_layout(style, children, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        for child in &mut self.children {
            child.prepaint(window, cx);
        }
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        // Without Liquid Glass there is nothing to merge the members' glass, so each draws
        // its own material where it is, on the container's layer as it would in the view.
        if !glass_available() {
            self.paint_members(None, window, cx);
            return;
        }
        let key = element_key(id);
        let host = NativeHost::get(window, cx);
        let viewport = Bounds {
            origin: point(px(0.), px(0.)),
            size: window.viewport_size(),
        };
        let view = host.place(key, self.layer, viewport, viewport, |mtm, _| {
            let view = Batch::new(mtm);
            let content = Container::new(mtm, NSRect::ZERO, false);
            view.setContentView(Some(content.as_ref()));
            view
        });
        let content = view.contentView();
        if let Some(content) = &content {
            let fill = to_rect(viewport);
            if !rects_equal(content.frame(), fill) {
                content.setFrame(fill);
            }
        }
        if let Some(spacing) = self.spacing {
            let spacing = spacing.to_f64();
            if view.spacing() != spacing {
                view.setSpacing(spacing);
            }
        }

        if content.is_some() {
            self.paint_members(content, window, cx);
        } else {
            for child in &mut self.children {
                child.paint(window, cx);
            }
        }
    }
}

impl GlassContainer {
    /// Paints the members with this container open, so each glass among them takes its
    /// layer and goes in `content` when there is one.
    fn paint_members(
        &mut self,
        content: Option<Retained<NSView>>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let depth = OPEN.with(|open| {
            let mut open = open.borrow_mut();
            let depth = open.len();
            open.push(OpenContainer {
                content,
                layer: self.layer,
            });
            depth
        });
        for child in &mut self.children {
            child.paint(window, cx);
        }
        OPEN.with(|open| open.borrow_mut().truncate(depth));
    }
}

#[cfg(test)]
mod tests {
    use objc2_foundation::NSProcessInfo;

    use super::glass_available;

    #[test]
    fn liquid_glass_is_there_from_macos_26_on() {
        let version = NSProcessInfo::processInfo().operatingSystemVersion();
        assert_eq!(glass_available(), version.majorVersion >= 26);
    }
}
