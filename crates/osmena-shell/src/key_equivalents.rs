//! The keys a page is given before the menu bar, on macOS.
//!
//! A page comes before the browser for every keymap command that is not
//! reserved (`routing::page_first`): the window sends the page the key
//! and runs the command only if the page leaves it alone. On macOS the
//! window never sees such a key by itself. AppKit offers every key-down
//! to the key window's views as a key equivalent and then to the menu
//! bar, before any `keyDown:`, and the menu bar carries the keymap's
//! chords (`menus::menu_bar`), so its item ran the command and the page
//! saw nothing: a document editor's own find never opened on Cmd+F.
//!
//! So winit's view class is given a `performKeyEquivalent:`, which it
//! does not define: for a chord of [`chords`], in the browser window
//! that has the keyboard, it hands the event to the view's own
//! `keyDown:` and answers yes, and the menu bar is never asked. The key
//! then arrives as any other, and the one routing rule decides
//! (`KeyRouter`): to the page first, or the command at once while the
//! chrome has the keys. Every other key is left to the menu bar as
//! before: the reserved commands, the editing chords, the system's own.

use osmena_core::{KeyChord, Keymap};

/// The chords the window must get ahead of the menu bar: every chord of
/// a keymap command a page comes before, on an engine that says when a
/// page left a key alone (`engine_reports`, `EngineInfo::unhandled_keys`).
/// None on an engine that does not: there the menu bar runs the command.
pub fn chords(keymap: &Keymap, engine_reports: bool) -> Vec<KeyChord> {
    if !engine_reports {
        return Vec::new();
    }
    keymap
        .bindings()
        .filter(|(_, kind)| !kind.reserved())
        .map(|(chord, _)| chord)
        .collect()
}

/// `window` has the keyboard: it gets `chords` ahead of the menu bar
/// from now on, and no other window does. Called when a browser window
/// gains the keyboard, with [`chords`] of its profile's keymap.
#[cfg(target_os = "macos")]
pub fn claim(window: &winit::window::Window, chords: Vec<KeyChord>) {
    let Some(view) = mac::view_of(window) else {
        return;
    };
    mac::install(view);
    mac::CLAIM.with(|claim| *claim.borrow_mut() = Some((mac::address(view), chords)));
}

/// `window` lost the keyboard or is going: it gets no key ahead of the
/// menu bar any more. Nothing changes if another window has claimed
/// since.
#[cfg(target_os = "macos")]
pub fn release(window: &winit::window::Window) {
    let Some(view) = mac::view_of(window) else {
        return;
    };
    mac::CLAIM.with(|claim| {
        let mut claim = claim.borrow_mut();
        if claim
            .as_ref()
            .is_some_and(|(held, _)| *held == mac::address(view))
        {
            *claim = None;
        }
    });
}

/// Elsewhere no menu takes a key before the window.
#[cfg(not(target_os = "macos"))]
pub fn claim(_window: &winit::window::Window, _chords: Vec<KeyChord>) {}

/// Elsewhere no menu takes a key before the window.
#[cfg(not(target_os = "macos"))]
pub fn release(_window: &winit::window::Window) {}

/// The modifiers of an `NSEvent`'s `modifierFlags`, as a chord has them.
#[cfg(any(target_os = "macos", test))]
fn modifiers_of(flags: usize) -> keyboard_types::Modifiers {
    use keyboard_types::Modifiers;
    // NSEventModifierFlagShift, Control, Option and Command.
    [
        (1 << 17, Modifiers::SHIFT),
        (1 << 18, Modifiers::CONTROL),
        (1 << 19, Modifiers::ALT),
        (1 << 20, Modifiers::META),
    ]
    .into_iter()
    .filter(|(flag, _)| flags & flag != 0)
    .fold(Modifiers::empty(), |all, (_, modifier)| all | modifier)
}

#[cfg(target_os = "macos")]
mod mac {
    use std::cell::{Cell, RefCell};
    use std::ffi::c_char;

