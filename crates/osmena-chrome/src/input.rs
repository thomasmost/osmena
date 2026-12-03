//! winit input to engine input, and the key-routing rule. Coordinates are
//! converted by the window (toolbar offset, physical pixels); this module
//! maps the enums and decides where a key goes.

use keyboard_types::{Code, Modifiers};
use osmena_core::{
    ButtonAction, CommandKind, EngineInput, Extension, KeyChord, Keymap, MouseButton, ShortcutsOff,
};
use winit::event::{ElementState, Ime, MouseScrollDelta};

pub fn mouse_button(button: winit::event::MouseButton) -> MouseButton {
    match button {
        winit::event::MouseButton::Left => MouseButton::Primary,
        winit::event::MouseButton::Right => MouseButton::Secondary,
        winit::event::MouseButton::Middle => MouseButton::Auxiliary,
        winit::event::MouseButton::Back => MouseButton::Back,
        winit::event::MouseButton::Forward => MouseButton::Forward,
        winit::event::MouseButton::Other(n) => MouseButton::Other(n),
    }
}

pub fn button_action(state: ElementState) -> ButtonAction {
    match state {
        ElementState::Pressed => ButtonAction::Down,
        ElementState::Released => ButtonAction::Up,
    }
}

/// Wheel delta in pixels, `(dx, dy)`. winit reports one wheel notch as
/// one line on Windows; `line_px` (the engine's `wheel_line_px`) is how
/// far one line scrolls.
pub fn wheel_delta(delta: MouseScrollDelta, line_px: f32) -> (f64, f64) {
    match delta {
        MouseScrollDelta::LineDelta(dx, dy) => ((dx * line_px) as f64, (dy * line_px) as f64),
        MouseScrollDelta::PixelDelta(p) => (p.x, p.y),
    }
}

pub fn ime(ime: &Ime) -> Option<EngineInput> {
    match ime {
        Ime::Enabled => Some(EngineInput::ImeStart),
        Ime::Preedit(text, _) => Some(EngineInput::ImePreedit(text.clone())),
        Ime::Commit(text) => Some(EngineInput::ImeCommit(text.clone())),
        Ime::Disabled => Some(EngineInput::ImeDismissed),
    }
}

/// One keyboard shortcut an enabled extension declares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExtensionChord<'a> {
    pub chord: KeyChord,
    /// The extension's id.
    pub extension: &'a str,
    /// The command's name in the extension's manifest.
    pub name: &'a str,
}

/// The shortcuts of `extensions` that can fire: every command with a
/// chord that the user has not switched off (`off`,
/// `Settings::extension_shortcuts_off`), of every enabled extension, in
/// the list's order (which decides between two extensions that declare
/// the same chord: the first wins). A shortcut that is off is not here at
/// all, so its key goes where it would had the extension suggested none,
/// and it holds its chord for nobody: the next command listed that
/// declares the same chord gets it.
pub fn extension_chords<'a>(
    extensions: &'a [Extension],
    off: &ShortcutsOff,
) -> Vec<ExtensionChord<'a>> {
    extensions
        .iter()
        .filter(|extension| extension.enabled)
        .flat_map(|extension| {
            extension
                .commands
                .iter()
                .filter(|command| !off.is_off(&extension.id, &command.name))
                .filter_map(move |command| {
                    command.chord.map(|chord| ExtensionChord {
                        chord,
                        extension: &extension.id,
                        name: &command.name,
                    })
                })
        })
        .collect()
}

/// The index into `extensions` of the entry that takes `chord` when the
/// keymap does not hold it: the first one declaring it, which is the rule
/// [`route_key`] applies. `None` when no entry declares it. The settings
/// window asks the same question to say who holds a shortcut.
pub fn extension_taking(extensions: &[ExtensionChord<'_>], chord: KeyChord) -> Option<usize> {
    let chord = KeyChord::new(chord.modifiers, chord.code);
    extensions
        .iter()
        .position(|e| KeyChord::new(e.chord.modifiers, e.chord.code) == chord)
}

/// Where a key event goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyRoute {
    /// egui: a widget (the address bar) has keyboard focus, or egui got
    /// the press of this key.
    Egui,
    /// The initial press of a chord bound in the keymap.
    Command(CommandKind),
    /// The initial press of an extension's chord that the keymap does not
    /// hold: the index into the chords given.
    Extension(usize),
    /// The view that has the keyboard: the active tab's page, or the side
    /// panel's.
    Page,
}

