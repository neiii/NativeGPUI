# The `faim` branch

FAIM's GUI draws its macOS chrome with native-gpui on gpui-fast (neiii/faim-http,
ADR-0017). This branch is Cafekery/NativeGPUI's `main` at 63a384c with the changes
below, and nothing else. FAIM pins it by `rev`.

## Changes

1. **gpui-fast in place of zed's GPUI.** `gpui` is `gpui-fast` 0.1.23, exact, with
   default features off, so it brings no Wayland or X11. The examples'
   `gpui_platform` is `gpui-fast-platform` 0.1.23 with `font-kit`. An app that depends
   on native-gpui turns `font-kit` on through its own `gpui_platform`, as FAIM does.
2. **No vendored `gpui_macos`.** native-gpui's source never names it: the dependency
   only made Cargo build the patched copy in `crates/gpui-macos`. That copy, its seven
   patches and the `[patch]` that pointed zed's GPUI at it are left out. The patches
   are written against zed's `gpui_macos` at 90d8514, before zed moved it from `cocoa`
   to `objc2`, so none applies to gpui-fast's. Porting them to gpui-fast is FAIM's
   follow-up work, on neiii/gpui-fast.
3. **Only native-gpui is in the workspace.** `crates/` (the vendored `gpui_macos`) and
   `founder/` (Found'er) still build against zed's GPUI, so `[workspace]` excludes
   them.
4. **`Keystroke::parse_with_os` for menu chords.** gpui-fast's `Keystroke::parse` takes
   a `&'static str`, and a menu's chord is a `String` built at run time.
   `src/bridge/menus.rs` parses it with `parse_with_os(chord, OperatingSystem::Mac)`,
   the same parser with `secondary-` resolved for macOS.

5. **`image` without its default features.** native-gpui uses its pixel types alone
   (`RgbaImage`, `Frame`). The defaults turn on every codec for gpui-fast's copy too,
   AVIF encoding included, which brings `rav1e` and the unmaintained `paste`
   (RUSTSEC-2024-0436).
6. **No hand-written `IntoElement` for an `Element`.** gpui-fast 0.1.17 syncs zed at
   `78f5d74`, whose GPUI has `impl<T: Element> IntoElement for T`. native-gpui's identity
   impls (`NativeMaterial`, `GlassContainer`, `NativeContextMenu`, `CursorRegion`, the
   window-chrome regions, and the ones `hosted_element!` and `wrapper_element!` write)
   conflict with it and are gone; the blanket impl does the same.
7. **No toolbar or window-tab rows in the menu bar.** `install_menus` leaves out New Tab
   (File), Show Toolbar, Customize Toolbar…, Show Tab Bar and Show All Tabs (View), and
   Show Previous Tab, Show Next Tab, Move Tab to New Window and Merge All Windows
   (Window). FAIM's windows have no toolbar and no tabs, and gpui turns automatic window
   tabbing off for a window opened without a tabbing identifier, so AppKit adds none of
   its own either. `window_tabs` still gives a window tabs, with its + button, which
   `install_menus` still teaches the app delegate; an app that calls it adds the rows it
   wants with `extend_menu`. The `menu_bar` probe checks no menu holds one.
8. **`NativeLabel::fitting_size(window)`.** The size AppKit fits a label's text to on one
   line, at the font the label draws with, rounded up to `window`'s pixels as a drawn
   field's `fittingSize` is. It measures on every call, with no cache to grow by every
   text an app shows. FAIM's toasts size their capsule to it. The `label_fitting`
   probe checks it against the drawn label's own `fittingSize`, and that a box one point
   narrower cuts the text off.
9. **A menu opened from a key.** `open_menu(at, entries, on_close, window, cx)` opens
   `MenuEntry` rows as an AppKit menu with its top-left corner at a point in the window,
   where a click puts a `native_context_menu` with `MenuOrigin::ElementTopLeft`, and runs
   `on_close` once it closes, with the chosen row's index or `None` when Esc or a click
   outside closed it, so an app can take away what it marked while the menu was open
   (FAIM's row menu rings the row it is open on, #909). It answers whether the menu will
   open: a second `open_menu` before the first menu's tracking starts is refused, and
   its `on_close` never runs, so the app takes its mark away then; and
   `open_command_menu(at, commands, window, cx)` does the same for `MenuCommand` rows,
   each dispatching its action as a menu bar row does; the rows a popup is opened with
   are released from the action table once it closes, where the menu bar's stay (rows a
   filled submenu adds while it is open stay, as the menu bar's filled submenus' do). Both enter AppKit's
   tracking loop on a later turn through `track_later`, which `NativeContextMenu`'s click
   path was rewritten to share, so a rebase can conflict in its `paint` too.
   The `menu_from_key` example opens one on ↩ and the other on ⇧↩; with `NG_DRIVE=1` it
   sends the keys, picks a row in each and checks what it got, then closes a third with
   no pick and checks `on_close` got `None`, then opens two in one turn and checks only
   the first opens and answers.
10. **`MenuCommand::boxed(title, action)`.** A row from an action an app holds as a
   `Box<dyn Action>`, which `new`'s `impl Action` can't take: FAIM builds its menu bar
   from a table of commands, each making its action boxed. `new` calls it.
11. **`Glass::passes_presses()`.** A glass that lets a press through to whatever is under
   it: FAIM's toast is Liquid Glass at a pane's foot and asks nothing of the pointer, so
   a click on the rows under it has to reach them. Stock, `NSGlassEffectView` answers
   `hitTest:` with itself across its bounds; with `passes_presses` the glass is an
   `NGPassingGlass`, which answers with nothing, as `NGBackdrop` does for a material. A
   glass whose setting changes is rebuilt, as the host rebuilds any slot whose view
   changes type.
12. **`MenuEntry::chord(chord)`.** A `MenuEntry` row's key from a chord, read as
   `MenuCommand::key` reads it (`"cmd-shift-backspace"`), where `MenuEntry::key` takes the
   character `AppKit` shows. FAIM's row menu opens `MenuEntry` rows through `open_menu`
   and shows each command's key as its menu bar row does (#909).
13. **`on_menu_command(run)` and `MenuInput`.** A row's action goes to `run` with what
   picked the row, in place of `App::dispatch_action`, which can't say: `CommandSink`
   reads `NSApp.currentEvent`'s type while `AppKit` sends the row's action, before it
   spawns the dispatch. A key down, from the row's key equivalent, or a key up, from ↩ in
   an open menu, is `MenuInput::Key`, and anything else is `MenuInput::Pointer`. FAIM's window moves a
   change a click makes and lands one a key makes (neiii/faim-http#705), and a click in
   the menu bar never reaches the window, so gpui's last input there can't tell them
   apart (neiii/faim-http#847). With no `run` set, a row dispatches as before.
14. **Glass on a Mac without Liquid Glass.** `NSGlassEffectView` and
   `NSGlassEffectContainerView` came with macOS 26, and objc2 panics making a view of a
   class the runtime can't find, so `glass` killed any app on macOS 15 the moment it
   drew one (neiii/faim-http#1811: every FAIM toast). `glass_available()` says whether
   both classes are there. Where they aren't, `glass` draws an `NSVisualEffectView` in
   their place, with the popover material (full-screen UI's when `clear`), blending
   within the window when it frosts GPUI and behind it when it frosts the desktop, its
   corners, and `NGBackdrop`'s `hitTest:` when it `passes_presses`; a tint and the
   private-API settings have no counterpart there and are left out. `glass_container`
   places no container view, and its members take its layer as they would inside one:
   a member of a container that frosts the desktop sits under GPUI, as on macOS 26.
15. **Room for Liquid Glass's shadow.** In a key window `NSGlassEffectView` draws a soft
   shadow past its frame, about 30 points to the sides and above a toast-sized capsule and
   40 below, where it falls, and the host clips every view it
   places to its bounds, so the shadow showed as a grey rectangle round the glass
   (neiii/faim-http#1827: every FAIM toast on macOS 26). `glass` places its view with
   `NativeHost::place_with_room_in`, which leaves 40 points round the bounds inside the
   clip, still cut at the content mask; the clip answers `hitTest:` with nothing where
   no view is, so a press in the room still reaches what's under it. `place_in` is
   `place_with_room_in` with no room, and `place_between_frames` takes the room too, so
   a rebase onto a changed `place_between_frames` conflicts in `host.rs` and
   `surfaces.rs`. The material a Mac without Liquid Glass draws has no shadow and keeps
   its frame as its clip. `custom_glass`'s stock `NSGlassEffectView`, its body where the
   private layers are missing, is still placed with no room; FAIM doesn't use it.

## Moves

- 2026-11-29, gpui-fast 0.1.17 to 0.1.19, for longbridge/gpui-fast#169 to #172 (neiii/faim-http#675). Only the two versions and `Cargo.lock` changed: every change above builds on 0.1.19 as written. 0.1.19 brings upstream native views (zed#67311, zed#67316), a `NativeView` element that hosts an `NSView` in a GPUI window. native-gpui's own hosting does the same job, but none of the changes above is one that `NativeView` replaces: they add menu rows, a label's size, glass that passes presses and menu chords to native-gpui's controls, and gpui-fast's `NativeView` offers none of them.
- 2026-12-23, gpui-fast 0.1.19 to 0.1.23 (neiii/faim-http#1777). In `src/`, only `system_font_tabular` changed, for `FontFeatures`' typed tags: every change above builds on 0.1.23 as written. `App::open_window` returns a task since 0.1.22 (zed#66285), so each example and probe awaits its window in a task of its own, and fails as loudly as before when it can't open; dropping the task would cancel the window.

## Checked

On macOS 27 (Apple silicon), `cargo build --examples` builds every example and probe,
with and without `private-api`. Dev
builds need LLVM, since Cranelift can't compile gpui-fast's `ctor` `asm!`.
`window_chrome` and `sidebar` render as on zed's GPUI. Changes 7 to 9 were checked in a
macOS 27 VM: the `menu_bar` probe (its `fire` rows stay BLOCKED unbundled), the
`label_fitting` probe, and `menu_from_key` with `NG_DRIVE=1`, which checks change 9's
`on_close` too. Change 12 is checked by `cargo test --lib`'s
`a_chord_is_its_key_and_modifiers`, and change 13's reading of an event by
`a_key_picks_a_row_as_a_key_and_a_click_as_the_pointer`; FAIM checks a menu-bar
click and key equivalent live in its macOS VM. Two `cargo test --lib`
tests, `the_folder_icon_is_blue` and `the_installer_package_icon_is_orange`, fail on
macOS 27 before these changes too.

Change 14 is checked by the `glass_fallback` probe, run by hand in a macOS 15.6.1 VM (an
`NSVisualEffectView` per glass, an `NGBackdrop` for the passing one, no container) and
a macOS 26.6.2 one (the stock glass classes): there the plain glass and a member frosting
GPUI take a press, and the passing glass and a member frosting the desktop let it through
to GPUI. On 15 it fails when the container's layer isn't handed to its members.
`glass_hit` still passes on 26. `cargo test --lib`'s
`liquid_glass_is_there_from_macos_26_on` passes on macOS 15.6.1, 26.6.2 and 27.

Change 15 is checked by `glass_fallback` too: on macOS 26.6.2 the plain and the passing
glass's clips are each 160 by 100, a 100 by 40 frame with 40 points of room cut at the
window's edge, and a press in the plain glass's room reaches GPUI; on 15.6.1 each clip is
its frame. Without the change the probe fails on 26. `glass_hit` still passes on 26, and `cargo test --lib`'s
`room_grows_a_clip_past_its_view_but_not_past_the_mask` checks the clip's bounds. The
shadow itself was compared in a key window on 26.6.2: cut into a rectangle at the frame
without the change, fading out round the capsule with it. Round a lone 180 by 36 capsule
it turns white 40 points below with this room and with 80, so 40 cuts nothing.

On gpui-fast 0.1.23, as on 0.1.19 before it (macOS 27, Apple silicon, nightly-2026-11-09): `cargo build --locked --examples` builds every example and probe, with and without `private-api`, and `cargo test --lib` passes but for the same two icon tests.

## Updating

Rebase onto Cafekery/NativeGPUI's `main`, keep the changes above, and move
`gpui-fast` and `gpui-fast-platform` together to the release FAIM's `gui/Cargo.toml`
pins.