    use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Sel};
    use objc2::{class, ffi, msg_send, sel};
    use osmena_chrome::keyutils::code_of;
    use osmena_core::KeyChord;
    use winit::platform::scancode::PhysicalKeyExtScancode;
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    /// `NSEventTypeKeyDown`.
    const KEY_DOWN: usize = 10;

    thread_local! {
        /// The view of the browser window with the keyboard, by address
        /// (compared, never followed), and the chords it gets first.
        pub(super) static CLAIM: RefCell<Option<(usize, Vec<KeyChord>)>> =
            const { RefCell::new(None) };
        /// Whether the method was put into the view's class.
        static INSTALLED: Cell<bool> = const { Cell::new(false) };
    }

    pub(super) fn address(view: &AnyObject) -> usize {
        std::ptr::from_ref(view) as usize
    }

    /// The content view of a live winit window.
    pub(super) fn view_of(window: &winit::window::Window) -> Option<&AnyObject> {
        let handle = window.window_handle().ok()?;
        let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
            return None;
        };
        // SAFETY: the handle of a live winit window names its content
        // view, which lives as long as the window borrowed here.
        Some(unsafe { handle.ns_view.cast::<AnyObject>().as_ref() })
    }

    /// `-[NSView performKeyEquivalent:]` for winit's view: a key-down of
    /// a claimed chord, in the view that claimed it, is the view's own
    /// key; anything else is `NSView`'s to answer, which leaves it to
    /// the menu bar.
    extern "C-unwind" fn perform(this: &AnyObject, _cmd: Sel, event: *mut AnyObject) -> Bool {
        // SAFETY: AppKit calls this on the main thread with a live
        // `NSEvent` (nil-checked); the getters are plain, with the
        // return types AppKit declares (`NSEventType` and
        // `NSEventModifierFlags` are `NSUInteger`, `keyCode` an
        // `unsigned short`). `keyDown:` is the view's own method, called
        // as AppKit would have called it had no menu item matched. The
        // borrow of `CLAIM` ends before it: winit may run the
        // application's handler inside, which may claim or release.
        unsafe {
            if let Some(event) = event.as_ref() {
                let kind: usize = msg_send![event, type];
                if kind == KEY_DOWN {
                    let key: u16 = msg_send![event, keyCode];
                    let flags: usize = msg_send![event, modifierFlags];
                    let physical = winit::keyboard::PhysicalKey::from_scancode(u32::from(key));
                    let chord = KeyChord::new(super::modifiers_of(flags), code_of(physical));
                    let ours = CLAIM.with(|claim| {
                        claim.borrow().as_ref().is_some_and(|(view, chords)| {
                            *view == address(this) && chords.contains(&chord)
                        })
                    });
                    if ours {
                        log::debug!("{chord} kept from the menu bar: the window routes it");
                        let _: () = msg_send![this, keyDown: event];
                        return Bool::YES;
                    }
                }
            }
            msg_send![super(this, class!(NSView)), performKeyEquivalent: event]
        }
    }

    /// Put [`perform`] into the class of `view`, once.
    pub(super) fn install(view: &AnyObject) {
        if INSTALLED.get() {
            return;
        }
        INSTALLED.set(true);
        let class: &AnyClass = view.class();
        let selector = sel!(performKeyEquivalent:);
        // The inherited method says how the signature is encoded here.
        let Some(inherited) = class.instance_method(selector) else {
            log::warn!(
                "the content view has no performKeyEquivalent:; the menu bar keeps its keys"
            );
            return;
        };
        // SAFETY: `perform` has the signature of the method it stands
        // for (`BOOL (id, SEL, NSEvent *)`), with the encoding of the
        // inherited one. `class_addMethod` adds an override of a
        // superclass's implementation and leaves a method the class
        // itself defines alone (it then answers NO), so nothing of
        // winit's is replaced. Classes are never deallocated here.
        let added = unsafe {
            let types: *const c_char = ffi::method_getTypeEncoding(std::ptr::from_ref(inherited));
            let imp: Imp = std::mem::transmute::<
                extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject) -> Bool,
                Imp,
            >(perform);
            ffi::class_addMethod(std::ptr::from_ref(class).cast_mut(), selector, imp, types)
        };
        if added.as_bool() {
            log::debug!(
                "{} taught to keep a page's keys from the menu bar",
                class.name().to_string_lossy()
            );
        } else {
            // A winit that defines the method itself: nothing was added,
            // and the menu bar takes these keys before any page.
            log::warn!(
                "{} has its own performKeyEquivalent:; the menu bar keeps its keys",
                class.name().to_string_lossy()
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use keyboard_types::{Code, Modifiers};
    use osmena_core::{CommandKind, Platform};

    use super::*;

    /// The window gets the chords of the commands a page comes before,
    /// and the menu bar keeps the reserved ones.
    #[test]
    fn the_window_gets_the_chords_a_page_comes_before() {
        let keymap = Keymap::defaults(Platform::MacOs);
        let chords = chords(&keymap, true);
        let cmd = |code| KeyChord::new(Modifiers::META, code);
        assert!(chords.contains(&cmd(Code::KeyF)), "Find in page");
        assert!(chords.contains(&cmd(Code::KeyL)), "Focus address bar");
        for (chord, kind) in keymap.bindings() {
            assert_eq!(chords.contains(&chord), !kind.reserved(), "{chord}");
        }
        assert!(!chords.contains(&cmd(Code::KeyT)), "New tab is reserved");
        assert!(!chords.contains(&cmd(Code::KeyW)), "Close tab is reserved");
        assert!(!chords.contains(&cmd(Code::KeyQ)), "Quit is reserved");
        // A chord the keymap does not hold is nobody's here.
        assert!(!chords.contains(&cmd(Code::KeyZ)));
    }

    /// An engine that never says a page left a key alone gives a page no
    /// key first, so the menu bar keeps them all.
    #[test]
    fn an_engine_that_cannot_answer_leaves_every_chord_to_the_menu_bar() {
        assert!(chords(&Keymap::defaults(Platform::MacOs), false).is_empty());
    }

    /// A command the user rebinds takes its place by what it is, not by
    /// its keys.
    #[test]
    fn a_rebound_command_is_judged_by_its_kind() {
        let mut keymap = Keymap::defaults(Platform::MacOs);
        let cmd_f = KeyChord::new(Modifiers::META, Code::KeyF);
        keymap.set_chords(CommandKind::NewTab, &[cmd_f]);
        assert!(!chords(&keymap, true).contains(&cmd_f));
    }

    #[test]
    fn the_systems_modifier_flags_are_a_chords_modifiers() {
        assert_eq!(modifiers_of(0), Modifiers::empty());
        assert_eq!(modifiers_of(1 << 20), Modifiers::META);
        assert_eq!(
            modifiers_of((1 << 20) | (1 << 17)),
            Modifiers::META | Modifiers::SHIFT
        );
        assert_eq!(
            modifiers_of((1 << 18) | (1 << 19)),
            Modifiers::CONTROL | Modifiers::ALT
        );
        // Caps Lock, the keypad and the function flag are no part of a
        // chord.
        assert_eq!(
            modifiers_of((1 << 16) | (1 << 21) | (1 << 23) | (1 << 20)),
            Modifiers::META
        );
    }
}