/// The routing rule: a bound chord with Cmd or Ctrl held fires its command
/// on the initial press even while an egui field (the address bar) has
/// focus, so shortcuts keep working there; otherwise egui takes every key
/// while it has focus; otherwise bound chords on their initial press
/// (auto-repeats and releases never trigger commands); otherwise the page.
///
/// "Bound" is the keymap first. A chord the keymap does not hold is then
/// looked up among `extensions` (the enabled extensions' shortcuts that
/// are not switched off, from [`extension_chords`]) under the same
/// conditions, so a shortcut an extension declares never takes a chord
/// from the keymap, whoever has the keyboard.
///
/// This is the stateless first cut for one event, used as is by the
/// settings window (which has no page and passes no extensions). It is
/// [`route_key_with_panel`] with the Diagnostics panel shut. Browser
/// windows go through [`crate::routing::KeyRouter`], which applies this
/// rule to presses and repeats and then sends repeats and releases to the
/// side that got the press, so a key that fired a command never reaches
/// the page.
pub fn route_key(
    egui_wants_keyboard: bool,
    pressed: bool,
    repeat: bool,
    modifiers: Modifiers,
    code: Code,
    keymap: &Keymap,
    extensions: &[ExtensionChord<'_>],
) -> KeyRoute {
    route_key_with_panel(
        false,
        egui_wants_keyboard,
        pressed,
        repeat,
        KeyChord::new(modifiers, code),
        keymap,
        extensions,
    )
}

/// [`route_key`] for a window that may have the Diagnostics panel open
/// (`panel_open`, the window's `ChromeState::diagnostics_open`), with the
/// chord given as a whole. The panel's chord is the one place the panel
/// changes the rule: while it is open, the keymap's Diagnostics chord is
/// a command whatever its modifiers, which is what closes the panel. The
/// rest of the rule is [`route_key`]'s.
pub fn route_key_with_panel(
    panel_open: bool,
    egui_wants_keyboard: bool,
    pressed: bool,
    repeat: bool,
    chord: KeyChord,
    keymap: &Keymap,
    extensions: &[ExtensionChord<'_>],
) -> KeyRoute {
    let with_primary = chord
        .modifiers
        .intersects(Modifiers::CONTROL | Modifiers::META);
    let initial = pressed && !repeat;
    let bound = if initial { keymap.resolve(chord) } else { None };
    let extension = if initial && bound.is_none() {
        extension_taking(extensions, chord)
    } else {
        None
    };
    // With the Diagnostics panel open, egui holds the keyboard for the panel
    // whatever the chord, so its own chord, with any modifiers, is a command
    // here and closes the panel. The other chords are unchanged: the panel
    // leaves them to egui, and with the panel shut a field types them.
    let panel_chord = panel_open && bound == Some(CommandKind::Diagnostics);
    match (egui_wants_keyboard, bound, extension) {
        (true, Some(kind), _) if with_primary || panel_chord => KeyRoute::Command(kind),
        (true, None, Some(index)) if with_primary => KeyRoute::Extension(index),
        (true, _, _) => KeyRoute::Egui,
        (false, Some(kind), _) => KeyRoute::Command(kind),
        (false, None, Some(index)) => KeyRoute::Extension(index),
        (false, None, None) => KeyRoute::Page,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use osmena_core::extension::ExtensionCommand;
    use osmena_core::{Extension, Platform, ShortcutsOff};

    #[test]
    fn line_deltas_scale_to_pixels_and_pixel_deltas_pass_through() {
        assert_eq!(
            wheel_delta(MouseScrollDelta::LineDelta(0.0, -1.0), 100.0),
            (0.0, -100.0)
        );
        assert_eq!(
            wheel_delta(MouseScrollDelta::LineDelta(0.0, -1.0), 76.0),
            (0.0, -76.0)
        );
        assert_eq!(
            wheel_delta(
                MouseScrollDelta::PixelDelta(winit::dpi::PhysicalPosition::new(3.0, 4.0)),
                100.0
            ),
            (3.0, 4.0)
        );
    }

    #[test]
    fn buttons_map_one_to_one() {
        assert_eq!(
            mouse_button(winit::event::MouseButton::Left),
            MouseButton::Primary
        );
        assert_eq!(
            mouse_button(winit::event::MouseButton::Right),
            MouseButton::Secondary
        );
        assert_eq!(
            mouse_button(winit::event::MouseButton::Middle),
            MouseButton::Auxiliary
        );
        assert_eq!(
            mouse_button(winit::event::MouseButton::Other(7)),
            MouseButton::Other(7)
        );
        assert_eq!(button_action(ElementState::Pressed), ButtonAction::Down);
    }

    fn mac() -> Keymap {
        Keymap::defaults(Platform::MacOs)
    }

    #[test]
    fn egui_focus_takes_unbound_keys_but_primary_chords_still_fire() {
        let r = route_key(
            true,
            true,
            false,
            Modifiers::empty(),
            Code::KeyA,
            &mac(),
            &[],
        );
        assert_eq!(r, KeyRoute::Egui, "typing goes to the address bar");
        let r = route_key(true, true, false, Modifiers::META, Code::KeyA, &mac(), &[]);
        assert_eq!(r, KeyRoute::Egui, "Cmd+A is unbound: egui selects all");
        let r = route_key(true, true, false, Modifiers::META, Code::KeyT, &mac(), &[]);
        assert_eq!(
            r,
            KeyRoute::Command(CommandKind::NewTab),
            "Cmd+T works while the address bar has focus"
        );
        let r = route_key(true, false, false, Modifiers::META, Code::KeyT, &mac(), &[]);
        assert_eq!(r, KeyRoute::Egui, "the release goes to egui");
    }

    #[test]
    fn bound_chord_on_initial_press_is_a_command() {
        let r = route_key(false, true, false, Modifiers::META, Code::KeyT, &mac(), &[]);
        assert_eq!(r, KeyRoute::Command(CommandKind::NewTab));
    }

    #[test]
    fn repeats_and_releases_of_chords_never_fire_commands() {
        let r = route_key(false, true, true, Modifiers::META, Code::KeyT, &mac(), &[]);
        assert_eq!(r, KeyRoute::Page);
        let r = route_key(
            false,
            false,
            false,
            Modifiers::META,
            Code::KeyT,
            &mac(),
            &[],
        );
        assert_eq!(r, KeyRoute::Page);
    }

    #[test]
    fn unbound_keys_reach_the_page() {
        let r = route_key(
            false,
            true,
            false,
            Modifiers::empty(),
            Code::KeyA,
            &mac(),
            &[],
        );
        assert_eq!(r, KeyRoute::Page);
        let r = route_key(
            false,
            true,
            false,
            Modifiers::empty(),
            Code::Escape,
            &mac(),
            &[],
        );
        assert_eq!(r, KeyRoute::Page, "Escape belongs to the page");
        let r = route_key(
            false,
            true,
            false,
            Modifiers::META,
            Code::ArrowLeft,
            &mac(),
            &[],
        );
        assert_eq!(r, KeyRoute::Page, "Cmd+Left edits text in fields");
    }

    /// The mac keymap with Diagnostics rebound to `chord` alone.
    fn diagnostics_on(chord: KeyChord) -> Keymap {
        let mut keymap = mac();
        keymap.set_chords(CommandKind::Diagnostics, &[chord]);
        keymap
    }

    /// The initial press of `chord` with the window's panel state and
    /// whether egui holds the keyboard.
    fn press_with_panel(
        panel_open: bool,
        egui: bool,
        chord: KeyChord,
        keymap: &Keymap,
    ) -> KeyRoute {
        route_key_with_panel(panel_open, egui, true, false, chord, keymap, &[])
    }

    #[test]
    fn with_the_panel_open_a_bare_function_key_closes_it_while_egui_holds_the_keyboard() {
        let f12 = KeyChord::new(Modifiers::empty(), Code::F12);
        let keymap = diagnostics_on(f12);
        assert_eq!(
            press_with_panel(true, true, f12, &keymap),
            KeyRoute::Command(CommandKind::Diagnostics),
            "the panel takes every key, and its own chord closes it"
        );
        assert_eq!(
            route_key_with_panel(true, true, true, true, f12, &keymap, &[]),
            KeyRoute::Egui,
            "a repeat of that key is the panel's, not a second command"
        );
    }

    #[test]
    fn with_the_panel_open_shift_alt_d_closes_it_while_egui_holds_the_keyboard() {
        let chord = KeyChord::new(Modifiers::SHIFT | Modifiers::ALT, Code::KeyD);
        let keymap = diagnostics_on(chord);
        assert_eq!(
            press_with_panel(true, true, chord, &keymap),
            KeyRoute::Command(CommandKind::Diagnostics)
        );
    }

    #[test]
    fn with_the_panel_shut_a_field_still_types_the_diagnostics_key() {
        let f12 = KeyChord::new(Modifiers::empty(), Code::F12);
        assert_eq!(
            press_with_panel(false, true, f12, &diagnostics_on(f12)),
            KeyRoute::Egui,
            "a bare function key the address bar may need is typed there"
        );
        let shift_alt_d = KeyChord::new(Modifiers::SHIFT | Modifiers::ALT, Code::KeyD);
        assert_eq!(
            press_with_panel(false, true, shift_alt_d, &diagnostics_on(shift_alt_d)),
            KeyRoute::Egui,
            "a letter-only chord does not eat typing"
        );
    }

    #[test]
    fn with_the_panel_open_another_chord_without_cmd_or_ctrl_still_goes_to_egui() {
        let mut keymap = mac();
        let shift_f9 = KeyChord::new(Modifiers::SHIFT, Code::F9);
        keymap.set_chords(CommandKind::NewTab, &[shift_f9]);
        assert_eq!(
            press_with_panel(true, true, shift_f9, &keymap),
            KeyRoute::Egui,
            "the panel takes every other key"
        );
    }

    #[test]
    fn the_default_diagnostics_chord_is_a_command_with_the_panel_open_or_shut() {
        let keymap = mac();
        let chord = KeyChord::new(
            Modifiers::SHIFT | Modifiers::ALT | Modifiers::META,
            Code::KeyD,
        );
        for (panel_open, egui) in [(true, true), (false, true), (false, false)] {
            assert_eq!(
                press_with_panel(panel_open, egui, chord, &keymap),
                KeyRoute::Command(CommandKind::Diagnostics),
                "panel open {panel_open}, egui {egui}"
            );
        }
    }

    /// Cmd+E, which the mac keymap leaves free.
    fn cmd_e() -> KeyChord {
        KeyChord::new(Modifiers::META, Code::KeyE)
    }

    /// Alt+Shift+Y, free too, and without Cmd or Ctrl.
    fn alt_shift_y() -> KeyChord {
        KeyChord::new(Modifiers::ALT | Modifiers::SHIFT, Code::KeyY)
    }

    fn extension(id: &str, enabled: bool, commands: &[(&str, Option<KeyChord>)]) -> Extension {
        Extension {
            id: id.to_string(),
            name: id.to_uppercase(),
            version: "1".to_string(),
            description: String::new(),
            enabled,
            icon: None,
            action_title: None,
            side_panel: false,
            commands: commands
                .iter()
                .map(|(name, chord)| ExtensionCommand {
                    name: name.to_string(),
                    description: String::new(),
                    chord: *chord,
                })
                .collect(),
        }
    }

    #[test]
    fn the_test_chords_are_free_in_the_keymap() {
        assert_eq!(mac().resolve(cmd_e()), None);
        assert_eq!(mac().resolve(alt_shift_y()), None);
    }

    #[test]
    fn only_enabled_extensions_commands_with_a_chord_are_listed() {
        let extensions = [
            extension("aaa", true, &[("open", Some(cmd_e())), ("no-key", None)]),
            extension("bbb", false, &[("off", Some(alt_shift_y()))]),
            extension("ccc", true, &[("save", Some(alt_shift_y()))]),
        ];
        assert_eq!(
            extension_chords(&extensions, &ShortcutsOff::default()),
            [
                ExtensionChord {
                    chord: cmd_e(),
                    extension: "aaa",
                    name: "open",
                },
                ExtensionChord {
                    chord: alt_shift_y(),
                    extension: "ccc",
                    name: "save",
                },
            ]
        );
    }

    #[test]
    fn an_extensions_chord_fires_on_its_initial_press() {
        let chords = [ExtensionChord {
            chord: cmd_e(),
            extension: "aaa",
            name: "open",
        }];
        let r = route_key(
            false,
            true,
            false,
            Modifiers::META,
            Code::KeyE,
            &mac(),
            &chords,
        );
        assert_eq!(r, KeyRoute::Extension(0));
    }

    #[test]
    fn a_chord_in_the_keymap_beats_an_extensions() {
        // The extension asks for Cmd+T, which is New tab.
        let chords = [ExtensionChord {
            chord: KeyChord::new(Modifiers::META, Code::KeyT),
            extension: "aaa",
            name: "open",
        }];
        let r = route_key(
            false,
            true,
            false,
            Modifiers::META,
            Code::KeyT,
            &mac(),
            &chords,
        );
        assert_eq!(r, KeyRoute::Command(CommandKind::NewTab));
        let r = route_key(
            true,
            true,
            false,
            Modifiers::META,
            Code::KeyT,
            &mac(),
            &chords,
        );
        assert_eq!(
            r,
            KeyRoute::Command(CommandKind::NewTab),
            "in the address bar too"
        );
    }

    #[test]
    fn repeats_and_releases_never_fire_an_extensions_command() {
        let chords = [ExtensionChord {
            chord: cmd_e(),
            extension: "aaa",
            name: "open",
        }];
        let r = route_key(
            false,
            true,
            true,
            Modifiers::META,
            Code::KeyE,
            &mac(),
            &chords,
        );
        assert_eq!(r, KeyRoute::Page);
        let r = route_key(
            false,
            false,
            false,
            Modifiers::META,
            Code::KeyE,
            &mac(),
            &chords,
        );
        assert_eq!(r, KeyRoute::Page);
    }

    /// As for the keymap: while a field of the chrome has the keyboard, a
    /// chord with Cmd or Ctrl still fires, and one without is typing.
    #[test]
    fn egui_focus_lets_through_only_an_extensions_primary_chords() {
        let chords = [
            ExtensionChord {
                chord: cmd_e(),
                extension: "aaa",
                name: "open",
            },
            ExtensionChord {
                chord: alt_shift_y(),
                extension: "ccc",
                name: "save",
            },
        ];
        let r = route_key(
            true,
            true,
            false,
            Modifiers::META,
            Code::KeyE,
            &mac(),
            &chords,
        );
        assert_eq!(r, KeyRoute::Extension(0));
        let r = route_key(
            true,
            true,
            false,
            Modifiers::ALT | Modifiers::SHIFT,
            Code::KeyY,
            &mac(),
            &chords,
        );
        assert_eq!(r, KeyRoute::Egui);
        let r = route_key(
            false,
            true,
            false,
            Modifiers::ALT | Modifiers::SHIFT,
            Code::KeyY,
            &mac(),
            &chords,
        );
        assert_eq!(r, KeyRoute::Extension(1));
    }

    #[test]
    fn the_first_extension_listed_wins_a_chord_two_declare() {
        let chords = [
            ExtensionChord {
                chord: cmd_e(),
                extension: "aaa",
                name: "open",
            },
            ExtensionChord {
                chord: cmd_e(),
                extension: "ccc",
                name: "other",
            },
        ];
        let r = route_key(
            false,
            true,
            false,
            Modifiers::META,
            Code::KeyE,
            &mac(),
            &chords,
        );
        assert_eq!(r, KeyRoute::Extension(0));
    }

    #[test]
    fn the_first_listed_entry_takes_a_chord_and_no_entry_takes_an_undeclared_one() {
        let extensions = [
            extension("aaa", true, &[("open", Some(cmd_e()))]),
            extension("ccc", true, &[("other", Some(cmd_e()))]),
        ];
        let chords = extension_chords(&extensions, &ShortcutsOff::default());
        assert_eq!(extension_taking(&chords, cmd_e()), Some(0));
        assert_eq!(extension_taking(&chords, alt_shift_y()), None);
    }

    #[test]
    fn a_disabled_extension_takes_no_chord_so_a_later_one_does() {
        let extensions = [
            extension("aaa", false, &[("open", Some(cmd_e()))]),
            extension("ccc", true, &[("other", Some(cmd_e()))]),
        ];
        let chords = extension_chords(&extensions, &ShortcutsOff::default());
        let taker = extension_taking(&chords, cmd_e()).expect("ccc declares the chord");
        assert_eq!(chords[taker].extension, "ccc");
    }

    /// The shortcuts switched off: each `(extension, command)` given.
    fn switched_off(shortcuts: &[(&str, &str)]) -> ShortcutsOff {
        let mut off = ShortcutsOff::default();
        for (extension, command) in shortcuts {
            off.set(extension, command, true);
        }
        off
    }

    /// Where the initial press of `chord` goes, the page having the
    /// keyboard or (`egui`) a field of the chrome.
    fn press(egui: bool, chord: KeyChord, chords: &[ExtensionChord<'_>]) -> KeyRoute {
        route_key(
            egui,
            true,
            false,
            chord.modifiers,
            chord.code,
            &mac(),
            chords,
        )
    }

    #[test]
    fn a_switched_off_shortcut_is_not_listed_and_its_extensions_others_are() {
        let extensions = [extension(
            "aaa",
            true,
            &[
                ("_execute_action", Some(cmd_e())),
                ("save", Some(alt_shift_y())),
            ],
        )];
        let off = switched_off(&[("aaa", "_execute_action")]);
        assert_eq!(
            extension_chords(&extensions, &off),
            [ExtensionChord {
                chord: alt_shift_y(),
                extension: "aaa",
                name: "save",
            }]
        );
        // A named command is switched the same way.
        let off = switched_off(&[("aaa", "save")]);
        assert_eq!(
            extension_chords(&extensions, &off),
            [ExtensionChord {
                chord: cmd_e(),
                extension: "aaa",
                name: "_execute_action",
            }]
        );
        // The switch names a command of an extension: the same name in
        // another extension, or a name nobody declares, takes nothing away.
        let off = switched_off(&[("zzz", "save"), ("aaa", "gone")]);
        assert_eq!(extension_chords(&extensions, &off).len(), 2);
    }

    /// The key of a shortcut that is off goes where it would go had the
    /// extension suggested none: to the page, or to the chrome's field.
    #[test]
    fn the_key_of_a_switched_off_shortcut_goes_to_the_page() {
        let extensions = [extension(
            "aaa",
            true,
            &[("_execute_action", Some(cmd_e()))],
        )];
        let on = extension_chords(&extensions, &ShortcutsOff::default());
        assert_eq!(press(false, cmd_e(), &on), KeyRoute::Extension(0));
        assert_eq!(press(true, cmd_e(), &on), KeyRoute::Extension(0));
        let off = switched_off(&[("aaa", "_execute_action")]);
        let chords = extension_chords(&extensions, &off);
        assert_eq!(press(false, cmd_e(), &chords), KeyRoute::Page);
        assert_eq!(press(true, cmd_e(), &chords), KeyRoute::Egui);
    }

    /// The order rule is unchanged: the first shortcut listed that can
    /// fire wins. One that is off cannot fire, so it holds the chord for
    /// nobody, as a disabled extension's does not.
    #[test]
    fn a_switched_off_shortcut_leaves_its_chord_to_the_next_that_declares_it() {
        let extensions = [
            extension("aaa", true, &[("open", Some(cmd_e()))]),
            extension("ccc", true, &[("other", Some(cmd_e()))]),
        ];
        let off = switched_off(&[("aaa", "open")]);
        let chords = extension_chords(&extensions, &off);
        let KeyRoute::Extension(taker) = press(false, cmd_e(), &chords) else {
            panic!("ccc declares the chord and is on");
        };
        assert_eq!(chords[taker].extension, "ccc");
        assert_eq!(chords[taker].name, "other");
        // Within one extension too: its second command gets the keys.
        let extensions = [extension(
            "aaa",
            true,
            &[("open", Some(cmd_e())), ("close", Some(cmd_e()))],
        )];
        let chords = extension_chords(&extensions, &off);
        let taker = extension_taking(&chords, cmd_e()).expect("close declares it");
        assert_eq!(chords[taker].name, "close");
        // Both off: the page's.
        let off = switched_off(&[("aaa", "open"), ("aaa", "close")]);
        let chords = extension_chords(&extensions, &off);
        assert_eq!(press(false, cmd_e(), &chords), KeyRoute::Page);
    }

    #[test]
    fn the_keymap_still_beats_an_extensions_chord_on_or_off() {
        let cmd_t = KeyChord::new(Modifiers::META, Code::KeyT);
        let extensions = [
            extension("aaa", true, &[("open", Some(cmd_t))]),
            extension("ccc", true, &[("other", Some(cmd_t))]),
        ];
        for off in [
            ShortcutsOff::default(),
            switched_off(&[("aaa", "open")]),
            switched_off(&[("aaa", "open"), ("ccc", "other")]),
        ] {
            let chords = extension_chords(&extensions, &off);
            assert_eq!(
                press(false, cmd_t, &chords),
                KeyRoute::Command(CommandKind::NewTab)
            );
            assert_eq!(
                press(true, cmd_t, &chords),
                KeyRoute::Command(CommandKind::NewTab)
            );
        }
    }

    #[test]
    fn a_second_command_of_one_extension_loses_a_chord_its_first_command_holds() {
        let extensions = [extension(
            "aaa",
            true,
            &[("open", Some(cmd_e())), ("close", Some(cmd_e()))],
        )];
        let chords = extension_chords(&extensions, &ShortcutsOff::default());
        assert_eq!(extension_taking(&chords, cmd_e()), Some(0));
        assert_eq!(chords[0].name, "open");
    }

    #[test]
    fn extension_taking_ignores_a_lock_modifier_on_the_chord_asked_about() {
        let extensions = [extension("aaa", true, &[("open", Some(cmd_e()))])];
        let chords = extension_chords(&extensions, &ShortcutsOff::default());
        // A struct literal, as a caller may build it: Cmd+E with Caps Lock held.
        let locked = KeyChord {
            modifiers: Modifiers::META | Modifiers::CAPS_LOCK,
            code: Code::KeyE,
        };
        assert_eq!(extension_taking(&chords, locked), Some(0));
    }

    #[test]
    fn route_key_sends_a_chord_to_the_entry_extension_taking_names() {
        let extensions = [
            extension("aaa", true, &[("open", Some(cmd_e()))]),
            extension("ccc", true, &[("other", Some(cmd_e()))]),
        ];
        let chords = extension_chords(&extensions, &ShortcutsOff::default());
        let r = route_key(
            false,
            true,
            false,
            Modifiers::META,
            Code::KeyE,
            &mac(),
            &chords,
        );
        assert_eq!(
            r,
            KeyRoute::Extension(extension_taking(&chords, cmd_e()).unwrap())
        );
    }
}
