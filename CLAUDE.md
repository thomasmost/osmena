# osmena

The shared shell of Paladin (Servo) and Nautilus (Chromium): the browser
model, the egui chrome, and the winit application, generic over an engine
trait. The browsers are separate repositories that depend on these crates by
git revision. `README.md` has the crate table and the engine contract.

_Last updated: 2026-12-25 (the error page: `EngineEvent::LoadFailed`, `Tab::failed`, `osmena_core::load_failure`, `chrome::draw_load_failure`; see the convention "A failed load is the chrome's page"; before that, 2026-12-24, update channels: `Channel`, `UpdateSource::developer_manifest_url`, `Brand::channel`, `Browser::update_channel`, `Command::SetUpdateChannel`, `Request::UpdateChannel`, `update.toml`; see the convention "Updates are the shell's; the model carries the status"; before that, 2026-12-22, a new tab opens right of the active one and a
reopened tab goes back to its place: `TabPlace`, `ClosedTab`; see the
convention "Folders are contiguous runs of tabs"; before that, the same
day, a tab opened for a download closes itself: `EngineEvent::TabWasDownload`, see the convention "Downloads are the engine's work"; before that, 2026-12-17, a completed site's icon is read on demand and the address bar leads with one: `chrome::site_icon`, `take_site_icon_misses`, `AddressLead`; before that, the same day, "New tab in folder" in a folder's menu, a folder's icon and palette, and an expanded folder's one body: `Command::NewTabInFolder`, `EngineAction::ShowLauncher`'s `folder`, `FolderIcon`, `Command::SetFolderIcon`, `Hugs`; see the convention "Folders are contiguous runs of tabs"; before that 2026-12-16, the completion ranks a site before a page, and a reload, a wake or a restored tab is no new visit: `suggest::completion`, `Tab::visited`; before that 2026-12-15, links for another application: `EngineEvent::ExternalLinkRequested`, `EngineAction::AskExternalLink` and `OpenExternal`, `Command::AnswerExternalLink`, `Tab::external`, `osmena_core::external`, the shell's `external_link.rs`; see the convention "A link for another application is the user's to open"; before that 2026-12-10, an engine's wake is served once a pass of the event loop: `pump_gate.rs`, `WinitWaker` keeps one wake queued; see the convention "An engine's wake is served once a pass" and the status section "the passkey dialog's freeze"; before that, the same day, a touchpad's pinch magnifies about the pointer where the engine can: `EngineInput::Pinch`, `EngineInfo::pinch_zoom`, `pinch::magnification`; see the status section "the pinch"; before that, the same day, a performance round on the branch
`render-perf`: a pointer move over a page draws no frame, the swap no
longer waits for the refresh and `repaint::FramePace` paces frames, the
session and the history are written by `saver.rs`'s thread,
`SuggestionCache`, `osmena_engine::glow`; see the status section of that
date; before that 2026-12-04, tab sleeping: `Settings::tab_sleep`,
`Command::SleepTab`, `EngineAction::AskSleep`, `TabHost::ask_sleep`,
`EngineEvent::SleepAnswer`, `Tab::slept`, `Tab::woke`, the shell's
`sleep.rs` timers, the "Memory saved" chip and the Tab sleep row, with
their sheets; with it a window that is covered or minimised draws nothing
(`visibility.rs`, `TabHost::set_covered`), textures of pages nobody looks
at are let go (`page::undrawn`, `drop_undrawn_textures`), the repaint tally
(`RepaintTally`, `RUST_LOG=osmena_shell::repaint=debug`) and the menu bar
built only on a change (`menu_watch.rs`); see the conventions "A tab sleeps
on the engine's word", "A window nobody can see draws nothing" and "A frame
has a reason" and the status section of that date;
before that 2026-12-03, diagnostics, released in Nautilus build 109, and from build 111 a release that a menu took is a line and no incident: the test plan `docs/test-plans/2026-12-02-diagnostics.md`; the hand checks not yet performed; `osmena_core::diagnostics` (the
facts, the findings, the journal and a report's text), `osmena_shell::diagnostics`
(the recorder, the run log, the watchdog, the exit watcher, the test hooks),
the Diagnostics panel (`CommandKind::Diagnostics`, `osmena-chrome/src/diagnostics.rs`),
the pointer holds and the capture's heal (`ChromeState::pointer_holds`,
`PointerCapture::reconcile`), the boundary round a profile's turn (`boundary.rs`,
`Guarded::turn`), and the page that stopped answering (`EngineEvent::TabUnresponsive`,
`ChromeState::unresponsive_bar`); before that 2026-12-01 (files dragged in from another application
reach the page: `file_drop.rs`, `EngineInput::FilesHovered`,
`FilesLeft`, `FilesDropped`; before that, the same day, the address bar completes like the Launch
Panel's field, `Suggest::completion` and `chrome/address_tests.rs`;
closing a tab closes the Launch Panel over its window; before that,
the same day, the hang on a click beside the bookmark
popover: nothing of egui's is called inside a closure handed to its
context, see the convention "A closure handed to egui's context" and
the status section of that date; a chip's drag on the bookmarks bar
lives by egui's hold; `chrome/bookmark_tests.rs`; before that
2026-11-29, a page gets a shortcut's key before the
browser, except for the reserved commands: `CommandKind::reserved`,
`EngineInfo::unhandled_keys`, `EngineEvent::KeyUnhandled`,
`routing::page_first`, `key_equivalents.rs`; see the convention "A page
comes before the browser" and the status section of that date; before
that, the same day, an extension's shortcut can be switched off:
`Settings::extension_shortcuts_off`, `Command::SetExtensionShortcut`,
the filter in `input::extension_chords`, the settings window's row and
its sheet; see the convention "Extensions are the engine's" and the
status section of that date; before that 2026-11-28, an editing command
from the macOS menu bar goes where a key would: `routing::edit_target`,
the convention "Menus are native"; before that 2026-11-27, tab
dragging: on macOS a press on the strip
is the chrome's and not the title bar's, `titlebar.rs`; a drag that
outlives a lost pointer, ends on Escape, detaches off the strip and
tears off into a window under the pointer; drops at the gap of another
window's strip; folders dragged by their chips, `Command::MoveFolder`;
a drag that scrolls a crowded strip; `MoveTabsToNewWindow` and
`MoveTabsToWindow` with new fields; see the convention "A drag of tabs
is one state" and the status section of that date; before that
2026-11-22, the chrome's glyphs and the profile avatars
are drawings: SVGs under `osmena-chrome/assets`, built into two fonts
by `tools/glyphs/build.py`, with `icons.rs`, the test-only `raster.rs`
and the sheets; see the convention "A glyph is a drawing" and the
status section of that date; before that 2026-11-19, every open
profile in one process, for an
engine that says it can: `Shell` over one `ProfileApp` per profile,
the single-instance handoff, `StartEngine` called per profile; see the
status section "2026-11-19, one process"; before that, the same day,
ten changes to the strip and the Launch
Panel, see the status section of that date: the "+" and a drag area
outside the scrolling tabs, tabs down to 40 points with the active one
at 64, the fade at a scrolled end, the recording mark, the field's
icon, asking on Shift twice, a typed address opened as typed, the
completion without query and fragment, the touchpad's pinch; before
that 2026-11-17, a page's request for the microphone or the
camera is asked about in a dialog of the system's; before that
2026-11-16, Alt codes on Windows: the shell's message
hook delivers the character winit drops; before that, 2026-11-08
night: the Launch Panel's field completes
an address ahead of the typist, with the dropdown's first row as what
Enter opens; earlier the chrome refresh: a per-profile accent
installed on the egui context by `theme::tint`, painted round toolbar
buttons, the filled address pill, softer popups, and the Launch Panel's
surface, entrance, magnifier field, per-row tile heights and shelf of
shortcut discs; earlier that day blocked sites: a per-profile list keyed by
registrable domain, the guard in `dispatch`, the engine hook contract,
the block page, the settings section; before that restored tabs warmed
one by one for their titles and favicons, tab titles centred by their
capitals; before that the weather tile follows this device, asking
the system for the location, with Fahrenheit and Celsius a row of their
own in the Launch Settings and the units following the system's locale
or, failing that, the country the tile is showing; before that the strip on the pixel grid,
icons fitted to their pixels, Chromium's order as tabs narrow, the
active tab open into the toolbar; earlier that day the Profiles menu shaped like Chromium's,
guest profiles and the Manage Profiles dialog; before that the default
browser on macOS: the status, the offer bar, the settings section, the
shell's Apple Event handlers for links and pages other apps hand over;
modifier keys carry their own modifier; the Dock keeps a bundle's icon;
osmena-xtask's macOS icon source; the Launch Panel, session restore,
downloads, page zoom, find in page, bookmarks, updates over the air))._

## Architecture

Cargo workspace (Rust 1.97.1 in `rust-toolchain.toml`, edition 2024), five
crates, dependencies pointing only downwards:

`osmena-core` (model, pure) ← `osmena-engine` (the `Engine`/`TabHost`/
`Surface` traits) and `osmena-chrome` (egui chrome, menus, routing) ←
`osmena-shell` (winit app, windows, the command line with its hidden
`--exit-after <seconds>` that quits through the normal path after
logging the open tabs, for smoke tests, `run`). `tools/osmena-xtask` is a
library the browsers' `xtask` binaries call for icon generation.

Inside `osmena-shell` the process and a profile are two things.
`shell.rs` is the process: `Shell` is winit's application handler and
owns the open profiles, the engine's start closure, the menu bar, the
updater and the single-instance lock (`instance.rs`). `app.rs` is one
open profile: `ProfileApp` owns that profile's `Browser`, its engine,
its browser windows and settings window, and everything written to its
directory. `load.rs` reads a profile off disk into a model, at start
and for each profile opened later. `Shell` holds each open profile as a
`boundary::Guarded<ProfileApp>` and reaches it only through `Guarded::turn`
(the convention "A profile's turn is a boundary").

Data flow: the chrome and the keymap emit `Command`s; `osmena_core::dispatch`
updates the model and returns `EngineAction`s, which the shell forwards to
the window's `TabHost` or handles itself. Engine callbacks become
`EngineEvent`s that `osmena_core::apply` folds into the model. Both
functions are pure and unit-tested; core ids never meet engine ids outside
an engine crate.

Diagnostics is split the same way. Its vocabulary (`Fact`, `Snapshot`,
`Incident`, `Finding`, the bounded `Journal`, a report's text) is pure in
`osmena_core::diagnostics`. The recorder, the run log, the watchdog, the
exit watcher and the test hooks are the shell's, in
`osmena-shell/src/diagnostics/`. The Diagnostics panel is
`osmena-chrome/src/diagnostics.rs`. An engine takes part through four
defaulted methods of `osmena-engine`: `Engine::diagnose` and
`TabHost::diagnose` (what it holds, as `Fact`s), `TabHost::reset_input` and
`TabHost::end_unresponsive`. A browser's `main` makes two calls:
`osmena_shell::diagnostics::watch_if_asked()` as its first line, ahead of any
engine preamble (a process the shell started with the hidden
`--diagnostics-watcher <run log>` ends there), and
`osmena_shell::diagnostics::install_logger(inner, shown)` in place of
installing its logger. The README's "How a browser uses it" has the code.

## Commands

- `cargo test --workspace --features osmena-engine/glutin`
- `cargo clippy --workspace --all-targets --features osmena-engine/glutin -- -D warnings`
- `cargo test --workspace --features osmena-engine/glutin,osmena-shell/test-hooks` and `cargo clippy --workspace --all-targets --features osmena-engine/glutin,osmena-shell/test-hooks -- -D warnings`: the same, with the shell's `test-hooks` feature added. It gates the scripted-run faults (`OSMENA_TEST_FAULT`, `diagnostics/faults.rs`), the sleep time in seconds (`OSMENA_TEST_TAB_SLEEP_SECS`, `sleep.rs`) and their tests, so run both before a commit that touches a hook.
- `cargo fmt --all` (CI runs `--check`).
- `python tools/glyphs/build.py` after a drawing under
  `crates/osmena-chrome/assets/{icons,avatars}` changed (needs
  `fonttools` and `skia-pathops`; `--preview <dir>` for a quick look).
- `cargo test -p osmena-chrome sheet -- --ignored` for pictures of the
  chrome in `target/sheets`, no window needed (it draws the Diagnostics
  panel too, `sheet_of_the_diagnostics_panel`, and the Memory saved
  chip, `sheet_of_the_memory_chip`);
  `cargo test -p osmena-shell sheet -- --ignored` for the settings
  window's Extensions section and its General section,
  `sheet_of_the_general_section`, and its Updates section,
  `sheet_of_the_updates_section`.

No engine is needed; the workspace builds in under a minute.

## Conventions

- **Nothing here imports an engine.** The engine crates live in the
  browsers' repositories and implement the traits in `osmena-engine`.
  Everything that crosses the boundary is a core type: `Command`,
  `EngineAction`, `EngineEvent`, `EngineInput`, `PagePaint`, and the
  diagnostics' `Fact`.
- **Branding is injected, never embedded.** A product string, path,
  icon, or a fresh profile's chrome colour comes from the `Brand` the
  binary passes in; an engine fact (name, version, data directory,
  what it supports, wheel distance) comes from `EngineInfo`. Neither
  is a global: functions that need one take a reference. Grep for
  "Paladin", "Nautilus", "Servo", "Chromium" before committing; only
  the README and this file may name them.
- **The look is `osmena_chrome::theme`.** The typeface (Inter, bundled
  under `assets/fonts` with its licence), the text sizes, the widget
  rounding (`CORNER`, which the tabs share), the input padding
  (`INPUT_MARGIN`) and the pill fields (`pill_fields`) are set there
  once per egui context (`install`, called by both windows), and the
  profile's colour is laid over them by `theme::tint`, which both
  windows call every frame (it costs a lookup until the colour
  changes): the accent (`Palette::accent`, the swatch family's deep
  shade in light mode and its pastel in dark) becomes the selection
  stroke, so every focused field rings in it, the selection fill, the
  link colour, and the popup surface and hairline, for both the light
  and the dark style. A new
  field takes `INPUT_MARGIN` (the address bar its own `ADDRESS_MARGIN`)
  and, when it is a pill the user types into, `background_color(
  palette.field_at(focused))`, so it is filled at rest and lit with the
  ring while focused; a new colour goes through `Palette`, which
  picks dark or light text by the swatch's luminance and derives the
  surface, card, field and hover shades (a contrast test holds every
  swatch in both modes at AA). A toolbar button is a glyph of the
  icon font in a disc that fills only under the pointer
  (`icon_button_rect`, `nav_button`; on a popup's surface
  `popup_glyph_button`), never a character in a button frame. A new
  swatch joins a hue of `ChromeColor::FAMILIES` (pastel, middle, deep;
  a test checks they darken in that order).
- **A glyph is a drawing, not code.** The chrome's glyphs
  (`icons::Icon`, family `theme::ICONS`) and the profile avatars
  (`osmena_core::Avatar`, family `theme::AVATARS`) are SVGs under
  `osmena-chrome/assets/icons` and `assets/avatars`, one per variant,
  named after it in kebab-case, which `tools/glyphs/build.py` builds
  into `OsmenaIcons.ttf` and `OsmenaAvatars.ttf`; the code points are
  read from `Icon::code` and `Avatar::glyph`, so those lines are the
  one place that says them. Both fonts are loaded with hinting off
  (`theme::drawings`): the outlines are on the pixel grid by hand. A
  drawing is on a 16-unit grid. An icon is painted with
  `icons::paint` (or `icons::shape`, for a list of shapes) at
  `icons::SIZE`, where a unit is a pixel at one pixel per point, its
  box rounded onto the pixel grid; so a line meant to be sharp has its
  centre on a half unit (8.5, not 8), which puts a glyph with a line
  through its middle half a pixel right of and under the centre of an
  even box. That is deliberate; a drawing with no such line (the two
  crosses) sits on 8. The set's weight is 1.5 with round ends (1.25
  for the small cross and the globe). An avatar is painted at
  `AVATAR_GLYPH` times its disc's radius, on a disc centred on the
  pixel grid: a solid silhouette with nothing finer than a pixel at
  the toolbar's size, inside nine of the disc's ten units (a test
  renders every one and fails at the rim); the emoji faces are their
  features only, the disc being the face. The whale is Noto Emoji's
  old one, the avatar before the palettes, which makes that font OFL.
  Look before believing: `cargo test -p osmena-chrome sheet --
  --ignored` renders the real chrome through `raster.rs` (egui's own
  tessellation filled in software, test-only) into `target/sheets`,
  and the tests in `icons.rs` hold a few glyphs to their pixels
  (Reload is an open arc, the puzzle piece and the star are hollow, a
  middle line is one row). What moves (the throbber, the downloads'
  ring, the recording mark) and what follows the system (the window
  controls), and the weather tile's two-tone pictures, are still
  painted in code.
- **Every user action is a `Command`.** New chrome controls and shortcuts
  add a `Command` (and a `CommandKind` if it needs a hotkey), never a
  direct engine call. A new `CommandKind` needs a `name` (stable: it is
  the key in `keymap.toml`), a `label`, a place in `CommandKind::ALL`
  (the editor's row order), and a default chord on both platforms (a test
  checks); the editor and the keymap file pick it up from there.
- **The keymap file is an overlay.** `Keymap::parse` lays `keymap.toml`
  over the platform defaults: an action named in the file gets exactly
  the chords listed, an action left out keeps its default. The editor
  always writes every action, so a saved file is complete.
- **Extensions are the engine's; the model only lists them.** An engine
  that runs extensions sets `EngineInfo::extensions` (the store's name,
  URL, and how to read an item id off a store page) and implements
  `Engine::{install_extension, set_extension_enabled,
  uninstall_extension}` and `TabHost::{open_extension_action,
  close_extension_popups}`; it reports the list, after every change,
  with `EngineEvent::ExtensionsChanged`. The chrome draws the puzzle menu
  and the pinned actions only when `extensions` is `Some`; pinned ids
  live in `Settings::pinned_extensions`, kept even for an extension that
  is gone. An engine without extensions (`None`) needs none of this.
  A shortcut is the extension's suggestion (`Extension::commands[i]
  .chord`) and the shell's to honour: the keymap first, then the
  commands in the list's order, the first that can fire winning a
  chord. The user can switch one off: `Settings::
  extension_shortcuts_off` (`ShortcutsOff`, by extension id and
  command name, never by the keys, and kept for an extension that is
  gone, like the pins), changed only by `Command::
  SetExtensionShortcut`. The switch acts in exactly one place,
  `input::extension_chords`, which leaves a switched-off shortcut out
  of what the key routing is given (`route_key_with_panel`, which
  `route_key` is with the panel shut); so the key goes to the page as if
  nothing had been suggested, the next command that declares the chord
  gets it, and nothing else (the toolbar action's click,
  `Command::ExtensionCommand`, the engine) knows of the switch. Do
  not teach `route_key_with_panel` or `dispatch` about it. The settings window's
  row asks `shortcut_verdict` (keymap first, then `Off`) and the same
  chord list; its helpers (`shortcut_row`, `shortcut_switch`,
  `switch_hover`, `switch_command`) are pure and tested, and
  `sheet_of_the_extensions_section` draws the section for the eye. A
  row reads keys first ("Shift+Cmd+L: Lock the vault"): it is cut at
  the column's width from its end, and the keys must never be what is
  cut. The
  engine is not told: an extension's own `chrome.commands.getAll`
  still reports the suggested shortcut, and telling it would be a new
  defaulted `Engine` method.
- **Bookmarks are the model's; the star, the bar and the menus are
  views of it.** `Bookmarks` (`bookmarks.rs`) is flat groups of pages;
  the group named `Bookmarks::BAR` is what the bar shows, and
  `Settings::last_bookmark_group` is where the star puts the next page.
  Every edit is a `Command` through `dispatch` (`ToggleBookmark` adds
  then asks `Prompt::Bookmark`; `EditBookmark` is the popover's answer),
  which answers `EngineAction::SaveBookmarks`; the shell reloads shared
  bookmarks before any command for which `Command::changes_bookmarks`
  is true. Import and export are `bookmarks_html` (pure, tested); the
  shell only shows the file dialog (`EngineAction::PickFile`, `rfd`)
  and writes the file (`EngineAction::ExportBookmarks`). Suggestions
  come from `suggest::suggestions`, never from `History::matches`
  directly, so bookmarks and history rank together; a field that draws
  them every frame asks a `SuggestionCache`, which works them out again
  only when the query, `History::stamp` or `Bookmarks::fingerprint`
  changed (a new way to change the history calls `History::changed`). Site favicons are
  the shell's (`favicons.rs`, `Profile::favicons_dir`), handed to the
  chrome as `ChromeContext::site_icons` by host (`Bookmarks::site_key`).
  A chip's drag along the bar is `ChromeState::bar_drag`, and like a
  drag of tabs it is on only while egui holds the chip
  (`bar_chip_id`): only the chip's own release is a drop, and a hold
  that ended any other way (Escape, the window losing the keyboard,
  the bar hidden) moves nothing. The popover and the chips are driven
  in `chrome/bookmark_tests.rs`, with the rig of `drag_tests.rs`:
  every way out of the popover (Done, Remove, Enter, Escape, a press
  outside, the star, a row of the group list) has a test there, and a
  new one needs one.
- **The session is the shell's file; restoring is the model's.**
  `Session::capture` reads the model plus each window's geometry; the
  shell writes it on a timer after any command, URL or title change,
  move or resize, and at exit (`save_session`), and reads it in `run`.
  `command::restore_session` rebuilds the windows: `open_window` for
  each with its active tab, the other tabs pushed as `Tab::deferred`
  (no engine tab yet), folders by their place in the window's list
  (`SessionTab::folder_index`, so two folders of one name stay apart;
  a file that names only a folder's name is read by name, as older
  builds wrote it), every folder gathered, and a `PlaceWindow` action
  ahead of the `OpenWindow`, which the shell turns into window
  attributes (`pending_geometry`, dropped off-monitor). The active tab
  is never deferred: `show_tab` creates a deferred tab the moment it is
  activated (also when the active tab closes and it is next), and
  `close_tab`/`close_window` ask the engine nothing for one. A crash is
  a `running.pid` that names no live process at start; the session is
  then `Browser::crashed_session` and the chrome offers it.
- **A tab sleeps on the engine's word, and a slept tab is a deferred
  tab.** The shell keeps the clock (`osmena-shell/src/sleep.rs`:
  `SleepTimers`, a "hidden since" time for every live tab that is not
  its window's active tab, `hidden_live_tabs`, ticked by
  `ProfileApp::tick_sleeps` in `about_to_wait` before `sync_strip`, as
  the warms are) and sends `Command::SleepTab` when
  `Settings::tab_sleep` has passed; it calls `dispatch` itself, as
  `tick_warms` does, so a tick neither journals a command nor marks the
  session (the shell marks it when a tab does sleep). The model decides:
  `sleep_tab` refuses, with no action, everything while the setting is
  Off and the tab on show (`is_shown`), and `may_sleep` is the list of
  the rest: a tab already asking, a deferred, warming, crashed, blocked
  or unresponsive one, one that captures, one with its own side panel, a
  page that is not `http`/`https`. Otherwise it sets `Tab::asking_sleep`
  and answers `EngineAction::AskSleep`, which the shell forwards to the
  defaulted `TabHost::ask_sleep` (the default does nothing, so such a
  tab asks once and never sleeps). The engine answers each ask at most
  once, with `EngineEvent::SleepAnswer`; `sleep_answer` clears
  `asking_sleep` whatever the answer (a second answer finds it clear and
  changes nothing) and puts the tab to sleep only on `May`, only while
  it was still asking, still behind another and still passes
  `may_sleep`, by making it what a restored tab is (`deferred`, no
  engine tab, idle, no Back or Forward) with `Tab::slept` set, and
  answers `EngineAction::CloseTab`. Being shown (`show_tab`) and
  navigating (`UrlChanged`) end an ask in flight. Waking is `show_tab`'s
  existing path for a deferred tab; nothing else knows a slept tab from
  a restored one except the chip, the run log's line and `warm_tab`,
  which declines it. `slept` is not in the session. The mark is cleared
  when the tab is next put behind another (`put_behind`, called at the
  three places a tab stops being the active one: `activate_tab`,
  `new_tab` and a page's `NewTabRequested` in front) or changes address
  after its waking load has completed (`Tab::woke`, set by that load's
  `Complete`: the wake's own load reports address changes too). An
  engine's `close_tab` must report no `TabClosed`; `apply` ignores one
  that names a deferred tab that is not warming, so an echo cannot take
  a slept tab out of the strip. A tab that was refused, by the model or
  the engine, is asked about again a full timeout later; a changed
  setting counts from the change (`SleepTimers::rearm`, from
  `settings_changed`), and Off clears the timers. The reasons
  (`SleepRefusal`) are for the run log (`sleep_line`: "was put to
  sleep", "may sleep, but is in use again", "stays awake: …") and the
  tests; the model treats them alike. An extension's `tabs.discard` is
  `ExtensionRequest::DiscardTab`, the same `sleep_tab`, answered before
  the engine's verdict. With `test-hooks`, `OSMENA_TEST_TAB_SLEEP_SECS`
  makes the time seconds, from 1 to 86400 (`scripted_time`; `hook_line`
  says in one line what became of the value), and Off stays Off. Tests:
  `command.rs` (the refusals, the answer, the wake, the mark, the echo),
  the shell's `sleep.rs` (the timers, the hook) and `app.rs`
  (`sleep_line`), `chrome/sleep_tests.rs` (the chip and its popup).
- **A window nobody can see draws nothing.** `visibility.rs`'s
  `Visibility` is fed `WindowEvent::Occluded`, `Resized` (a size of
  nothing is a minimised window where the system says it that way) and
  `Focused(true)` (a window with the keyboard is on screen, whatever was
  said before), and answers a `Turn`: `Covered`, `Uncovered` or `Same`.
  `BrowserWindow::turn_visibility` carries a turn out:
  `TabHost::set_covered` for the model's active tab, read at the turn,
  and `hide`/`show` for the side panel drawn last, with a journal line
  ("covered: drawing stopped", "uncovered: drawing again") and, at the
  uncover, a frame (`redraw_for("uncovered")`). While covered,
  `RedrawRequested` returns at once, `redraw_deadline` is `None`, and
  `EngineAction::Show` does not reach the engine (`shown_on_switch`; the
  uncover shows whichever tab is active by then). So visibility has two
  owners, `dispatch` for a tab switch and the window for its own cover;
  a new place that shows a view asks `BrowserWindow::covered` first. A
  window that draws no frame runs nothing that lives in `frame`: what
  must happen on a schedule goes in `beat` (the release of textures
  does, `drop_undrawn_textures`). A covered window's active tab is still
  its active tab: its texture is kept (`on_show_at_the_beat` counts it
  as drawn), and an engine keeps its frame, so the window comes back
  with its page (the owner's decision, 2026-12-04). winit reports no
  occlusion on Windows, where only a minimised window is covered. Tests:
  `visibility.rs`, `page.rs` (`undrawn`, `on_show_at_the_beat`),
  `shown_on_switch` in `app.rs`.
- **A frame has a reason, and the run log can say it.**
  `repaint::RepaintTally` counts, per window and per beat, how many
  frames were drawn and what asked for each: egui's own causes
  (`Context::repaint_causes`, by file and line) and the reasons the
  shell gives when it asks (`BrowserWindow::redraw_for`, today the
  engine's events by kind and the uncover); a plain `request_redraw`
  names no reason, so a frame that it alone asked for counts as "no
  cause named". It counts only while the browser's logger shows the
  target `osmena_shell::repaint` at debug (`TALLY_TARGET`; the recorder
  takes it only then, `logger::on_request`), and a beat with no frame
  writes no line, so an idle window is silent. A new redraw that can
  recur without input goes through `redraw_for` with a name; a new
  animation in the chrome asks for repaints only while what it animates
  is on show (the strip's spinner turns for the active tab alone,
  `chrome/repaint_tests.rs`), and a page painted behind another tab asks
  for no frame (`worth_a_frame`). The macOS menu bar's entries are built
  when `ProfileApp::menu_revision` moved, the profile in front changed,
  or a beat passed (`menu_watch.rs`, `Shell::sync_menu_bar`): a new
  input of `menus::menu_bar` needs `menu_moved()` where it changes, and
  the beat is what covers one that was missed.
- **Downloads are the engine's work and the model's list.** The engine
  saves the file where `Engine::configure_downloads` said (the shell
  resolves `Settings::downloads` to a `DownloadPolicy` at engine start
  and on every settings change) and reports every change as
  `EngineEvent::DownloadUpdated` under its own id; `apply` upserts
  `Browser::downloads` by that id and asks `SaveDownloads` only when a
  state changes (progress is not worth a write). Commands name the
  model's `DownloadId`; `dispatch` maps them to the engine's id
  (`engine_download`) and only while the state fits. Opening and
  revealing files is the shell's (`open_path`, `reveal_path`), as is
  the folder dialog. `quit_guard` in `dispatch` turns Quit, the last
  window's close and the last tab's close into `Prompt::QuitWithDownloads`
  while anything is going; `ForceQuit` is the answer. On exit the shell
  marks what was going as interrupted and writes the list. A download
  belongs to no tab: closing the one it started from does not end it
  (`TabHost::close_tab`), and a tab a page opened for what turned out to
  be a download is closed by `EngineEvent::TabWasDownload`, which goes
  back to its opener and leaves the only tab of the last window alone.
- **Zoom is per site, kept by the model, applied by the engine.**
  `Tab::zoom` is the level; `set_zoom` in `command.rs` changes every
  tab on the host at once and records the site in `Browser::zoom`
  (`SiteZoom`; the default, `Settings::page_zoom`, is recorded as no
  entry) and `apply` gives a tab its site's level when its URL changes,
  so an engine only ever receives `EngineAction::SetZoom` and never
  remembers anything itself (Chromium keeps its own per-host zoom, which
  agrees because the model re-applies after every navigation). The
  chord table has two chords per zoom kind (the row and the numpad);
  the shell turns `Ctrl`+wheel over the page into `ZoomIn`/`ZoomOut`
  a notch at a time, and a touchpad's pinch the same way (`pinch.rs`:
  on Windows the wheel message's own Ctrl flag, noted by the message
  hook because winit does not pass it on; on macOS winit's
  `PinchGesture`, a step per `PINCH_STEP`), unless the engine can
  magnify a page about a point (`EngineInfo::pinch_zoom`): then the
  macOS gesture is the engine's, sent as `EngineInput::Pinch` with the
  pointer's place and half the system's magnification
  (`pinch::magnification`, `PINCH_GAIN`), and is no part of the model's
  zoom: not per site, not kept, not in the chip. The Windows wheel with
  Ctrl still steps the model's zoom on every engine. The settings window's default goes through
  `command::apply_default_zoom`.
- **Blocked sites are the model's list; the engine refuses, the chrome
  reminds.** `Browser::blocked` (`BlockedSites`, `blocked.toml`) is a
  set of registrable domains: `BlockedSites::site_for` reduces a URL
  through the `psl` crate (an IP or a single label stays whole, a bare
  public suffix and a host-less URL are no site) and `blocks` names the
  site a URL falls under. Every navigation the user starts goes through
  one guard in `command.rs` (`block_for`, `tab_at`, `wake_mark`: the
  `Navigate` arm, `new_tab`, `new_background_tab`, `open_window`,
  `show_tab`, `restore_session`; `warm_tab` declines a blocked tab): a
  blocked destination keeps `Tab::url`, sets `Tab::blocked`
  (`BlockedPage`, the site and which of `BLOCKED_LINES` it shows) and
  loads `about:blank` behind the chrome's page (`chrome::draw_blocked_page`,
  painted by `BrowserWindow::frame` like the crash panel, with
  `content_is_egui` keeping input in the chrome; while an open prompt is
  up, egui takes every key (`ChromeState::takes_every_key`, which is how
  Escape reaches a buttons-only prompt; the downloads popover, the
  Launch Panel and a drag of tabs count too), and page-bound key presses are dropped while
  the chrome owns the content area). What the model never
  sees, links, scripts and redirects, the engine's before-navigate hook
  cancels before any request and reports as
  `EngineEvent::NavigationBlocked`; `apply` sets the same state and
  pushes `about:blank`. `UrlChanged` ignores `about:blank` while a tab
  is blocked, re-blocks a blocked URL that reached the engine without a
  hook (`ReplaceWithBlank`), and clears the block otherwise; a block
  page is no visit. `BlockSites` marks every tab on the sites (a live
  tab's entry is replaced through `TabHost::replace_with_blank`, a
  deferred one wakes on the page), saves the file and hands the list to
  `Engine::configure_blocked_sites`, which the shell also calls at start.
  `UnblockSite`, issued only by the settings window, saves the file and
  hands the new list to the engine before it sends the tabs back, so the
  engine's hook never judges those navigations by the old list; each
  tab blocked on the site then navigates back to its own page. Both
  `configure_blocked_sites` and `TabHost::replace_with_blank` are
  defaulted. The line is picked
  by `pick_line` from `line_seed()`, never in the chrome, so it holds
  between frames; `Reload` re-rolls it.
- **A failed load is the chrome's page.** An engine never navigates to an
  error page of its own (its address would stand in the address bar and
  the session); it reports `EngineEvent::LoadFailed` with a `LoadFailure`
  (`load_failure.rs`: the address, a `LoadFailureKind`, the engine's name
  for the error, and the words for them). `Tab::fail` keeps the address,
  names the tab after the host, and sets `Tab::failed`, which
  `BrowserWindow::frame` paints with `chrome::draw_load_failure`, under a
  crash panel or a block page and with `content_is_egui`. Only a page that
  arrives ends it (`UrlChanged`, which the engine must send also for the
  same address), or the engine's tab going (a sleep, the end of a warm):
  never clear it on `Loading`, `Reload` or `Navigate`, since an engine may
  retry by itself and report nothing but its loading. While it is set,
  titles and favicons are ignored and `Complete` is no visit. A search is
  offered for `NameNotFound` only and sent only on the click. Tests:
  `load_failure.rs`, `event.rs` (`an_error_page_lasts_until_a_page_arrives`
  and beside it), `chrome.rs`; pictures: `sheet_of_the_error_page`.
- **The find bar is the window's state; the engine does the finding.**
  `Window::find` (`FindState`) is open or not; the chrome draws the bar
  from it and edits a copy of the text, sending `Command::FindText` as
  it changes. `dispatch` turns the commands into `EngineAction::Find`
  and `StopFinding` for the active tab and moves the search when the
  active tab changes (`find_follows_switch`); `apply` folds
  `EngineEvent::FindResult` into the state for the active tab only,
  letting interim counts only grow. An engine says whether it can with
  `EngineInfo::find`; the shell drops the find commands otherwise and
  the menus disable the entries, so a chord on such an engine does
  nothing.
- **A question to the user is a `Prompt`.** A menu entry that needs
  input (a folder or group name) issues a `Command::Prompt…`, `dispatch`
  answers with `EngineAction::ShowPrompt` carrying what the question
  needs (the suggested name, the existing choices), the window hands it
  to `ChromeState::open_prompt`, and the chrome draws it over the page;
  the answer is an ordinary `Command`. Nothing in the chrome decides what
  to ask.
- **A page's request for a device is asked in the system's dialog.**
  `getUserMedia` reaches the model as
  `EngineEvent::MediaAccessRequested` with a `MediaRequest` (the
  engine's id for it, the origin, microphone and camera); the engine
  holds the page's call open. `apply` decides without a question where
  it can (allowed already in `Browser::media_grants`, which lives for
  the run and is never written; refused for a warming tab) and
  otherwise answers `EngineAction::AskMediaAccess`, which the shell
  turns into `media_prompt::ask`: `rfd`'s message dialog on the tab's
  window (an `NSAlert` sheet with Allow and Block on macOS; Yes and No
  elsewhere, since custom buttons on Windows need a manifest) and then
  `Command::AnswerMediaAccess`, whose `dispatch` records an allowed
  origin and emits `EngineAction::AnswerMediaAccess` for
  `TabHost::answer_media_access`. This is the one question that is not
  a `Prompt`, by the owner's choice (2026-11-17), and it has a second
  reason: the dialog is modal, so the answer is given before the
  window's change of focus reaches the engine, and Chromium drops a
  request left pending across a loss of focus (Nautilus's C10). Like a
  native menu it blocks the event loop while it is up. The words are
  `MediaRequest::question`, tested in core; nothing in a test shows
  the dialog.
- **A link for another application is the user's to open.** An engine
  refuses a navigation to a scheme it does not show and reports
  `EngineEvent::ExternalLinkRequested`. `apply` (`external_link` in
  `event.rs`) drops it for a warming tab or a web scheme
  (`external::is_external`), opens it at once where `Tab::external` says
  the scheme was allowed for the tab's address, drops it where it was
  refused or is being asked, and otherwise sets `Asking` and answers
  `EngineAction::AskExternalLink`. The shell (`external_link.rs`) asks the
  system which application opens the link (`Handler`: on macOS its
  bundle's name, or none, which refuses with no dialog; elsewhere
  unknown), asks in `rfd`'s dialog as the microphone question does, and
  runs `Command::AnswerExternalLink`; `dispatch` records the answer only
  while the question is still `Asking` and answers
  `EngineAction::OpenExternal`, which the shell hands to the system.
  `UrlChanged` to another address clears `Tab::external`. Nothing records
  more of such a link than its scheme: its query is the page's (a
  meeting's password). Tests: `external.rs`, the link tests of `event.rs`,
  `external_link::tests`.
- **The strip keeps three things out of the tabs' reach.** The tabs
  scroll in what `tabs_room` leaves: the "+" stands outside the scroll
  area, straight after it, and on a frameless window at least
  `GRAB_MIN_WIDTH` right of the "+" is the drag area (the grip of dots
  at its left end is `grip_rect`/`grip_dots`), on every platform. A
  new control on the strip takes its room in `tabs_room`, never from
  inside the scroll area. An end of the row with tabs scrolled out of
  sight is veiled by `strip_fade` (the strip's own colour curve, so it
  must follow `gradient_mesh` if that changes), painted after the
  panel because it needs the strip's rect, like the background.
- **Tabs are not all one width.** `tab_min_width` is a tab's least
  (40 points; 64 for the active tab, so its close control always
  shows; 13 more while it records) and `tab_share` what the others
  get around the tabs held at their least, chips taken out of the room
  first. `strip_row` lays the slots out at those widths and draws each
  tab at a width animated under `("strip-width", id)` over
  `STRIP_SLIDE_SECS`, the same time the offsets slide in: both are
  linear, so a growing tab's edge and its neighbour's stay together.
  Change one duration and you change both. Nothing may assume a
  common tab width again (the drag code sums the dragged tabs' own).
- **A tab says what its page is doing with the devices.**
  `Tab::capture` (`MediaCapture`) is what the engine last reported
  with `EngineEvent::MediaCaptureChanged`; `tab_layout` puts the
  recording mark ahead of the icon and never leaves it out, and a
  collapsed folder's chip carries it for the tabs it hides. The fade
  is `recording_alpha`, a function of time alone, so every mark in
  every window fades together; it asks for repaints only while a mark
  is on screen.
- **The strip's row is laid out by hand.** `strip_row` measures every
  tab and chip (`Slot`), places each at an animated offset
  (`Context::animate_value_with_time` keyed by the tab or folder id, so
  a tab slides to its place after any reorder), and draws what is being
  dragged (`ChromeState::tab_drag`) last, riding with the pointer, with
  a gap opened at the index `Command::MoveTabs` would get (the next
  bullet has the drag). A tab's widget id is `("tab", id)` and a chip's
  `("chip", folder)` every frame, which is what lets egui keep the drag
  while they move. Everything in
  the strip sits on the pixel grid: a slot's rect is rounded to
  pixels before it is drawn, the strip's edge is one pixel row
  (`strip_edge_y`), the active tab's body (`active_tab_body`) opens
  into the toolbar and every other tab (`inactive_tab_body`) stops
  a pixel above the edge. An icon is never drawn at its model size:
  `favicon::fit` resamples it to the pixels its slot covers, cached
  per size in `CachedFavicon` through `icon_texture`, and
  `favicon::snap` gives the box to draw it in. A tab's parts are
  placed by `tab_layout` (Chromium's order as a tab narrows), a
  pure function with tests. A label in the strip is centred by
  `text_top_centered`, never by `galley.size().y / 2.0`: a galley's
  box has room over the capitals and none under the baseline, so the
  box centres the text about two pixels low beside a favicon. The band
  that is centred instead runs from the top of a capital to the foot
  of a descender, measured from `TEXT_BAND` rather than from the
  label, so titles without descenders keep the same height as the
  rest.
- **A drag of tabs is one state, `ChromeState::tab_drag`, and egui's
  hold decides whether it is on.** `TabDrag` names the tabs, the
  folder when a chip is dragged (`folder`), what was pressed (`Held`,
  whose widget egui is dragging), the hold as a share of the pressed
  slot's width (`grab`, measured from `press_origin`: widths change
  under the pointer, the active tab's above all), the pointer as last
  seen, the gap (`index`) and whether the drag is `detached`. The
  drag lives while `Context::is_being_dragged(drag.source())`: never
  judge it by whether a pointer position arrived this frame, because
  the system reports the pointer leaving the window apart from its
  moves and a frame without one is ordinary. So the dragged widgets
  must be drawn every frame of the drag, wherever they are: in the
  row at the pointer's x while attached; in a `Tooltip`-order child
  `Ui` cut to the whole window while detached, which is Chromium's
  rule of more than `TAB_HEIGHT` above or below the row (or out of
  the window), with the row's gap closed. Escape is read at the top
  of `strip_row`, before any tab is drawn, since egui drops its own
  drag on the same key and a tab would take that for a drop;
  `takes_every_key` counts a drag so the shell sends the key.
  `ChromeState::cancel_drag` ends a drag with no drop and ends egui's
  hold with it, for the cases where no release comes: Escape, the
  window losing the keyboard (`BrowserWindow`'s `Focused(false)`), and
  full screen (no strip is drawn). A drag must never outlive its hold
  in egui, or the next click is taken for the drop. The
  release is `drop_drag`, the one place a drag ends in a command:
  `MoveTabs` or `MoveFolder` in the row, a `TabDrop` when detached
  (with `origin`, where a new window's corner goes for the tabs to
  stay under the pointer, and `folder`). The shell turns a `TabDrop`
  into a command with three pure functions in `tab_drop.rs`:
  `drop_destination` (over the windows the pointer is over, the source
  among them: the front one takes the tabs if it is another window;
  when the source is in front, the drop is a new window, or nothing
  when the tabs are all the source has), `frontmost` (of overlapping
  windows, the one that last had the keyboard: winit tells no stacking
  order) and
  `torn_off_place` (the `WindowGeometry` for `PlaceWindow`). A drop
  on another window asks that window's `ChromeState::strip_drop_index`
  for the gap, from `StripPlaces`, which `strip_row` records every
  frame. A dragged folder may land only where
  `Slot::stands_between_folders` (and `move_folder` snaps to a
  folder's nearer end for whoever sends another index). Near an end
  of a row with tabs out of sight, `drag_scroll` scrolls it. A tab
  that changes window is still recreated at its URL
  (`place_moved_tabs`): keeping the page needs new `osmena-engine`
  methods. The tests are `chrome/drag_tests.rs`: the real
  `chrome::draw`, frame by frame, with pointer events and every
  command through `dispatch`; add to it for any change here, since
  nothing else moves a pointer over the strip (`bookmark_tests.rs`
  borrows its `Rig` for the popover and the bookmarks bar).
- **Folders are contiguous runs of tabs.** `Tab::folder` names the
  folder; `Window::gather_folder` keeps a folder's tabs together where
  its first tab is, `prune_folders` drops a folder whose last tab went
  (every tab removal calls it), and `strip_items` is the strip as drawn.
  A new tab's place is `new_tab`'s `TabPlace`: right of the active tab
  and in its folder (`Window::insert_tab_after_active`; after a
  collapsed folder, outside it, where the tab can be seen), at the end
  for an extension's tab and for tabs moved between windows, and for a
  reopened tab where it was (`Window::insert_tab_back`). A closed tab's
  place (`ClosedTab`) is counted as if the tabs closed with it before it
  had gone already, so reopening, last first, undoes the closing; the
  session keeps the places beside the URLs (`Session::closed_places`),
  since older builds read `closed_tabs` as URLs only. The folder menu's
  "New tab in folder" is apart: `Command::NewTabInFolder` asks the Launch Panel
  with the folder named (`EngineAction::ShowLauncher`'s `folder`,
  `ChromeState::open_launcher_for`), the panel wraps what it opens in
  the same command (`launch::for_folder`), and `new_tab_in_folder`
  opens the tab as usual, then puts it at the folder's end and expands
  the folder; with the folder gone by then it is any new tab.
  A folder has an icon (`Folder::icon`, `FolderIcon` in core, kept in
  the session): the dialog that names a folder (`Prompt::MoveToFolder`,
  `Prompt::RenameFolder`) draws `FolderIcon::ALL` as a palette
  (`folder_icon_palette`, a cell's id `folder_icon_id`), a new folder
  gets the pick in `FolderTarget::New`, a renamed one through
  `Command::SetFolderIcon`. A new icon is a `FolderIcon` variant with a
  label, a place in `ALL`, an `Icon` with a drawing, and a line in
  `icons::folder_icon`. The chip leads with it. An expanded folder is
  one body: the chip draws none of its own, and `Hugs` gathers the
  chip's rect with its tabs' as `strip_row` places them and paints one
  tab-shaped body under them all (`hug_rect`: a pixel over the tabs and
  a pixel past the last), for the folder riding in a drag too. Tests:
  `chrome/folder_tests.rs`; pictures: `sheet_of_a_folder`,
  `sheet_of_the_folder_dialog`.
- **The page's context menu is the engine's report and the chrome's
  menu.** An engine never shows its own: it reports what is under the
  pointer as `EngineEvent::ContextMenuRequested` with a `PageContext`
  (as much as it knows: link, media, selection, editable state,
  misspelling), the window shows `menus::page_menu` from it (shaped like
  Chromium's, with the entries `EngineInfo::page_tools` allows), and the
  choice is a `Command`: what the model can do itself (open a link in a
  tab or window, copy an address, search) stays in the model, what only
  the engine can do (copy, paste, save, print, inspect, …) is a
  `Command::Page` with a `PageCommand`, which reaches
  `TabHost::page_command`; `ContextMenuClosed` follows either way so the
  engine lets go of what it held. The point is the engine's to remember.
- **Address-bar text is a URL or a search.** `location_input_to_url`
  decides; what is not a URL is `Command::Search`, and `dispatch`
  resolves it with `Settings::search` (`url_for`), the one place that
  knows the provider. Nothing else builds a search URL.
- **A new tab asks for its address first: the Launch Panel.**
  `Command::NewTab` without a URL is `EngineAction::ShowLauncher`,
  never a tab; the chrome's panel (`osmena-chrome/src/launch.rs`,
  `ChromeState::open_launcher`) answers with `NewTab { url: Some(..) }`,
  `SearchInNewTab` or `AskInNewTab`, or with nothing. The field
  completes ahead of the typist: `osmena_core::completion` (pure,
  tested; the site with the most visits over all its pages, then the
  page's own visits, the shorter address, recency, and the site's
  front page in place of a best page that holds fewer than half the
  site's visits; matched against the address without scheme and `www.`
  unless those were typed) gives `Launcher::completion`, whose text
  stands in the field with the rest selected (`select_range`) so the
  next character
  replaces it; `address_field` works it out again only on a change
  that is not a deletion (Backspace, Delete, a cut leave the typing
  alone), and never once the typing holds a space. `Head` is what the
  field stands for (the completed page, the typed address, or a
  search) and is both the dropdown's first row and what Enter opens
  while no match is picked; keep the two the same by construction, not
  by two branches. Three rules bound the completion: it is a page,
  never a state of one (`page_of` drops the query and the fragment,
  and addresses that differ only there are one page with their visits
  together); a typing that is an address already (the chrome passes
  `location_input_to_url(..).is_some()` as `typed_is_address`) is
  never carried deeper, only finished within its host or matched
  exactly (`stays_on_address`); and nothing completes while the field
  is asking. Asking is `Launcher::asking`, turned on and off by Shift
  tapped twice (`DoubleShift`, fed `shift_input` once a frame, pure
  and tested): the head is then `Head::Ask` for
  `LaunchSettings::preferred_ask` (the `ask_with` setting, else the
  first question tile, else Claude's) and Enter is `AskInNewTab`. The
  icon at the field's left end is `FieldIcon::of` what Enter opens;
  add a `Head` and it needs an icon there. Site icons are cached per
  host and size (`site_icon_texture`), since one frame draws a site
  at up to three sizes. The `new_tab_url`
  setting is what a new *window* opens on. The tiles under the field
  are `osmena_core::launch`: `WidgetKind` names them, `Settings::launch`
  (`LaunchSettings`) holds the order and what they need, and
  `Browser::launch` (`LaunchData`) holds what the shell fetched, as
  `Fetched<T>` (`Empty`, `Loading`, `Ready { at }`, `Failed`). The
  mosaic's `layout` is a pure function: each kind has a span
  (`WidgetKind::columns`, the shelf of most visited sites the whole
  width) and a height (`tile_height`), a row is as tall as its tallest
  tile, and `drop_index` places a dragged tile by the slots' own
  rects. The panel's parts take a `Scene` (the window, the context,
  the `Palette`) rather than the pieces, which keeps them under
  clippy's argument cap. Nothing
  is fetched while the panel is closed: `dispatch` adds the fetch
  actions to `ShowLauncher` (and to `RefreshLaunch`, the place and
  units commands) only for a tile that is shown, never while a fetch
  is going, and only when the data is older than its lifetime; the
  data moves to `Loading` in the same step. The shell's `launch/`
  module answers on threads through `AppEvent::Launch(LaunchUpdate)`,
  which `LaunchData::apply` folds in. The Drive tile exists only when
  `Brand::google_client_id` is `Some` (`DriveState::Unavailable`
  otherwise, and `visible_widgets` drops it); the sign-in is the
  shell's loopback listener plus a normal tab, the refresh token the
  profile's `google.toml`. A question tile's URL is built in
  `dispatch` from its `UrlTemplate`, like a search. The Launch
  Settings are drawn in the panel, not the settings window; the
  settings window's search rows edit the same `Settings::search`.
  The address bar of an open tab completes the same way
  (`address_suggestions`, `Suggest::completion`, the same core
  function and the same rule for deletions): the completed page heads
  its list and is what Enter navigates the tab to while the field
  still reads as completed and no match is picked. It has no asking
  and no `Head`; its tests are `chrome/address_tests.rs`. Its left
  end carries an icon as the panel's field does (`AddressLead`, the
  pure `address_lead`): the tab's page at rest, what Enter opens while
  typing. A site's icon is asked for through `chrome::site_icon`,
  never `ChromeContext::site_icons` directly: a host the shell did not
  hand over is noted (`ChromeState::take_site_icon_misses`), and the
  shell reads it from the profile's `favicons` after the frame and
  draws again (`ProfileApp::window_event`, `FaviconCache::preload`), so
  a completion to any site that ever kept an icon shows it. The panel
  belongs to the window it was asked over: the shell closes it
  (`ChromeState::close_launcher`) when `Command::CloseTab` closes a
  tab of that window, which is what the close-tab key does while the
  panel is up.
- **The weather tile follows the device unless a place is named.**
  `WeatherSettings::location` of `None` means "where this device is":
  `launch_fetches` asks for `EngineAction::FetchLocation`, the shell's
  `launch::location::current` asks the system (Windows: WinRT's
  `Geolocator`, whose access request is what the user answers; other
  systems say they cannot yet), and the same thread names the position
  through BigDataCloud and goes straight on to the forecast, so one
  opening costs one wait. The answer is `LaunchUpdate::Location` into
  `LaunchData::located`, which stands for `LOCATION_LIFETIME`. A
  `Some(place)` is the user's own choice and asks the system nothing.
  Two rules keep the permission honest: nothing falls back to guessing
  the position from the network, because a guess behind a refused
  permission is what the permission exists to prevent; and a refusal
  is re-asked only on `force` (Retry, or handing a named place back),
  never at every opening. A fresh location is reused even when forced,
  so changing the units costs no new fix. No test asks the system for
  a position: `RequestAccessAsync` waits for the consent prompt to be
  answered, and with nobody at the keyboard it waits for as long as it
  is given, so the test that calls `current` is `#[ignore]`d and CI
  checks the sentences instead. Anything else that asks the system for
  a permission goes the same way.
- **A fresh profile follows the system's locale, which the shell
  reads.** `Settings::for_brand` asks `settings::system_locale`, which
  is what the shell left in `set_system_locale` at startup or, failing
  that, `LC_ALL`/`LC_MESSAGES`/`LANG`. The environment covers Linux
  and a Mac started from a terminal; Windows keeps its locale nowhere
  an environment variable can see it, so `osmena-shell`'s `locale.rs`
  asks `GetUserDefaultLocaleName`. A Mac app bundle started from the
  Dock has no locale in its environment either and would need
  `NSLocale`. So far it decides one thing, the weather tile's units,
  and only for a profile with no settings file yet.
- **Units nobody has chosen follow the country on show.**
  `WeatherSettings::units` is an `Option<Units>`: `None` means neither
  the user nor the locale has said. `WeatherSettings::units(&located)`
  resolves it from the country of the place the tile is showing (the
  named place first, then the device's own fix), through
  `Units::for_country`, and Celsius when nothing is known. `Place`
  carries that country as an ISO code, from either provider. The one
  wrinkle is ordering: when the device's location is still being
  asked for, nobody knows the country yet, so `EngineAction::
  FetchLocation` carries the *stored* `Option<Units>` and the
  fetcher — which learns the country first — resolves it with the same
  core function. A choice stands wherever the device goes; following
  does not.
- **A profile is a directory; its face is in its settings.** The
  directory name is the identity (`--profile <dir>`, `Profile::name`);
  the display name, avatar and colour live in that profile's
  `settings.toml` (`ProfileSettings`, `chrome_color`), which is what
  `Profile::siblings` reads to list the others (`Browser::profiles`,
  refreshed by the shell when a window gains focus and after a profile
  is made or deleted). The menus and `dispatch` work from that list;
  only `osmena-shell::profiles` touches the directories (make, delete,
  the `running.pid` claim). A new profile's directory is
  `directory_name_for(name)`. Sharing bookmarks is a path switch
  (`Browser::bookmarks_path`); copying extensions goes through the
  `extensions.toml` snapshot the shell writes on every
  `ExtensionsChanged` and `Engine::install_extension` by store id.
  A guest profile is an ordinary directory with an empty `guest`
  file in it (`GUEST_MARKER_NAME`): `Profile::guest` is read from
  that file by `resolve` and `sibling`, `others`/`siblings` leave
  guests out and `guests` lists them, `dispatch` refuses to edit or
  delete the current profile when it is one, the shell starts with
  `delete_on_exit` set for it (so no session is written either) and
  sweeps abandoned guests at every start (`profiles::sweep_guests`,
  a minute's grace for one whose browser is still starting). The
  directory of a profile on its way out (a guest, or the current
  profile the user deleted) goes through `profiles::delete_at_exit`:
  Chromium still holds a file after the engine is dropped, so after a
  short retry a detached helper (outside the job object, like the
  updater's) removes it once the process has exited. The
  Profiles menu (`menus::profiles_menu`, Chromium's shape, the brand
  name in its labels) and the Manage Profiles dialog
  (`Prompt::ManageProfiles`, drawn by `draw_manage_profiles_prompt`)
  issue the same commands; deletion lives in that dialog and the Edit
  dialog, not in the menu.
- **A process hosts profiles; a profile never reaches past itself.**
  `EngineInfo::profiles_in_process` picks the shape: true, and `Shell`
  holds a `Guarded<ProfileApp>` per open profile, each with an engine from
  another call of the start closure; false, and it holds exactly one
  and "another profile" is `process::open_in_profile`. Either way a
  `ProfileApp` knows only its own model, windows and engine. What it
  needs of the process it asks for with a `Request` (`OpenProfile`,
  `HandOver`, `QuitAll`, `ProfilesChanged`, `UpdateChannel`), which `Shell::after_turn`
  carries out once the profile's turn is over; that is also where the
  update status is kept the same in every profile (whichever moved it
  wins) and where a profile whose windows are gone is taken away
  (`reap`, then `ProfileApp::shutdown`: files written, windows before
  engine, the claim released). `EngineAction::Quit` therefore means
  "this profile is over", never "exit the event loop": only `Shell`
  exits, when the last profile went, and it drops the start closure
  there, inside the loop, after every engine. `Command::Quit` is the
  browser's: the profile that gets it pushes `QuitAll` and the others
  each run their own Quit, guard included (`quit_relayed`). Events
  find their profile by the window (`owns_window`); what names no
  window (a link from another application, a menu-bar pick, a later
  start with no `--profile`) goes to `Shell::front`, the profile with
  the keyboard, else the one that last had it. Core ids are per
  `Browser`, so two profiles both have a `WindowId(1)`: never look a
  core id up across profiles. `Shared` is what every `ProfileApp` is
  handed: the event-loop proxy, the updater, the set of profiles open
  here (a profile open in this process has this process's pid in its
  `running.pid`, which `profiles::in_use` reads as "not another
  process", so "is it open" must ask this set too) and the names
  retired in this run. An engine that keeps running after a profile
  closes may hold that profile's data in memory and write its
  directory once more: so a profile deleted while open retires its
  name until the process ends (`Shared::retired`, and
  `profiles::engine_data_names` for what is on disk), is deleted again
  when the last engine has gone (`Shell::end_engines`), and what a
  crash left is swept at the next start, before any engine
  (`profiles::sweep_engine_data`). One browser process per data
  directory is `instance.rs` (a `File::try_lock` lock, a loopback
  port, a token in a 0600 file); `run` claims it before loading
  anything and a later start forwards `Relaunch` and exits. Anything
  scripted passes `--data-dir`, or it lands in the browser the user
  has open. `open-profiles.toml` (written at Quit, when the last
  window closes, and when the system ends the application) is what a
  start without `--profile` opens.
- **The history is the model's, written by the shell.** `apply` records
  a visit when a load completes and a title when one arrives (a load
  that completes at the address the tab was last counted at,
  `Tab::visited`, is the same visit: a reload, a wake, a restored or
  moved tab; `History::revisit` keeps the page recent and records one the
  history does not hold), answering
  `EngineAction::SaveHistory`; the shell writes `history.toml` a few
  seconds after the last change (`ProfileApp::about_to_wait`) and at exit.
  `History::matches` ranks suggestions; the chrome draws them under the
  address bar (`address_suggestions`) and in the launcher, with
  `step_pick` for the arrow keys. Nothing else reads or writes the file.
- **The default browser is the system's; the model holds the answer.**
  `osmena-shell::default_browser` asks the system (macOS: the `http`
  handler's bundle id against the running bundle's) at start and on
  every browser window's `Focused(true)`, and writes
  `Browser::default_browser`; `Unsupported` (not macOS, no bundle, or a
  bundle whose `Info.plist` does not claim `http`) hides everything.
  The bar is `Browser::offers_default_browser` (not the default,
  `Settings::check_default_browser`, not dismissed this run); its
  buttons and the settings window's are `Command`s, and only
  `MakeDefaultBrowser` reaches the shell (`EngineAction`), which calls
  `NSWorkspace` and reads the status again when the system answers.
  The same module installs the `GURL` and `odoc` Apple Event handlers
  (C functions of CoreServices, installed before the run loop and again
  when AppKit posts "will finish launching", since AppKit replaces an
  earlier `odoc` handler then); what they bring is `AppEvent::OpenUrls`,
  opened by `ProfileApp::open_urls` as tabs, the launch's link in the start's
  home-page tab (the `startup_tab` field of `ProfileApp`, within `LAUNCH_URL_WINDOW`).
  winit's application delegate implements no open-URL method, so do
  not move this into one.
- **Updates are the shell's; the model carries the status.** A brand
  that can update names its manifest URL (`Brand::updates`) and its
  build number (`Brand::build`, stamped by CI through
  `OSMENA_BUILD_NUMBER`; `None` for a local build, which never checks).
  `osmena_shell::update` fetches `latest.toml`
  (`osmena_core::update::Manifest`), compares `BuildId`s, downloads
  into `Profile::updates_dir` and verifies the hash on a thread that
  reports `AppEvent::Update { channel, check, status }`; the app writes
  the status to `Browser::update` the way it writes `profiles`, and the
  chrome, the menus (`menus::UpdateMenu`) and the settings window draw
  from it.
  The user's actions are commands (`CheckForUpdates`, `InstallUpdate`,
  `DismissUpdateFailure`); `dispatch` moves the status (Checking,
  Installing) and emits `EngineAction::{CheckForUpdates, InstallUpdate}`.
  Installing is per platform in `update.rs` (the NSIS installer's `/S`
  behind a PowerShell that waits for the exit on Windows; a bundle swap
  and `open` on macOS) and ends in `Quit`. Nothing in osmena names a
  repository: the URL comes from the brand.
  The update channel is the browser's, kept in `update.toml` in the
  brand's data directory (`update::read_channel` at start,
  `write_channel`), and `Browser::update_channel` carries it into each
  model. `Command::SetUpdateChannel` goes through `dispatch` to
  `command::follow_channel`, which puts the status back to Idle (it
  described the other channel), or refuses the change while an update
  is installing; then `EngineAction::SetUpdateChannel` becomes
  `Request::UpdateChannel`, and `Shell::carry_out` writes the file,
  copies the choice into every other profile and runs `CheckForUpdates`
  in the profile that asked. `Updater::check` takes the channel. Each
  check takes a serial from `Checks`, and every report carries it:
  a change of channel retires the newest serial (`Updater::retire_checks`),
  and `update::current_report` keeps a report only when it is for the
  channel followed and from the newest check. A superseded check stops:
  `download_to`'s read loop and `run_check`, before its download begins,
  give up, and the part file is removed. Each check downloads to its own
  file, `part_name`, and `place_download` moves the verified part into
  place. A brand with one channel (no updater, or no developer manifest:
  `UpdateSource::developer_manifest_url` is `None`, and `manifest_for`
  answers every channel with `manifest_url`) writes nothing for
  `SetUpdateChannel`: it stays on Stable and gives the asking profile the
  browser's status again. `Brand::channel`, stamped by the release
  pipeline through `OSMENA_BUILD_CHANNEL` (`update::build_channel`;
  `None` for a local build), is display only (the build's description,
  the start log line, the Channel row's note, and the macOS About panel's
  brackets: `Brand::build_note`, `SystemItem::About`); no update decision
  reads it. The "update available" line
  names the manifest's channel (`AvailableUpdate::channel`). A brand's two
  channels must number their builds from one sequence. Tests: `update.rs`
  in core
  (`a_manifest_may_name_its_channel_and_an_older_one_names_none` and the
  three beside it), `command.rs`
  (`a_change_of_channel_frees_the_status_and_asks_the_process`), the
  shell's `update.rs` (`a_report_for_a_channel_no_longer_followed_is_dropped`,
  `the_chosen_channel_is_read_back_and_anything_else_is_stable`,
  `an_older_check_of_the_followed_channel_is_dropped_and_the_newest_is_kept`,
  `a_check_begun_before_the_channel_changed_and_back_is_never_current_again`,
  `two_checks_name_their_download_files_apart_and_one_check_names_its_file_the_same`,
  `a_brand_with_one_channel_follows_stable_whatever_the_file_says`), and
  `settings_window.rs`
  (`a_developer_build_following_stable_says_when_it_will_move`).
- **The native window is asked, never driven, by the chrome.** The strip
  records a `WindowRequest` (drag, minimize, maximize, system menu) the
  way it records a `MenuRequest`; `BrowserWindow` acts on it after the
  frame. Frameless windows handle their own resize borders
  (`routing::resize_edge`), except on macOS where the system keeps them.
  On macOS a frameless window still has a transparent title bar over
  the top of the strip, and AppKit moves a window on a press there
  whenever the view under it answers yes to `mouseDownCanMoveWindow`
  (`NSView`'s default for a view that is not opaque, which winit's
  is). `titlebar::keep_presses` adds that method to winit's view
  class, answering no (`class_addMethod`: an override of the inherited
  method, nothing of winit's replaced, a no-op the second time), and
  `BrowserWindow::open` calls it for a frameless window on macOS, the
  only kind whose title bar lies over its content. So on macOS the
  window moves only through `WindowRequest::Drag`
  (`Window::drag_window`, which hands AppKit `NSApp.currentEvent`
  after the frame), the double-click's zoom and the traffic lights;
  a debug line at window creation says what a press in the strip did
  before and does now. A winit that defines the method itself would
  make the addition a silent no-op: that line would then read `true`.
- **Menus are native, the rest of the chrome is egui.** A menu is a
  `Vec<MenuEntry>` from `menus.rs`, shown by `native_menu::NativeMenu`
  after the frame is painted; the chrome only records a `MenuRequest`.
  Add entries in `menus.rs` with a test. The macOS menu bar is the same
  data (`menus::menu_bar`, one `Submenu` per menu, `System` entries for
  what the system does itself), shown by `native_menu::MenuBar`: the
  shell builds the entries in `Shell::about_to_wait` for the focused
  window of the profile in front, but only when that profile's
  `ProfileApp::menu_revision` moved, the profile in front changed, or a
  beat passed (`menu_watch.rs`; the convention "A frame has a reason"),
  and the bar changes only when they differ. Every pick, from a popup
  or the bar, lands in one queue (`install_event_handler`,
  `take_menu_ids`); the bar's reach the shell as `AppEvent::Menu`. Its
  Edit entries are `Command::Page`s with the standard chords, which
  the bar intercepts before the window sees the keys, so the shell
  sends each where a key would go (`ProfileApp::menu_pick`, by
  `routing::edit_target`): to the chrome as the key events it stands
  for (`edit_events`) while a field of it has the keyboard or a
  prompt, popover or drag takes every key; otherwise to the view
  that has the keyboard, the side panel's after a click in it and the
  active tab's page if not (the entries name the active tab, the
  pick is retargeted, and `dispatch` carries a page command out for
  a panel's view); and to nobody while a crash panel or a block page
  covers the active tab.
- **Key routing has one rule.** `osmena_chrome::input::route_key_with_panel`,
  applied by `routing::KeyRouter`, which tells it whether the Diagnostics
  panel is open (`KeyRouter::set_panel_open`) before each key.
  `input::route_key` is the same rule with the panel shut, for the settings
  window. Change the rule there, with a unit test.
- **A page comes before the browser, except for the reserved
  commands.** When the key routing (`route_key_with_panel`) says a press
  is a keymap command, the window asks `routing::page_first`: on an engine that reports
  (`EngineInfo::unhandled_keys`), with a page holding the keyboard (not
  a field of the chrome, not a prompt, not a tab under a crash panel or
  a block page) and a command that is not `CommandKind::reserved`, the
  page is sent the key and the command is held back
  (`KeyRouter::hold_back`); it runs when the engine answers
  `EngineEvent::KeyUnhandled` for that view and key
  (`KeyRouter::left_alone`, `BrowserWindow::key_left_alone`, from
  `ProfileApp::pump`). A page that cancels the key-down is never
  reported, so nothing runs: that is how a web application's shortcut
  replaces the browser's. The hold outlives the key's release (the
  answer takes a round trip to the page) and ends at the answer, at the
  next press of that key, or when the window loses the keyboard; the
  engine reports every key a page ignores, and only a key with a
  command held for it runs anything. Reserved is a property of the
  command. Two reasons put a command on the list. Chromium's list (new,
  close, reopen, next and previous tab; new and close window; quit) is
  for a command a page must never be able to keep its user from.
  Diagnostics (`CommandKind::Diagnostics`) is for a command that must work
  when a page does not: its key is never sent to a page that might swallow
  it or never answer. Add a command only for one of those reasons; the
  keymap test that lists the reserved commands changed with `Diagnostics`.
  Extension shortcuts are not
  part of this: they come before the page, as before. On macOS the
  menu bar would take these keys before the window (AppKit offers a
  key-down to the views as a key equivalent, then to the menus, before
  any `keyDown:`), so `key_equivalents.rs` adds `performKeyEquivalent:`
  to winit's view class, as `titlebar.rs` adds its method: for a chord
  of `key_equivalents::chords` (the keymap's, less the reserved
  commands', none on an engine that does not report) in the browser
  window that claimed them (`claim` on `Focused(true)`, `release` on
  `Focused(false)` and on drop) it calls the view's own `keyDown:` and
  answers yes. The key then arrives as any other and the router
  decides, so the claim need not know who has the keyboard: with a
  field of the chrome focused the router runs the command at once,
  which is what the menu's item would have done. The reserved chords,
  the Edit menu's and the system's are still the menu bar's. A winit
  that defines the method itself makes the addition a no-op, and a
  warning says so at the first window.
- **A held key or button belongs to the tab that got its press.**
  `KeyRouter` and `PointerCapture` both record the tab, so a release
  after a keyboard tab switch goes where the press went, and a hold
  whose tab closed is dropped. On `Focused(false)` the window releases
  what the page holds (`release_held`): the system sends no release
  for a key held across Alt+Tab, and the real one would be dropped as
  a release nobody saw pressed. Pointer events carry the modifiers from
  the window's winit state for the same reason; an engine must not keep
  its own.
- **Text with no key event of its own comes through the message
  hook.** On Windows an Alt code (Alt+0151) arrives as one `WM_CHAR`
  after Alt's release, and winit drops a `WM_CHAR` that follows no
  key-down. `alt_code.rs` installs the event loop's message hook
  (`with_msg_hook`), which picks that message out (`AltCodes`, pure and
  tested: the `WM_CHAR` straight after `VK_MENU`'s key-up, nothing
  else) and sends `AppEvent::Typed`; the app hands the text to
  whatever has the keyboard: the settings window or a field of the
  chrome as `egui::Event::Text` (not `Ime::Commit`, which egui's
  `TextEdit` inserts only after an `Enabled` at the same caret), the
  active page as `EngineInput::ImeCommit`, so an engine must accept a
  commit with no composition open. The hook never swallows a message.
- **An engine's wake is served once a pass.** `AppEvent::Wake` (the
  engines' `Waker`, `app::WinitWaker`, which keeps at most one in the
  queue) pumps the engines only if nothing pumped them yet in this pass
  of the event loop (`pump_gate::PumpGate`); a later one is owed, and
  `Shell::about_to_wait` sends one wake for it. On macOS winit drains
  user events with `try_iter`, which takes every event sent during the
  drain, so a wake served every time it arrives lets an engine that asks
  again from inside its spin keep the drain, and the system's input and
  frames, waiting for ever. A pump for a window's event, a menu pick or
  a relaunch still runs and counts for the pass. Do not serve a wake
  from anywhere but that arm.
- **egui's repaint requests go through `repaint::RepaintSchedule`.** A
  due request becomes `request_redraw`, a delayed one (caret blink,
  tooltip) the event loop's `WaitUntil`, set in `Shell::about_to_wait`.
  The schedule also paces: the glutin surface swaps without waiting for
  the refresh (`SwapInterval::DontWait`), so `RedrawRequested` asks
  `RepaintSchedule::admit` first and a window draws at most one frame a
  refresh of its display (`FramePace`; a frame refused is asked for
  again by `poll`). A new window that draws does the same.
- **A pointer move over a page is the page's alone.** The browser
  window gives egui a `CursorMoved` only when the pointer is the
  chrome's (`egui_move`, `BrowserWindow::over_egui` in `window.rs`);
  on the way onto a page egui is told once that the pointer is gone,
  and a click or wheel turn that reaches the chrome with no move before
  it gives egui the position first. Something new of the chrome's drawn
  over the page must be a layer `over_egui` finds, or it gets no hover.
- **The shell's files are written by the saver.** `write_session` and
  `save_history` serialise on the main thread and hand the text to
  `saver::Saver`, whose thread writes it (`write_atomically`, with its
  sync) and skips text equal to what the file last got; `shutdown` and
  `teardown_after_panic` call `settle`, which waits for the writes. A
  new file written on a timer goes the same way; one written once, on
  the user's action, need not.
  Never read `Context::has_requested_repaint` to decide on a redraw: it
  counts delayed requests, and the window would redraw continuously
  while a text field has focus.
- **A closure handed to egui's context calls nothing of egui's.**
  `Context::input`, `memory`, `data`, `output`, `fonts` and their
  `_mut` forms (and the same on a `Ui`) run their closure with the
  context's one lock held, `input` for writing, and the lock is not
  reentrant: anything in the closure that goes back to the context
  (`Popup::is_any_open`, a `Response`'s `has_focus` or
  `clicked_elsewhere`, any function given the `Context` or a `Ui`)
  waits for the lock its own caller holds. A debug build of egui
  panics after ten seconds ("Deadlock?"); a release build never ends
  the frame, and the browser hangs for good, which is what a click
  beside the bookmark popover did until 2026-12-01. Read what the
  closure needs into locals before it; inside, touch only its argument
  and plain values (a `Response`'s `rect` is a field and is fine). A
  popover that closes on a press outside has a test in
  `chrome/bookmark_tests.rs` that makes that press, run under
  `within_limit` so a lock taken twice fails the test instead of
  hanging the run.
- **Files dragged in from another application are followed by
  asking for the pointer.** winit reports `HoveredFile`, `DroppedFile`
  and `HoveredFileCancelled` with no position, and no pointer event
  arrives during the system's drag. `BrowserWindow` keeps a
  `file_drop::FileDrag` (pure, tested), and `tick_file_drag`, called
  for every window from `ProfileApp::about_to_wait`, asks the system
  where the pointer is (`file_drop::pointer_in`: AppKit's
  `mouseLocationOutsideOfEventStream` on macOS, nothing elsewhere),
  puts it in `cursor`, finds the view under it with the ordinary
  pointer routing, and sends what `FileDrag::tick` answers:
  `EngineInput::FilesHovered`, `FilesLeft`, `FilesDropped`. It ticks
  every `FILE_DRAG_TICK` only while a drag is on. The drop is flushed
  on the tick after winit's `DroppedFile`s, since they come one per
  file.
- **The page is painted two ways.** `TabHost::paint_page` hands the shell a
  `PagePaint::Blit` (the engine drew into the window's GL context; the
  shell blits from egui's paint callback) or a `PagePaint::Frame` (pixels
  with the `dirty` rectangles since the last hand-out; the shell keeps a
  `PageTexture` per tab, uploads only those rectangles, and registers it
  with egui after the UI pass that created it). A texture is let go on
  the beat once its view has been unshown for 30 s
  (`page::TEXTURE_RELEASE_AFTER`, `drop_undrawn_textures`); the next
  frame the engine hands over makes it again. A window that is covered
  or minimised draws nothing and hides its views (`set_covered` for the
  active tab, `hide` for the side panel), and its active tab keeps its
  texture meanwhile (the convention "A window nobody can see draws
  nothing"). Keep both paths working: Paladin uses the first, Nautilus
  the second.
- **The recorder is the shell's.** The diagnostics' one process-wide
  object is the recorder behind `osmena_shell::diagnostics` (`RECORDER`,
  set by `diagnostics::start`), because a panic hook and a logger take no
  arguments. It holds the run log, the journal, the incidents and the
  published snapshots, and nothing of the model: the chrome and the
  engines see plain data (`Fact`, `DiagnosticsView`, and the `Snapshot`
  the shell publishes). Other statics there hold what a hook or a thread
  needs alone (the logger's targets, the modal flag, the watchdog's
  counters, the watcher's flag, the main thread's phase (read by the
  watchdog and the panic hook), and, under `test-hooks` only, the faults
  still to come). A run log line is one `write` with no
  buffer, so it is in the kernel before the call that recorded it returns.
  Nothing recorded holds typed text or an unmodified key's name (`lines.rs`,
  `key_text`), and no title text is recorded (the owner's decision,
  2026-12-03): a tab's title is held and written as its length in characters
  (`TabFacts::title_length`, `title_length_text`), and a window of the
  process that is not a browser's as `WindowTitle::Length`; a browser's own
  window keeps its title, the brand and the profile's name, which are not
  page text. A page address appears without its query or fragment
  (`page_address`). A log line goes through `scrub`, whose doc says what it
  cuts, including a `data:` or `javascript:` address to the end of its line.
  Text a page wrote that must be logged goes under `PAGE_TEXT_TARGET`
  (`web_page_text`): the recorder refuses it and its sub-targets at info and
  debug whatever the prefixes, and page text is never logged at warn or error. The scripted quit line's
  titles are the one place it is used. A new place that prints a tab names
  it by its id, its `page_address` and its title's length, never its title.
  To add: a journal line is `diagnostics::journal` where the thing
  happens; a fact comes from `Engine::diagnose`, `TabHost::diagnose` or
  `Shell::snapshot`; a finding is a rule in `osmena_core::diagnostics::findings`;
  an incident kind is `IncidentKind`. Tests: `osmena-core/src/diagnostics.rs`
  and `osmena-shell/src/diagnostics/`.
- **A hold on the pointer is listed, checked and reset.** Every state by
  which the chrome keeps the pointer from the page is a `PointerHold`
  (`osmena_core::diagnostics`) that `ChromeState::pointer_holds` lists. The
  list is in the snapshot; a hold is dropped in the frame its cause is gone
  (`ChromeState::take_dropped_holds` says which; the window records a
  folder's list whose folder left the window as an `input-wedge` report, and
  the others as a line of the run log); `Command::ResetInput` clears them
  all. The pointer
  capture is checked against the system's buttons, where the system is asked
  (macOS): a first check when a native menu or dialog returns and on each
  beat, and a release only at a second check at least `CONFIRM_AFTER` (150
  ms) after the first that still finds the button up, never if its release
  arrived or the system reported it down again in between
  (`PointerCapture::reconcile`, `recheck_at`, `BrowserWindow::settle`,
  `capture_deadline`). A release the window makes is an `input-wedge`
  incident with a report, unless a native menu or a dialog returned while
  that capture stood (`BrowserWindow::modal_returned`, `taken_by_modal`):
  a menu that opens on a press takes the button's release every time, so
  that release is one line of the run log, `release <button> for the <side>
  was taken by a menu or a dialog (<what>): <done>`, and no incident, or
  ordinary right-clicks would bury the report of a real wedge. A release the chrome makes first ends every drag with
  no drop (`ChromeState::end_drags`). A new popover or overlay that takes the
  pointer joins the enum, with a rig test for its drop (`chrome/diagnostics_tests.rs`,
  where the scenes of the holds, the panel and the bar are). The "not responding" bar and the offer bars
  are not holds.
- **A profile's turn is a boundary.** `shell.rs` holds each profile as
  `boundary::Guarded<ProfileApp<E>>` and calls it only inside `Guarded::turn`
  (or `end`, for the last turn and the drop). `boundary::Contained` lists the
  reads allowed outside a turn (`name`, `is_exiting`, `is_closing`,
  `has_focus`, `owns_window`, `window_failed`, `is_guest`); each takes no lock, borrows no
  cell and indexes nothing (`has_focus` and `owns_window` ask the window
  system), and a new one must be unable to panic.
  `Contained::teardown_after_panic` is not a read: it runs under its own
  `contain` after a turn panicked, and in `app.rs` it runs `shutdown`'s steps
  each under its own catch, never the deletion of a `delete_on_exit` profile
  (`shutdown` itself has no catch). `catch_unwind` appears only in
  `boundary.rs`, in `contain_noted`, which `contain` wraps. The panic hook
  leaves what it did about the panic on the panicking thread
  (`diagnostics::PanicNote`, taken by `take_panic_note`); `contain_noted`
  takes it right after the catch, before a teardown can run, and the `Fault`
  carries it to `restart_notice`. A faulted profile is settled by
  `boundary::settle` (`Faults`, `REFAULT_WINDOW`, and `Shell`'s `Settles`
  impl, called by `Shell::settle_faults` and by `Shell::beat`): it runs to a
  fixed point, so nothing is pending when it returns; a refused reopening is
  queued once for the next beat, and a fault that stays closed leaves the
  queue. A fault records `closing`, which `Guarded::turn` reads before the
  teardown from `Contained::is_exiting` or `Contained::is_closing`. The
  closing flag (`ProfileApp::closing`) is set at the first step of a close,
  before anything of it runs: in `run_commands` when a batch ends the profile
  (`ends_the_profile`), before the session is written, and again at the head of
  `perform_all`; in the `Quit` arm, the install's and the delete's branches,
  `shutdown` and `teardown_after_panic`. `Command::Quit` that a guard holds back
  does not set it, and nor does a relayed Quit that asks first; those profiles
  are still open. A closing fault is ended and never opened or queued, whatever
  its verdict, and the browser fails when nothing is left (`Shell` keeps `failed`
  for a closing fault, which only ever sets it, so `reap`'s exit does not clear
  it). `Guarded::end` returns an `Ended` that says whether the shutdown or the
  drop panicked; `Shell::end_closing` (`reap` and `exiting`) and `Settles::end`
  journal such a panic and set `failed` (`panicked_ending`), so the exit code
  is a failure. A closing profile stays closed; a faulted profile whose old
  instance panics as it is dropped is still reopened if its fault says so,
  and the exit code is a failure all the same. A refusal on the last
  try (or a panic in the reopening), and a fault that stays closed, are told to
  the front profile as a notice (`Shell::tell_not_reopened`, `Unopened`: one
  sentence per cause; `ProfileApp::notify` keeps a notice already shown and
  puts the new one after it). A new call from `Shell` into a profile is a
  turn. The policy's tests are in `boundary.rs` (`settle` on a stand-in);
  the note's are in `diagnostics/mod.rs`, and the hook's call that leaves
  the note is tested in `diagnostics/panic.rs`, which installs the hook and
  catches its panic through `contain_noted`. A scripted panic in a browser
  is still to be run.
- **Version pins move together.** `winit`, `egui`, `egui-winit`,
  `egui_glow`, and `glow` are pinned exactly in the workspace `Cargo.toml`
  because the engines share a GL context and window handles with them. A
  bump here is a bump in both browsers; coordinate with Paladin's Servo
  version, which dictates them.
- **The crates version together.** One version in `[workspace.package]`;
  tag releases `v<version>`; browsers pin a `rev`.
- **Format before every commit:** `cargo fmt --all`.
- **`AGENTS.md` mirrors this file.** Keep them identical.

## Definition of Done

1. `cargo test`, `cargo clippy -D warnings`, and `cargo fmt --check` are
   clean for the whole workspace.
2. A change to a trait in `osmena-engine` or to the shell's use of it was
   built against both browsers (path-patched, see README) before it is
   pushed, and their pins move in the same change set.
3. `CHANGELOG.md` has an entry under `Unreleased` for any change a browser
   would notice, and this file's stamp is updated when the architecture or
   commands change.

## Workflow

- Commit to `main` unless asked for a branch. Conventional Commits.
- The browsers' own docs (`README.md`, `CLAUDE.md`) describe what each one
  adds; the shared behaviour is documented here only.

## Status and handoff (2026-12-25, the error page)

The owner's report: an address that goes nowhere put Nautilus's `data:`
error page in the address bar. The convention "A failed load is the
chrome's page" says what replaced it. Run in Nautilus's bundle on the Mac
on scratch `--data-dir`s: an unknown name (captured: address, tab name,
page), a refused connection that recovered at the same address when the
server came up, and Back from the error page. Not verified: the two
buttons clicked in a real window (the rig only), a certificate error or
being offline in a real run, Windows, and Paladin, which reports no
failed load and was not built.

## Status and handoff (2026-12-24, update channels)

The owner's decision of 2026-12-23: Nautilus gets a stable channel (a CEF
built with H.264 and AAC, released weekly) beside the build of every push,
and osmena learns that a brand may have two channels. The design is in
Nautilus's repository, `docs/design-plans/2026-12-23-stable-channel.md`.
The convention "Updates are the shell's; the model carries the status" says
how it hangs together; the CHANGELOG has the entries.

**Verified**: on the final tree, `cargo fmt --all --check` clean;
`cargo clippy --workspace --all-targets --features osmena-engine/glutin -- -D warnings`
and the same with `osmena-shell/test-hooks`, each exit 0;
`cargo test --workspace --features osmena-engine/glutin`: osmena-core 448
passed; osmena-chrome 362 passed, 10 ignored; osmena-shell 412 passed, 5
ignored; osmena-engine 10 passed; osmena-xtask 6 passed. With
`osmena-shell/test-hooks`, osmena-shell 427 passed, 5 ignored, the other
crates as above. `cargo test -p osmena-shell --features osmena-engine/glutin sheet -- --ignored`:
3 passed. Of the eight pictures `target/sheets/settings-updates-*.png`, the
four light ones and the dark `waiting` were opened and read by the
implementor of the sheet, and the light `waiting` again by the session's
main agent. Seen: the Version rows read "Test 0.1.0 (build 131, stable)",
"(build 140, developer)" and "(build 131)"; the Channel row is present in
the first three and absent in `one-channel`; the selected text is the
followed channel; the note is under the row in `waiting` only; nothing is
clipped at 720 points. The other three dark pictures were not opened.

**Run** (2026-12-27, Nautilus's CI, which launched the packaged browser on
macOS arm64 and macOS Intel for the developer build, and on those and Windows
for the stable build): the developer build 136 (run 52082577775) and the
stable build 137 (run 52085364669, release `stable-137`, the first stable
release). In the stable run each launch's
start line read `running Nautilus 0.1.0 (build 137, stable); following the
stable channel`, from `osmena_shell::shell`: the brand's build number and the
channel followed are named at the start, on all three targets. The stable
manifest at `releases/latest/download/latest.toml` reads `channel = "stable"`
and `build = 137`; the developer manifest at
`releases/download/channel-developer/latest.toml` reads build 136 and
`channel = "developer"`.

**Not verified**: the owner's installed browser moving to stable (asked, no
answer yet); the Channel row and its toggle in a real window (nobody has seen
it in one), and `update.toml` written by the toggle and read at the next start
of an installed browser; `Shell::carry_out`'s arm for `Request::UpdateChannel`,
which has no unit test (no `Request` has one); two profiles open showing the
same choice; Windows by hand, which CI launches only; Paladin, which needs
`developer_manifest_url: None` and `channel: None` when its pin moves and was
not built.

**Known and left**: a check whose channel was left behind gives up at its
next chunk read, so a connection that sends nothing holds it until the body
timeout (10 minutes); a check superseded after its last read still places
its verified file in `updates/`, which is harmless (a later check keeps an
intact file, or replaces it). `install` does not hash the file again before
running it: it runs on the main thread at quit, and the check that placed the
file verified it. A manifest whose `channel` names a channel this build does
not know is refused whole.

## Status and handoff (2026-12-15, links for another application)

The owner's report, twice: Zoom links do not open in Nautilus, and the tab
shows an error page. The convention "A link for another application is the
user's to open" says what was built: `osmena_core::external`,
`EngineEvent::ExternalLinkRequested`, `EngineAction::AskExternalLink` and
`OpenExternal`, `Command::AnswerExternalLink`, `Tab::external`, and the
shell's `external_link.rs`. It was written on 2026-12-09 and left
uncommitted in this checkout while other work was pushed, so no browser
pinned it; on 2026-12-15 it was rebased onto `main` (the code applied
cleanly) and run.

Verified on the rebased tree: `cargo fmt --all --check`; clippy with `-D
warnings` with and without `osmena-shell/test-hooks`; `cargo test
--workspace --features osmena-engine/glutin`: osmena-core 422 passed,
osmena-chrome 355 passed and 8 ignored, osmena-shell 395 passed and 4
ignored (410 with `test-hooks`), osmena-engine 10, osmena-xtask 6. In
Nautilus's bundle built against this checkout, on a scratch `--data-dir`:
a local page going to a `zoommtg:` address was asked about in the system's
dialog and, answered Open, logged `tab 1: a zoommtg: link opened`.

Not verified: Cancel, a second ask on the same page, a scheme with no
application, by hand; the dialog on Windows and `ShellExecuteW`, and
`xdg-open`, which nothing here ran; Paladin, which reports no such link
and was not built.

## Status and handoff (2026-12-10, the passkey dialog's freeze)

The owner's report: a click on Schwab's passkey sign-in froze the whole
browser, not only the tab. Nautilus's run log had stalls of 3 to 72 s and
two hangs, all "in pump/engine.spin"; a sample of the hung process showed
the main thread in Chromium's message pump doing ordinary work, again and
again, not one stuck task. Reproduced on a local page calling
`navigator.credentials.get` with a user gesture (Nautilus's test control):
while Chromium's own passkey dialog is up, Chromium asks for immediate work
about 200 times a second; each ask was an `AppEvent::Wake`, each wake a
spin of every profile's engine (about 10 ms), and winit's macOS drain
(`map_user_event`, `try_iter`) took the wakes sent during the drain too,
so it never returned to AppKit: no input, no frame, beats late.

What changed: `pump_gate.rs` (new, pure, five tests, among them a drain
whose every pump sends another wake), `Shell::user_event`'s `Wake` arm,
`Shell::pump` (counts), `Shell::about_to_wait` (sends the owed wake), and
`WinitWaker` (`app.rs`) with a `queued` flag cleared by `taken`. No trait,
command or setting changed: a browser only moves its pins.

Verified: `cargo fmt --all --check`; clippy with `-D warnings` with and
without `osmena-shell/test-hooks`; `cargo test --workspace --features
osmena-engine/glutin`, rebased on the pinch (`945b71a`): osmena-core
414, osmena-chrome 355 (8 ignored), osmena-shell 394 (4 ignored),
osmena-engine 10, osmena-xtask 6; with `test-hooks` osmena-shell 409. In
Nautilus's `test-hooks` bundle built against this change before the
rebase, the same repro: Chromium still asked about 200 times a
second and was spun about 98 times a second, and the run log had no stall
and no hang while the dialog was up (before the fix, the same run had
stalls of 2.4 to 5.1 s); pointer moves over the window reached it during
the dialog.

Not verified: by hand in a real window (a click or a key while the dialog
is up); Windows, whose winit drain differs; `WinitWaker`'s coalescing by a
unit test (it needs an event loop); Paladin.

Left, and known: while such a flood lasts the main thread is still busy
about 100 % (a spin is Chromium's 10 ms slice), so the browser is slower,
not frozen; with several profiles a pump spins each, so a pass costs that
many slices. An engine call that blocks for long still freezes the shell:
the engine runs on the main thread.

## Status and handoff (2026-12-10, the pinch)

The owner's report: zoom is about twice too sensitive, and zooms on the
middle of the page, not where the pointer is. Read as the touchpad's
pinch, which stepped the model's zoom (a new layout, which knows no
point). Now an engine that can is sent the gesture (the zoom
convention; Nautilus's handoff of this date has how Chromium is made to
do it). `input.rs` (`EngineInput::Pinch`), `brand.rs`
(`EngineInfo::pinch_zoom`), `pinch.rs` (`magnification`, `PINCH_GAIN`,
`PINCH_STEP` doubled), `window.rs` (the `PinchGesture` arm). Made on
the branch `pinch-zoom` in the `render-perf` worktree and pushed to
`main` on the owner's word the same day.

Verified: fmt, clippy with `-D warnings`, tests (shell 404, the others
as before). The shell's arm itself has no test and was not run: no
gesture can be scripted here; Nautilus's scripted run starts at the
engine's input. Not verified: a real pinch, so the gain by feel (0.5 is
the owner's "about 2x", not a measurement); a pinch over a side panel;
Windows, unchanged by design; Paladin, which needs `pinch_zoom: false`
in its `INFO` when its pin moves.

## Status and handoff (2026-12-10, a performance round)

The owner asked for a performance review of the shell and then for its
first six findings, a commit each. Four are here (the third and sixth
are Nautilus's, in its handoff of this date), on the branch
`render-perf` in a worktree (`.worktrees/render-perf/osmena`, beside
Nautilus's): the main checkouts held someone's uncommitted work. Pushed
to `main` on the owner's word the same day; Nautilus pins it next.

- `84b4d66` a pointer move over a page draws no frame (`window.rs`).
- `c7cd63d` the swap does not wait; `FramePace` (`glutin.rs`,
  `repaint.rs`; `RepaintSchedule::install` takes the window).
- `ad7e9af` `osmena_engine::glow`, for an engine that draws by itself.
- `6fc95c9` `saver.rs`; `osmena_core::write_atomically` is public.
- `be49e51` `SuggestionCache`, `History::stamp`,
  `Bookmarks::fingerprint`.

**Verified**: `cargo fmt --all --check`; clippy with `-D warnings` and
tests with `--features osmena-engine/glutin,osmena-shell/test-hooks` at
`be49e51`: chrome 355 passed (8 ignored), core 414, engine 10, shell
403 (4 ignored), xtask 6.

**Run** (Nautilus's `test-hooks` bundle built against this branch, the
same Mac): an animating page drew 60 to 62 frames a second with the
page's `requestAnimationFrame` at 60 to 61; the browser idle at 0.46 s
of CPU over 58 s; the main thread about 145 of 3000 samples in the swap
while animating; `ci/memory/run.sh live released minimised` and
`ci/diagnostics/run.sh` (91 checks) each exit 0.

**Not verified**: anything by hand, so the hover states and tooltips of
the chrome as the pointer crosses onto a page and back, a menu or
overlay over the page under a real pointer, and tearing or judder with
the swap unpaced by the system (a capture cannot show it); a display
other than 60 Hz; a window moved to a display of another rate (read at
the next beat); the saver under a slow disk, and a quit by Cmd+Q (the
scripted exits go through the same `shutdown`); the address bar's and
the Launch Panel's lists by eye; Windows and Linux; Paladin, whose own
`Surface` keeps its swap interval and is paced on top of it.

**Known and left**: a write the saver's thread fails is logged there and
tried again only at the next change; the history's stamp is the
process's counter, so a `History` deserialised twice has stamp 0 both
times (equal stamps then mean equal text only for one object, which is
how the cache uses it: it is held per field, and a profile's history is
replaced only at load).

## Status and handoff (2026-12-08, the Memory saved chip)

The owner's report: a slept tab reloads when clicked, but no chip is seen.
The chip was drawn (seen in a capture of a scripted wake in Nautilus, and
the owner's run log shows the wakes as designed); it was a small grey
label on a 6% fill, the zoom chip's look. `e8891eb`: `toolbar_chip` takes
`news`, and a chip with news (`memory_chip`) has its label, a one-pixel
edge and a wash (`news_chip_fill`) in `Palette::accent`;
`a_news_chips_label_keeps_aa_on_its_wash_on_every_swatch` holds the label
at 4.5:1. Seen in `sheet_of_the_memory_chip` only, light and dark on one
swatch; not in a real window. The chip names no amount: nothing records
what a tab's sleep freed.

## Status and handoff (2026-12-04, tab sleeping, frame release, redraw cost)

The owner's report: a review of the memory of the owner's browser on
2026-12-03 (Nautilus build 111, macOS 15.5) found 76 tabs, 21 of them
live, holding 9.4 GB of footprint; about 37 MB of pixels for every hidden
live tab in the browser process (a GL texture of 18.8 MB and a frame of 18
MB at 3024x1564); and the main thread redrawing continuously while nothing
changed. Three pieces of work were chosen: tab sleeping, the release of
hidden tabs' pixels, and the redraw cost. The design is
`docs/design-plans/2026-12-03-tab-sleeping.md`; this repository's commits
are `d6fde53` to `d8530b3`, and the documents and comment commits from
`092cf66` on. Each of the design's eight phases was reviewed to zero
issues; the final review of the whole work found one issue in this
repository, fixed in `1ccd9fe`.

What changed, by file (the conventions "A tab sleeps on the engine's
word", "A window nobody can see draws nothing" and "A frame has a reason"
say how it hangs together; the CHANGELOG has the entries):

- `osmena-core`: `settings.rs` (`TabSleep`, `Settings::tab_sleep`);
  `command.rs` (`Command::SleepTab`, `EngineAction::AskSleep`,
  `may_sleep`, `sleep_tab`, `sleep_answer`, `put_behind`, `warm_tab`
  declining a slept tab, the `DiscardTab` arm); `event.rs`
  (`EngineEvent::SleepAnswer`, `SleepVerdict`, `SleepRefusal`, the mark in
  `UrlChanged` and `LoadStateChanged`, the ignored `TabClosed` echo);
  `model.rs` (`Tab::asking_sleep`, `slept`, `woke`); `extension.rs`
  (`ExtensionRequest::DiscardTab`); `history.rs` (`History::recent`);
  `lib.rs` (the re-exports).
- `osmena-engine`: `lib.rs` (`TabHost::set_covered` and
  `TabHost::ask_sleep`, both defaulted; `Surface::begin_frame`'s doc);
  `glutin.rs` (`GlutinSurface::begin_frame` makes the context current only
  when it is not, `must_make_current`).
- `osmena-chrome`: `chrome.rs` (the "Memory saved" chip, `memory_chip`,
  `memory_saved_text`, `ChromeContext::tab_sleep`; the strip's spinner
  turning for the active tab alone); `menus.rs` (the History menu's recent
  pages from `History::recent`); `sheet.rs` (`sheet_of_the_memory_chip`);
  and two new test files, `chrome/sleep_tests.rs` and
  `chrome/repaint_tests.rs`.
- `osmena-shell`: `sleep.rs` (new: `SleepTimers`, `hidden_live_tabs`, the
  test hook); `visibility.rs` (new: `Visibility`, `Turn`); `menu_watch.rs`
  (new: `MenuWatch`); `repaint.rs` (`RepaintTally`, `TALLY_TARGET`);
  `page.rs` (`TEXTURE_RELEASE_AFTER`, `undrawn`, `on_show_at_the_beat`);
  `window.rs` (`turn_visibility`, `covered`, `redraw_for`, the tally,
  `drop_undrawn_textures`, the context made current on `Moved`); `app.rs`
  (`tick_sleeps`, `rearm` from `settings_changed`, `sleep_line`, the
  `AskSleep` arm, `menu_revision` and `menu_moved`, `worth_a_frame`,
  `shown_on_switch`, the new faults carried out); `shell.rs`
  (`sync_menu_bar` through `MenuWatch`, expired on the beat);
  `settings_window.rs` (the Tab sleep row,
  `sheet_of_the_general_section`); `diagnostics/faults.rs` (the faults
  `minimise`, `restore` and `next`); `diagnostics/logger.rs` (the tally
  recorded only on request, `on_request`); `lib.rs` (the three new
  modules).

Decisions made beyond the design's text:

- `Tab::woke`: a woken tab keeps its mark through the address changes of
  its own waking load and loses it at the first change after that load has
  completed; the design cleared it at the next `UrlChanged` to another
  page.
- The `TabClosed` that echoes a sleep's close is ignored for a deferred
  tab that is not warming, so an engine that echoes cannot take a slept
  tab out of the strip.
- `ExtensionRequest::DiscardTab` (an extension's `tabs.discard`) runs
  `sleep_tab` and is answered `Done` at once, before the engine's verdict.
- A covered window refuses a frame at `RedrawRequested`, not only by
  giving no `redraw_deadline`, so a `request_redraw` from anywhere draws
  nothing while it is covered.
- Textures are let go on the beat (`BrowserWindow::beat`), not in `frame`,
  since a covered or idle window draws no frame.
- The menu bar is built on a revision of the profile's model
  (`ProfileApp::menu_revision`) and once a beat whatever the revision, so
  a change nobody counted is at most a beat late.
- The shell's two arms for the contract, `EngineAction::AskSleep`
  forwarded in `perform` and `EngineEvent::SleepAnswer` in `tab_of`, were
  written with the model (`20782aa`), not with the timers where the design
  put the forwarding.
- The chip's popup names the time set in Settings ("The time set in
  Settings is 15 minutes."), not a time the tab waited, which is not kept;
  with Off it says its first sentence alone.
- `OSMENA_TEST_TAB_SLEEP_SECS` takes 1 s to 1 day (86400 s) only; any
  other value is no time and the setting's minutes stand, and one of three
  lines says which (`hook_line`).
- A covered window's active tab keeps its texture, and an engine is asked
  to keep its frame (`TabHost::set_covered`), so the window comes back
  with its page (the owner's decision, 2026-12-04).

**Verified** (2026-12-04, at `d8530b3`, on the Mac: Apple silicon, macOS
15.5):

- `cargo fmt --all --check`: clean.
- `cargo clippy --workspace --all-targets --features osmena-engine/glutin -- -D warnings`:
  clean, and the same with
  `--features osmena-engine/glutin,osmena-shell/test-hooks`: clean.
- `cargo test --workspace --features osmena-engine/glutin`: osmena-core
  412 passed; osmena-chrome 354 passed, 8 ignored; osmena-shell 374
  passed, 4 ignored; osmena-engine 10 passed; osmena-xtask 6 passed; no
  failures.
- `cargo test --workspace --features osmena-engine/glutin,osmena-shell/test-hooks`:
  osmena-shell 389 passed, 4 ignored; the other crates as above; no
  failures.
- `cargo test -p osmena-chrome sheet -- --ignored`: 8 passed.
  `cargo test -p osmena-shell --features osmena-engine/glutin sheet -- --ignored`:
  2 passed.
- `d8530b3` was pushed on the owner's word on 2026-12-04, and nothing was
  ahead of `origin/main`; osmena's CI run 47431497816 is green at that
  commit on macos-15 and windows-2025.

**Run** (2026-12-04, on the same Mac, CEF 156): Nautilus, the browser on
Chromium, at `d56894d`, whose pins were moved to `d8530b3` in its commit
`8c5d108`, built against this checkout as
`cargo xtask bundle-mac --features test-hooks` (exit 0). Its scripted
runs, one at a time:

- `ci/memory/run.sh`: exit 0, `RESULT PASS`, 51 checks passed.
- `ci/diagnostics/run.sh`: exit 0, `RESULT PASS`, 91 checks passed.
- `python3 -I ci/edit-keys/check.py`: exit 0, `RESULT PASS`, 31 checks
  passed.
- `ci/side-panel/run.sh pump`: exit 0, 7 checks passed.
- `HOLD=5 ci/side-panel/panel.sh panel`: exit 0, 173 checks passed,
  `ALL PASSED`.
- `python3 ci/side-panel/phase5.py`: the first run exited 1, with 73
  checks passed and 3 failed, all three of an extension page shown as a
  tab ("AC3.1 a page's current window is the one showing it", "a page's
  browser.tabs, windows and tabGroups are chrome's, and
  browser.tabs.getCurrent is the bridge's", "sender.tab carries the
  strip's fields"): a race that Nautilus's own documents record as
  intermittent, in code this work did not touch. Nothing was fixed. The
  one rerun exited 0 with 76 checks passed.

The measurement's figures, from that `ci/memory/run.sh` (Nautilus's README
has the earlier runs' records):

- Live, 8 tabs with 7 hidden all along: 858.0 MB of footprint 15 s after
  the start, 828.0 MB 40 s later; the browser process idle at 0.43 s of
  CPU over 58 s (0.7% of a core); the repaint tally saw no frame in the
  idle minute.
- Released, 8 tabs each shown once: the browser process at 353.0 MB 30 s
  after the start and 188.0 MB 36 s after the last switch, a fall of 165.0
  MB (23.6 MB for each of the 7 hidden tabs, an average of a difference);
  7 frames released by the engine and 7 textures let go by the window, one
  for each hidden tab.
- Minimised at 35 s and restored at 129 s: the browser process at 0.43 s
  of CPU over 60 s (0.7% of a core); "covered" at 36,179 ms and
  "uncovered" at 129,683 ms in the run log; no tally line while covered,
  one after the uncover naming it; the covered tab on show kept its frame
  and its texture.
- Sleep, 13 tabs: 7 put to sleep at about 20 s; the page playing sound,
  three pages with unsaved form edits and a PDF stayed awake, each with
  its reason in the run log, at every ask; the tab on show was never asked
  about. The footprint fell from 1121.0 MB at 15 s to 790.0 MB at 47 s, a
  fall of 331.0 MB; the renderers went from 16 processes and 606.0 MB to 9
  and 339.0 MB, 38.1 MB for each sleeper.

**Not verified**: by hand, nothing. The seven new items of Nautilus's
README checklist have not been performed: (30) "A tab left behind goes to
sleep and wakes", the faint tab, the reload, the chip and its popup's
words, and the chip gone after a link or a switch away; (31) "A playing
video stays awake" while its sound plays, and sleeps once paused; (32) "A
half-filled form stays awake" with its text kept; (33) "A tab with
DevTools stays awake" with its tools still open; (34) "A tab on a call
stays awake" with its recording mark; (35) "A covered window stops drawing
and comes back", the page there at once and no tally line between the run
log's "covered" and "uncovered", covered by another window and minimised
to the Dock; (36) "A tab hidden for a minute repaints, and an idle browser
is idle", how long a tab hidden for a minute is white, and what the tally
names in an idle minute. Also not seen: the chip's popup by eye (the sheet
draws the chip only); the Tab sleep row clicked in a real window (the
sheet draws it); Windows at all, which CI checks only (the `Resized` to
nothing path, and no occlusion there); X11 and Wayland; the idle redraw on
the owner's own profile (the tally was read in scripted runs on still
pages only); two profiles' windows covering each other; a tab switched to
in a covered window by a shortcut from another window. Paladin, the
browser on Servo, implements no `ask_sleep` (the trait's default does
nothing, so its tabs are asked once and never sleep) and was not built
against this tree.

**Left, and known**:

- A tab created in the foreground of a covered window
  (`EngineAction::CreateTab`) is shown by the engine at once; it is hidden
  at the next cover. Only `EngineAction::Show` waits for the uncover.
- A covered window's menus and window requests (`MenuRequest`,
  `WindowRequest`) wait for the uncover: they are taken after a frame, and
  a covered window draws none.
- On Windows a `Focused(true)` for a minimised window uncovers it
  (`Visibility::focused` clears both what it was told), so it draws until
  the next `Resized` to nothing; whether Windows sends one is not seen.
- The repaint tally is written only on request (at debug under
  `osmena_shell::repaint`), and it does not name the callers of a plain
  `request_redraw`: a frame only they asked for counts as "no cause
  named".
- An edit in the settings window's form is in the model before it is
  committed and does not move the menu bar's revision, so the menu bar can
  show it up to a beat late.
- `Tab::asking_sleep` stays set on an engine that never answers (the
  trait's default), which only stops further asks; showing the tab or a
  navigation clears it.
- A second answer to one ask finds `asking_sleep` cleared and changes
  nothing in the model, but the shell writes a run log line for every
  `SleepAnswer`, so a second `May` after a sleep is written "was put to
  sleep" again. The contract now says an engine never sends one, so this
  is what the model tolerates, not a path an engine takes.
- Two reason texts (`SleepRefusal::reason`,
  `crates/osmena-core/src/event.rs`) describe one case each, though
  Nautilus now gives them for more. "a form on it has unsaved edits" (line
  176) is also given for a page with a `beforeunload` handler; "a window
  it opened is still open" (line 178) is also given for a tab that is
  itself a popup whose opener is still open. The texts are left as they
  are, since changing them would move the pinned revision. They reach the
  run log only, as "stays awake: …".
- A `May` that arrives after the setting was turned Off still puts the tab
  to sleep: `sleep_answer` checks `may_sleep` and the tab on show, not the
  setting.
- The Diagnostics panel calls a slept tab "no engine tab yet"
  (`diagnostics/lines.rs`), as it does a restored one.
- Not held by a unit test, since they need a window or an engine:
  `turn_visibility`'s mapping, `TabHost::set_covered`'s default, and the
  wiring of `tick_sleeps` and `rearm` in `app.rs`. `&& !active.deferred`
  in the chip's condition is held by no test: the active tab is never
  deferred, so removing it changes nothing a test can see.
- `7382d19`'s message says that `TabHost::set_covered`'s doc states the
  texture rule; it states the engine's side only (a covered tab keeps its
  pixels), not the shell's texture or the side panel's.
- Positions: osmena `main` was first pushed at `d8530b3`, on the owner's
  word (2026-12-04). Nautilus's commit `8c5d108` pins that revision, and
  the commits after it (`092cf66`, `1ccd9fe`, and this handoff's) change
  documents and comments only, so the pins stay. On 2026-12-04 the owner
  said to push everything to `main` in both repositories when the work is
  done: once the final review is at zero issues, this repository is pushed
  first and its CI awaited, then Nautilus, whose green push is a release.

## Status and handoff (2026-12-03, diagnostics)

The owner's report: the mouse stops working in a window, and only a
relaunch cures it; other freezes leave no trace of what happened.

What was built, in six parts (the conventions "The recorder is the
shell's", "A hold on the pointer is listed, checked and reset" and "A
profile's turn is a boundary" say how they hang together; the CHANGELOG
has an entry for each part that a browser sees):

1. The vocabulary and the report's text in `osmena_core::diagnostics`:
   facts, snapshots, findings, the bounded journal, the file names and
   `README_TEXT`, `page_address`.
2. The recorder in `osmena-shell/src/diagnostics/`: the run log and its
   parts, the report files and their limits, the logger tee, the panic
   hook, the `Engine::diagnose` and `TabHost::diagnose` calls.
3. The watchdog (stalls, hangs, samples on macOS), the exit watcher and
   the post-mortem, the scripted-run hooks behind `test-hooks` and
   `OSMENA_TEST_FAULT`.
4. The Diagnostics panel (`osmena-chrome/src/diagnostics.rs`,
   `CommandKind::Diagnostics`, reserved), in the View and window menus.
5. The pointer's holds: `ChromeState::pointer_holds`, the capture's heal
   against the system's buttons (macOS), the pointer-starvation record,
   "Reset input" (`TabHost::reset_input`).
6. The boundary round a profile's turn (`boundary.rs`, `Guarded::turn`,
   `ProfileApp::teardown_after_panic`), the unresponsive page
   (`EngineEvent::TabUnresponsive`, `TabHost::end_unresponsive`, the bar)
   and the notice in the status area (`Browser::notice`).

Part 6's rules, in plain terms. A profile's close begins at its first
step (a Quit under way, its session being written, its last window gone),
and the profile is marked closing before any of that runs
(`ProfileApp::closing`, read by `Guarded::turn` before the teardown), so a
fault from then on ends the profile and does not reopen it. A panic in a
profile's final shutdown or drop is reported by `Guarded::end` and makes
the browser's exit code a failure (`Shell::end_closing`, `panicked_ending`);
so does a panic as a faulted profile's old instance is dropped, and that
profile is still reopened if its fault says so.
A reopening that is refused on its last try, or panics, and a profile that
stays closed after a second fault, are each told to the front profile as a
notice, in one of two sentences (`reopen_refused_text`, `Unopened`); a
notice already shown stays, with the new one after it (`ProfileApp::notify`).
The status area wraps at word boundaries, and a one-line text sits centred
beside its dismiss button, as a label did (the scroll area that holds it has
no minimum height). A notice names the report's path in full
(`restart_notice`). The hook's call that leaves the panic's note is tested
through the installed hook (`diagnostics/panic.rs`).

Titles, by the owner's decision of 2026-12-03: no title text is recorded.
The address rule of `d49a92f` is removed with its
constants and tests, since it missed forms and hid ordinary titles. The
snapshot, the run log, the reports and the panel hold a tab's title as its
length (`tab <id> <address> (title: <n> characters)`); a window of the process
that is not a browser's is listed with its title's length. The scripted quit's
two lines are built by `quit_lines` in `osmena_core::diagnostics`: the recorded
line names each tab by id, address and title length; the titles are logged on a
second line under `PAGE_TEXT_TARGET`, which stderr shows and the recorder never
takes. The recorder refuses that target and its sub-targets below warn whatever
the prefixes are, and drops an empty prefix (`records`, `record_targets`). The
model, the tab strip and the windows show titles as before.

**Verified** (titles, 2026-12-03, on this tree): `cargo fmt --all --check`
clean; both clippy runs with `-D warnings` clean; `cargo test --workspace
--features osmena-engine/glutin`: osmena-core 383 passed, osmena-chrome 345
passed and 7 ignored, osmena-shell 327 passed and 3 ignored, osmena-engine 7,
osmena-xtask 6; with `osmena-shell/test-hooks`, osmena-shell 332 passed and 3
ignored; `cargo test -p osmena-chrome sheet -- --ignored`: 7 passed. The two
code commits after `bfcf26e` are `3dbf47b` (the quit lines as one tested
function) and `a219247` (the recorder's refusal of the page-text target below
warn); they, and the commits from `d49a92f` on, are on `main` below `a98be7b`, which was pushed on 2026-12-03 (CI run 47146449406).

**Run** (titles, 2026-12-03, on the Mac): Nautilus, the browser on Chromium,
ran its scripted runs against a bundle built against `bfcf26e`. Its diagnostics
run ran whole: five launches, exit 0, 91 checks; the snapshot's tab lines read
`tab 1 file:///… (title: 19 characters)` and `tab 2 data: (title: 47
characters)`; the titles went to stderr only, and no file in any launch's
diagnostics folder holds title text. Its edit-keys, pump, side-panel and tabs
runs each exited 0. After the two code commits that followed `bfcf26e` (the
quit lines as one function; the recorder's refusal of the page-text target),
the diagnostics run was made once more, on a bundle built against `8294c24`:
exit 0, 91 checks, both quit lines on stderr in their forms, none of its four
markers in any file of any launch's diagnostics folder, and no `web_page_text`
line in any run log.

**Not run**: anything by hand (the checklist given on 2026-12-03 is not yet performed; see **Not verified**); the Diagnostics panel's tab row by eye (no
sheet shows the Tabs section); the other browser; Windows, which is checked by
CI only (osmena run 47146449406; Nautilus run 47155479140), and no browser has been run there.

**Verified**: at `0dca1fa` (the code commits before it are `6765133` for the
chrome and `c965fab` for the shell; the commits after it change only these
documents and one doc comment). The gate was run on that tree, and the counts are
its own:

- `cargo fmt --all --check`: clean.
- `cargo clippy --workspace --all-targets --features osmena-engine/glutin -- -D warnings`:
  clean, and the same with `--features osmena-engine/glutin,osmena-shell/test-hooks`
  and `cargo clippy -p osmena-shell --all-targets --features test-hooks -- -D warnings`: clean.
- `cargo test --workspace --features osmena-engine/glutin`: osmena-core 375 passed;
  osmena-chrome 345 passed, 7 ignored; osmena-shell 318 passed, 3 ignored;
  osmena-engine 7 passed; osmena-xtask 6 passed; no failures.
- `cargo test --workspace --features osmena-engine/glutin,osmena-shell/test-hooks`:
  osmena-shell 323 passed, 3 ignored; the other crates as above.
- `cargo test -p osmena-shell --features osmena-engine/glutin`: 10 runs in a row
  and once with `-- --test-threads=1`, and `--release` once: 318 passed each time.
  `cargo test -p osmena-chrome`: five runs, 345 passed each time.
- `cargo test -p osmena-chrome sheet -- --ignored`: 7 passed. No sheet sets a
  notice or an engine error, so none draws the status area.

**Seen in a browser since** (2026-12-03, Nautilus's scripted run of its
bundle on the Mac, with faults induced through `OSMENA_TEST_FAULT`; its
handoff has the lines): a profile reopened by Chromium in the turn that
closed it, 34 ms after an induced panic in its turn, at the first try; a
20 s block's hang report on disk before the block ended, with both samples;
a 5 s block recorded as a stall with its sample; the exit watcher's
post-mortem 10.3 s after a `kill -9`, with no restart; an induced wedge
healed 153 ms after it formed, by the confirming check woken through
`capture_deadline`.

**Verified at `a98be7b`** (2026-12-03, on the Mac: Apple silicon, macOS 15.5,
CEF 156; the test plan `docs/test-plans/2026-12-02-diagnostics.md` gives each
criterion's check): `cargo fmt --all --check` and clippy with `-D warnings`
clean; `cargo test --workspace --features osmena-engine/glutin`: osmena-core
383 passed, osmena-chrome 345 passed and 7 ignored, osmena-shell 327 passed and
3 ignored (332 passed with `osmena-shell/test-hooks`), osmena-engine 7,
osmena-xtask 6. osmena's CI is green on macOS and Windows at `a98be7b` (run
47146449406). Nautilus at `e10c884`, pinned to `a98be7b`, was pushed on the
owner's word and released as build 109 (CI run 47155479140: macos-15,
macos-15-intel and windows-2025 green, with the three package jobs and the
release); from that build on, the installed browser has its `diagnostics/`
directory. The scripted run (`nautilus/ci/diagnostics/run.sh` on the
`test-hooks` bundle built at Nautilus `f970354`: exit 0, `RESULT PASS`, 91
checks, no failure) left, per launch: `wedge` (show at 8 s, save at 10 s) an
input-wedge incident healed within the run and a saved report that lists it;
`panic` a panic report with its backtrace and phase, the browser going on to
its `--exit-after` and the profile reopened; `block` (20 s) a hang report on
disk before the block ended, with both samples by the exit; `kill` (`kill -9`)
a post-mortem 10.2 s after the kill, with no restart; `stall` (a 5 s block that
ends) a stall incident with its length, its phase and its sample. Measured
with no one at the keyboard: the plain bundle for 90 s on four busy sites,
with no extension and the default `RUST_LOG`, wrote 15,864 bytes in 306 lines,
none of them in the 80 s between its first 10 s and the quit; a test extension
hammering the bridge for 160 s wrote 64,512 bytes in 694 lines, about 4.3 lines
a second and about 1.45 MB an hour, 84% of it from the `log` source. One
unbuffered append of 160 bytes took a median of 0.96 µs (99.9th percentile
15.9 µs, worst of 200,000 3.4 ms).

**Not verified**: by hand, nothing. The checklist of twelve steps given to the
owner on 2026-12-03 has not been performed: (1) the chord on a page that takes
every key; (2) the chord in the keymap editor; (3) the panel worked by keys
alone; (4) its four actions (the pointer test, Save, Copy, Show folder); (5)
Reset input; (6) full screen; (7) the View and window menus; (8) a real
right-click menu and the release after it; (9) a page that stops responding,
Wait; (10) the same page, Stop; (11) a clean quit by Cmd+Q; (12) a profile
reopened after an induced panic, by eye. Also not seen: the run log's size in a
run with a person at the keyboard (the figures above are from runs with no
one at it). A panic in an engine's own callback has not been run. The status
area's geometry was measured in the test rig (egui's layout), not on a
display, and the closing rule has not been seen by forcing a fault in a real
window's teardown. A real wedge healed after a real menu or dialog, and a
pointer-starved report on a real pointer, have not been seen: the scripted
runs have no pointer. Windows code (the watcher's job-object breakaway, the
stubs in `diagnostics/system.rs`, the Windows chord) is checked by CI only:
CI built, tested and packaged it on both systems at `a98be7b` and for Nautilus
at `e10c884` (run 47155479140), and no browser has been run there. Paladin,
the other browser, is not built against this osmena.

**Left, and known**:

- An engine's own text (a crash reason, an engine error) reaches the journal
  as the engine wrote it, and nothing checks it for an address.
- A guest reopened after a fault loses its windows: a guest writes no
  session, so the reopening has none to restore.
- Notices stack: a notice shown is kept with the next one after it, all
  cleared by one dismiss, with no limit on their number. A run of faults
  makes a long status area; the status area shows at most half the window's
  height and scrolls past that.
- A close that begins with a Quit writes the session once, at its start
  (`save_session_for_exit`, marked `session_final`); `shutdown` writes it only
  when no close did (the system's own quit, which has no Quit action). So a
  panic in `shutdown` after a Quit leaves the session of the close's start on
  disk; a panic in that session write itself leaves the last one the timer
  wrote.
- No bar in full screen: full screen draws the overlays only, not the
  strip or the bar.
- A panic outside a profile's turn still ends the process.
- A panic that reaches the boundary of a callback declared `extern "C"`
  aborts the process.
- A `Drop` that panics while a panic is unwinding aborts the process; nothing
  here catches it.
- The worst case from a wedge forming to its release on a beat is about
  the beat's second plus 150 ms.
- An engine that shows a page's context menu on mouse-down has that menu
  take the button's release, so every such menu ends with the window
  making the release itself. That is a line of the run log and no incident
  (the owner's decision, 2026-12-03; see the convention "A hold on the
  pointer is listed, checked and reset"). It has not been seen with a real
  pointer.
- File paths are recorded, in the run log and in every report (README,
  Diagnostics).
- An engine that logs an address with `{:?}` formatting may get past
  `scrub`: `scrub` ends an address at a quote, an apostrophe, an angle
  bracket or white space, so what follows an unencoded one of those is
  kept (`scrub`'s doc; README, Diagnostics).
- Core's finding-owner constants (`OWNER_CAPTURE` and the others) are
  private; the chrome keeps test-tied copies (`CORE_OWNERS` in
  `osmena-chrome/src/diagnostics.rs`), so a new owner is added in both.
- Pointer starvation and the capture's heal are macOS-only; elsewhere
  nothing is healed and no starvation is recorded.
- A stall's sample is taken only when one is due, so not every stall has
  a sample file.
- The run log grows by about 1.45 MB an hour while an extension talks
  constantly (a test extension, 160 s); ordinary browsing wrote 15,864 bytes
  in a 90 s run, and a long day of the extension's rate would be 10 to 15 MB,
  against the design's "a few megabytes a day". The place to change it is the
  recorder's rule for the bridge's two debug targets
  (`osmena-shell/src/diagnostics/logger.rs`, `records`); no real extension
  has been measured.

When the owner reports a freeze or a dead mouse, read the newest file in
`diagnostics/` in the brand's data directory (beside `profiles/` and
`updates/`) first: `~/Library/Application Support/Nautilus/diagnostics/` for
the installed browser. That is a `<time>-<kind>.md` report if the browser wrote
one (`panic`, `hang`, `pointer-starved`, `input-wedge`, `tab-crashed`,
`tab-unresponsive`, `engine-error` or `requested`), else the newest
`run-*-post-mortem.md`, else the tail of the newest `run-*.log`. The
directory's `README.md` says what each file is. The design's "Reading the
first report of the dead mouse" (`docs/design-plans/2026-12-02-diagnostics.md`)
says how to tell the three cases apart: events that never arrived, events
routed to the wrong place, events the page ignored.

The test plan, `docs/test-plans/2026-12-02-diagnostics.md`, records each
criterion's check; the hand steps it names are not yet performed.

## Status and handoff (2026-12-01, the bookmark popover's hang)

The owner's report: opening the bookmark dialog consistently makes the
browser unresponsive, whether the bookmark is then kept, removed or
cancelled.

The cause, read off the system's two hang reports of the installed
Nautilus (`/Library/Logs/DiagnosticReports/Nautilus_*.hang`, 2026-11-28
and 2026-12-01, the same stack in both): the main thread waiting for
egui's context lock inside `draw_bookmark_prompt`, under a
`Context::input` closure that called `Popup::is_any_open`. `input`
holds the lock for writing, `is_any_open` asks for it again, and the
frame never ends. It was there since the popover was written
(2026-10-30). The closure is `&&`-chained, so the second lock is asked
for only by a press outside the popover's rect: the page, the star,
the toolbar, a row of the group list below the popover's edge. Done,
Remove, Enter and Escape never reached it, which the tests and the
bundle both showed before the fix; what the owner called removing and
cancelling are presses outside (the star again, a click away).

What changed: `draw_bookmark_prompt` asks `Popup::is_any_open` before
the popover is drawn and outside any closure (the convention "A
closure handed to egui's context"). A scan of every such closure in
the workspace (54) found no other that goes back to the context. And
one more defect on the way, in the bookmarks bar: `bar_drag` waited
for any button to go up anywhere, so a chip's drag that ended with no
release moved the bookmark at the next click; it now lives by egui's
hold (`bar_chip_id`), as the convention on bookmarks says.
`chrome/bookmark_tests.rs` is new; `drag_tests.rs`'s `Rig` is shared
with it, shows the bookmarks bar on request, and hands a
`ShowPrompt` to the chrome as the shell does. No trait, command or
setting changed: the browsers only move their pins.

Verified: the workspace's tests (659, 8 ignored), clippy with `-D
warnings`, `cargo fmt --all --check`. Before the fix, the three tests
that press outside the popover failed with egui's "Failed to acquire
RwLock read after 10s. Deadlock?" and the four that do not passed; the
two tests of a chip's lost drag failed with a `MoveBookmark` nobody
asked for, and the Escape one under the old rule. In Nautilus's bundle
on the Mac (Apple silicon), built against this checkout, on a scratch
`--data-dir`, with a temporary probe in `ProfileApp::about_to_wait`
(since removed) that sent `ToggleBookmark` and then `CursorMoved` and
`MouseInput` through `ProfileApp::window_event`, so through the
window's own pointer routing and egui-winit: Done kept the bookmark
and Remove forgot it, each written to `bookmarks.toml`; a press on the
page beside the popover closed it and kept the bookmark, for a
bookmark just added and for one being edited; exit 0. The same probe
on a bundle with the old closure stopped for good at that press and
was killed by a watchdog.

Not verified: a click by a real pointer (no Accessibility for scripted
ones on this Mac; the probe starts at winit's event, not at AppKit's);
the group list picked in the real window (the rig only); the star
clicked under the open popover in the real window (the rig only); a
chip's drag on the real bar; Windows and Linux (the code is shared;
nothing was run there); Paladin (not built).

Noticed and left alone, none of them a hang:

- Picking "New group…" does not give the new field the keyboard: its
  `request_focus` sits behind `!field.has_focus() && field.changed()`,
  which is never true.
- A click on the star while its popover is open closes the popover on
  the press and opens it again on the release (the page is bookmarked
  by then), so the star cannot close its own popover.
- `bookmark_anchor` is set by a right click on a chip and cleared only
  by the star's click or another prompt: a chip's menu dismissed with
  no pick, then the bookmark shortcut, opens the popover under that
  chip.
- The system's "disk writes" diagnostics for the installed Nautilus
  (eight in three days, up to 8.5 GB in four hours) have their
  heaviest stack in Chromium's own threads, not the shell's.

## Status and handoff (2026-11-29, a page's shortcuts first)

The owner's report: in Google Docs, Cmd+F opened the browser's find
bar and not the document's own find; an application's shortcuts should
replace the browser's once its page has loaded, as in other browsers.

The cause was the design, in two places. `route_key` made the press of
every keymap chord a command, so the page never got the key; and on
macOS the key did not reach the window at all, because the menu bar's
items carry the keymap's chords and AppKit offers a key-down to the
menus before the window.

What changed (the convention "A page comes before the browser" says how
it hangs together): `osmena-core` has `CommandKind::reserved`,
`EngineInfo::unhandled_keys` and `EngineEvent::KeyUnhandled`;
`osmena-chrome` has `routing::page_first`, `KeyRouter::hold_back` and
`left_alone`, and `keyutils::code_of`; `osmena-shell` has
`key_equivalents.rs`, the page-first branch of the window's key arm,
`BrowserWindow::key_left_alone` and the event's arm in
`ProfileApp::pump`. No trait of `osmena-engine` changed; an
`EngineInfo` literal needs the new field. Made on the branch
`page-first-keys` in a worktree (`.worktrees/page-first-keys/osmena`,
beside Nautilus's) and merged to `main` the same day at the owner's
word.

Verified: the workspace's tests, clippy with `-D warnings`, `cargo fmt
--all --check`; the routing tests failed before the code existed. In
Nautilus's bundle on the Mac (Apple silicon), built against this
branch, on scratch `--data-dir`s, with a temporary hook in the shell
(since removed) that sent real key events through `-[NSApplication
sendEvent:]` from inside the process, so through AppKit's key
equivalents and winit: on a local page that ignores Cmd+F, the log has
the chord kept from the menu bar, the page's key-down and key-up, the
engine's "left KeyF alone", and the capture shows the find bar open; on
the same page cancelling the key-down, the page's handler ran, nothing
was reported, no find bar opened, and a plain F typed afterwards (left
alone) opened nothing either; Cmd+T on that page opened the Launch
Panel and the page saw no key.

And by the owner's hand in that bundle, signed in to Google on a
scratch profile (a scripted sign-in is stopped by Google's "I'm not a
robot" check, which was left alone): Cmd+F in a loaded Google Docs
document opened the document's find; the log has the chord kept from
the menu bar and no key left alone.

Not verified: Cmd+F while a document is still loading (expected to
open the find bar, the page having no handler yet; nobody caught it).
The second press that a document editor lets through. A chord with no Cmd (a
rebound F5) through the claim. A side panel's page taking a key. A
rebound keymap picked up when the window regains the keyboard. Two
profiles with different keymaps. Windows and Linux, where no menu is
in the way and only the router's part applies: nothing was run there.
Paladin: not built; it needs `unhandled_keys: false` in its `INFO` when
its pin moves, and keeps the old behaviour until it reports.

Left, and known:

- A page that cancels a key and does nothing visible leaves no way to
  the command by that key (the menus still have it). The owner's idea
  of noticing a page that takes the browser's shortcuts and asking at
  its first load is not built; `left_alone` never being called for a
  held command is where such a notice would start.
- A pick of a keymap command from the menu bar with the pointer still
  runs the browser's command at once, which is right; only the key is
  the page's first.
- The command runs a round trip to the page later than it did. Not
  measured; not noticeable in the runs.
- A page that hangs never answers, and its held commands never run
  (the reserved ones do).
- The Edit menu's chords still go the older way (the menu bar takes
  them, the engine sends the page the key): two mechanisms for one
  idea, which could become one.

## Status and handoff (2026-11-29, an extension's shortcut off)

The owner's report: an extension's suggested shortcut (a password
manager's Ctrl+Shift+X, Cmd+Shift+X on macOS) took the key from the
page, where it is strikethrough in a document editor, and nothing
could turn it off.

What changed: `osmena-core` has `ShortcutsOff` (`extension.rs`),
`Settings::extension_shortcuts_off`, `Command::SetExtensionShortcut`,
and `ShortcutVerdict::Off` behind a third argument of
`shortcut_verdict`; `osmena-chrome`'s `input::extension_chords` takes
the setting and filters; `osmena-shell`'s settings window draws a
checkbox per shortcut that has keys (`draw_extensions`,
`shortcut_line` for the lines without one, the first column 270
points wide for the reason to fit behind the switch) and
`BrowserWindow` passes the setting when it gathers the chords. A row
now reads keys first (it read "what: keys"), after the review found
that a long description cut the keys away. The
shell's tests compile the chrome's `raster.rs` by path (`lib.rs`) for
`sheet_of_the_extensions_section`, which is why the rasteriser's own
tests are `osmena-chrome/src/raster_tests.rs`: inside `raster.rs` they
would run in both crates. No trait of `osmena-engine`
changed. Made on the branch `shortcut-switch` in a worktree
(`.worktrees/shortcut-switch/osmena`), not merged, not pushed.

Verified: the workspace's tests, clippy with `-D warnings`, `cargo fmt
--all --check`; each new test failed before its change. The section
was looked at in the sheet, light and dark (Shell swatch, two pixels
per point), every case it draws: a shortcut off with its "Off" line,
one on, one the keymap holds and one another extension holds with
their "Not active" lines, a command with no keys, a description
longer than the column (cut with an ellipsis after its keys), and a
disabled extension whose shortcut is off.

Not verified: anything in a real browser, since neither browser pins
this revision yet. So nobody has pressed the key: that Cmd+Shift+X
reaches a page's editor once the shortcut is off, that the checkbox
takes a click in the real window and the file is written, that a
second window routes by the new setting at once (it reads
`browser.settings` on every key, so it should). Windows and Linux:
nothing was run there.

Left, and known:

- The engine still tells the extension its shortcut is assigned
  (`chrome.commands.getAll`), so an extension's own options page may
  show keys that do nothing here.
- In the dark theme an unchecked box is faint on an unstriped row, as
  "In toolbar" unchecked already was; the "Off" line under it says
  what the box does not.
- `Command::UninstallExtension` unpins but leaves the switch, by
  design: a reinstall finds its shortcut still off.
- The keys cannot be changed, only switched off: remapping an
  extension's shortcut is not in this change.

## Status and handoff (2026-11-27, tab dragging)

The owner's report: on macOS (Nautilus) tabs could not be dragged, and
dragging should be better than it was: folders, tear-off, a drop
between another window's tabs.

The causes, as the investigation found them. The probable main one:
the transparent title bar a frameless window keeps on macOS lies over
the upper 28 points of the strip, and winit's content view answers
`mouseDownCanMoveWindow` with `NSView`'s default (yes, for a view that
is not opaque), so a press on most of a tab moved the window and egui
never saw a drag. Then four in the chrome: a drag died on any frame
that saw the pointer gone (`CursorLeft` is an event of its own); a
chip sensed only clicks; Escape did nothing (egui dropped its own
drag on it, which the tab took for a drop); and the hold was measured
in points on the tab's old width, from where the pointer had got to
when the press became a drag, so a tab that grew as it became the
active one rode off-centre.

What changed, by file (the convention bullets "A drag of tabs is one
state" and "The native window is asked" say how it hangs together;
the CHANGELOG has an entry for each):

- `osmena-shell/src/titlebar.rs` (new): `keep_presses`, which
  `BrowserWindow::open` calls on macOS for a frameless window after
  `create_window`. `window.rs`: `DroppedTabs` (carrying `TornOff`),
  `take_tab_drop`, `strip_drop_index`.
- `osmena-shell/src/tab_drop.rs` (new): `tab_drop_target` (over
  `WindowFrame`s, `under_point`, `drop_destination`), `frontmost`,
  `note_focus`, `recorded_corner` (`PositionCorner`), `torn_off_screen`,
  `torn_off_place` (over `TornOff` and the `Screen` under the drop).
  `app.rs`: `tab_drop_command` over them, `screen_at`, `focus_order`.
- `osmena-chrome/src/chrome.rs`: `TabDrag` (`folder`, `held`, `grab`
  as a share, `grab_y`, `pointer`, `detached`, `origin`), `Held`,
  `Ride`, `StripPlaces`, `drop_drag`, `drag_scroll`; `strip_row`,
  `strip_tab` and `strip_folder` around them; `TabDrop::origin` and
  `folder`; `takes_every_key`.
- `osmena-core/src/command.rs`: `MoveTabsToNewWindow { tabs, place,
  folder }`, `MoveTabsToWindow { tabs, window, index, folder }`,
  `MoveFolder { folder, index }`; `move_folder`, `folder_to_carry`,
  `fold_arrived`. No trait of `osmena-engine` changed. Neither browser
  names these commands in its own code; both only need their pins
  moved.

Made on the branch `tab-drag` in a worktree
(`.worktrees/tab-drag/osmena` in the parent workspace), not merged,
not pushed.

Verified: `cargo test --workspace --features osmena-engine/glutin`
(614 tests, 7 ignored, after the third round: the six sheets and the location test; the
three reproductions of `chrome/drag_tests.rs` are un-ignored and
pass), clippy with `-D warnings`, `cargo fmt --all --check`. The
review's fixes (2026-11-27, the second round) each came with a test
that failed before its change: a drag ended by a focus loss or full
screen (`drag_tests.rs`), a drop over the source with another window
behind it (`tab_drop.rs`), a torn-off window's size and edge and
frame (`tab_drop.rs`), two folders of one name through a session and
a folder apart in a file (`command.rs`), and a tab moved to an index
as deferred, warming and blocked (`command.rs`). The review's third
round (2026-11-27, the placement and drop round): each new pure test
failed first (a function not yet written, or the minimized window's
assertion before its filter), and restored windows are placed as at
`da359c0` (checked by the diff of `BrowserWindow::open`; no test, as a
window needs a live winit one). The
rig in `drag_tests.rs` runs the real `chrome::draw` with pointer
events: a drag across a `PointerGone`, Escape, a crowded strip's
grown tab under the pointer, detach and re-attach, the detached drop
and its `origin`, the gap under a point of another strip, a folder by
its chip (expanded, collapsed, over another folder, a click still a
click, detached), the scroll both ways. In core: the place before
the open, the index and the folder rule in another window, a folder
as a unit and at a nearer end, a folder made again in a new and in
another window, a selection across folders. In Nautilus's bundle on
the Mac, built against this branch and started on a scratch
`--data-dir` with `--exit-after`: exit 0, no panic, the window
captured and its strip and page as they should be, and the line
`strip press 22 points under the top: lands on WinitView, could move
the window before: true, can now: false (the class of WinitView
taught to refuse)`.

Not verified, because no pointer can be scripted on this Mac (no
Accessibility permission) and nobody dragged: everything by hand.
Also the torn-off window's place on a real screen: the corner it is
placed by (its content corner on macOS, its outer one on Windows and
X11: `recorded_corner`), the frame offset taken from `inner_position`
less `outer_position`, a monitor of another scale under the drop, and
the window's size there. On macOS the monitor under a drop is found
from winit's physical coordinates, which are not one space across
monitors of different scales, so `screen_at` can pick the wrong monitor
or none (then the source's is used): not seen. Nothing was run on
Windows, X11 or Wayland for the placement, nor is a restored window's
placement there seen (it is `with_position` at creation again, as at
`da359c0`).
Above all that AppKit really leaves the press to the view now (the
hit test says so; no press was made); that the window still moves by
the grip and the empty stretch, which is now `drag_window` alone
where the title bar used to do most of it (see Left); the
double-click zoom; the traffic lights; a drag across a real window
edge; the new window's place on a real screen, on a second monitor,
at a scale other than the source's; the drop on another window's
strip; overlapping windows; two profiles' windows. Windows and Linux:
nothing was run there (the chrome and core changes are shared, the
shell's are plain winit).

Left, and known:

- `Window::drag_window` on macOS passes `NSApp.currentEvent` to
  `performWindowDragWithEvent:`, whose header asks for "the original
  mouseDown event". The chrome asks for the drag on
  `drag_started_by`, a few points into the movement, and the shell
  acts after the frame, so the current event is by then a
  mouse-dragged one (or whatever arrived since). Nobody has seen
  it work or fail here: before this change the title bar took nearly
  every press on the strip first. It is now the only way the window
  moves, so it is the first thing to try by hand. If it fails, ask
  for the drag on the press (`is_pointer_button_down_on`) instead of
  on `drag_started_by`.
- The method is added to winit's class, so every winit view in the
  process answers no, the settings window's and a system-framed
  browser window's too. Their title bars are above the content and
  never asked it; nothing of theirs should change, and nothing was
  seen to.
- A tab that changes window is recreated at its URL: the page
  reloads, its history and form state are lost (the engine contract
  has no way to hand a page to another window).
- The window that takes dropped tabs shows no gap while the drag is
  over it: it does not know of a drag in another window. The tabs
  land at the gap all the same.
- Dragging every tab of a window: over the window itself nothing
  happens; anywhere else they still get a new window (now at the
  drop) and the old one closes, pages reloaded. Chromium moves the
  window instead; not in this change.
- On Wayland `inner_position` fails, so `take_tab_drop` gives nothing
  and a tab let go off the strip does nothing, even inside its own
  window (README, the limits of tab dragging).
- `frontmost` goes by the keyboard's history, not the screen's
  stacking: a window raised without being given the keyboard is not
  seen as in front.
- Out of the window the dragged tabs cannot be drawn; a note at the
  window's edge ("Move 2 tabs") stands in for them.
- Pre-existing, not changed here: on macOS a window with the system
  title bar comes back a title bar lower each restart, since its place
  is saved by its outer corner and `with_position` takes its content
  corner there (as at `da359c0`). Also in README, session restore.

## Status and handoff (2026-11-22)

The owner's report: the profile avatars "got made too complicated" with
the palettes, the Refresh icon "is busted and has been for a while",
and the solid puzzle piece is odd beside the outlined star; review all
the icons, restore the whale of before the palettes, make new assets.

What was found, looking at the chrome's own pixels: the avatars since
`65fe67a` were the current Noto Emoji's thin outlines, grey mush at the
toolbar's 13 pixels, where the font before it (egui's old Noto Emoji)
had drawn solid shapes; Reload was an arc of 288 degrees with a corner
drawn at its start, so a ring with a tick; every stroked glyph of 1.5
or 1.6 points lay across two rows of pixels; the Launch Settings' gear
read as a sun; the find bar's arrows were characters from a fallback
font.

What changed (the convention "A glyph is a drawing" says how it hangs
together): `icons.rs` and 17 drawings under `assets/icons`; 65
drawings under `assets/avatars` (the whale lifted from egui's bundled
`NotoEmoji-Regular.ttf`, the other 64 new); `tools/glyphs/build.py`;
the two fonts; `theme::ICONS` and `theme::drawings`; `paint_avatar`
on the pixel grid at `AVATAR_GLYPH`; `popup_glyph_button`; the
painters `nav_glyph`, `paint_star`, `cross`, `globe`, `magnifier`,
`sparkles` and `gear_shape` are gone; `raster.rs` and `sheet.rs`
(test-only).

Verified: `cargo test --workspace --features osmena-engine/glutin`
(551 tests, 7 ignored, the six sheets among them), clippy with
`-D warnings`, `cargo fmt --all --check`. By eye, in the sheets (the
real `chrome::draw` rendered in software at one pixel per point, and
the icons also at 1.25, 1.5 and 2): the toolbar light and dark on two
swatches, the find bar, the Launch Panel, the profile dialog on each
of its three tabs, every avatar at the three sizes the chrome draws.
And in a debug Nautilus built against this checkout on Windows at 100%
scale, started on a scratch `--data-dir` whose `settings.toml` named
the whale and captured with `PrintWindow`: the toolbar as the sheets
have it, pixel for pixel to the eye (the arrow, the outlines, the
whale on its disc).

Not verified: macOS; a scaled display in a real browser (the sheets
only); the avatars on every swatch (two were looked at); the
glyph buttons' hover discs, which need a pointer; the downloads
popover and the status line's dismiss with the new close glyph by eye
(the same button as the find bar's, which was looked at).

Looked at and left alone: the application icons, which are the
browsers'. Each browser's 16-pixel icon is weak (one a hairline spiral
in a wide margin, the other detailed line art); `osmena-xtask` renders
every size from one SVG, so a simpler drawing for the small sizes
would need a second source there. The bookmarks bar's "▾" and "»" and
the zoom popup's "−" and "+" are still characters.

## Status and handoff (2026-11-19, one process)

The owner's report: on macOS each Nautilus profile was an application
of its own, so Cmd+` could not move between profiles. The cause was
the design, a browser process per profile (`process::open_in_profile`).
Now an engine that can (`EngineInfo::profiles_in_process`) has every
open profile in one process; the convention bullet "A process hosts
profiles" and the README's "Profiles and processes" say how. Nautilus
does; Paladin cannot (Servo's options are the process's) and keeps the
old shape, which is the same code as before behind the flag.

Made on the branch `single-process` in a worktree beside Nautilus's and
Paladin's (`.worktrees/single-process/` in the parent workspace) and
merged to `main` on 2026-11-20 at the owner's word; both browsers pin
that commit in the same change set.

What changed, by file: `shell.rs` (new: `Shell`, the application
handler, with what `App` held for the process), `app.rs` (`App` became
`ProfileApp`, one open profile; `Request`, `Shared`), `load.rs` (new:
`run`'s reading of a profile, reused for profiles opened later),
`instance.rs` (new: the single-instance lock and handoff), `lib.rs`
(`run`, `StartEngine`, `CliArgs::profile` as an option, `--data-dir`),
`profiles.rs` (the open-profiles list, the shared engine data on
delete, the sweep, retired names), `update.rs` (`install` takes the
relaunch arguments), `launch/mod.rs` (answers carry their profile),
and in core `EngineInfo::profiles_in_process`,
`Profile::shared_engine_dir` and `shared_engine_data`.

Verified: `cargo test --workspace --features osmena-engine/glutin`
(541 tests, one ignored: the lock and handoff over a real loopback
port, a wrong token refused, a stale file claiming nothing, the token
file's mode; the open-profiles list; deletion with the shared data;
the sweep and the names not reused; the shared directories), clippy
with `-D warnings`, `cargo fmt --all --check`. In Nautilus's bundle on
the Mac (Apple silicon), built against this branch, every launch on a
scratch `--data-dir`, judged by logs, exit statuses and the window
list (`CGWindowListCopyWindowInfo`, owner pid):

- A start on the default profile and a later start with `--profile
  work <url>`: the second exited 0 at once, the first logged "another
  start handed over" and opened the profile; two windows, one pid,
  both `running.pid` files naming it; a later start with no arguments
  opened a new window in the profile in front. `--exit-after` logged
  the tabs of both profiles and both closed; exit 0; no process left.
- The two profiles kept their own `localStorage` and cookie on the
  same site, across two runs.
- With a temporary scripted hook in `Shell` (since removed): a second
  profile opened, closed (the first kept running) and opened again; the
  first closed with the second left; a guest opened and closed twice
  (the second named `guest-2`, nothing of either on disk after the
  exit); a profile that was not open deleted, its shared data with it;
  the only open profile deleted, the default one opening in its place.
- A start with no `--profile` after a quit of two profiles: with
  `--restore` both came back with their windows; without it only the
  one that had been in front (the other does not restore its windows).

Not verified: Cmd+` itself and anything else by hand (no Accessibility
for scripted keys on this Mac: the windows are one process's, which is
what the cycle needs, but nobody pressed the key); the menu bar
following the profile in front, by eye; a menu-bar pick landing in the
right profile; Quit by Cmd+Q or the Dock with two profiles (the same
`Command::Quit` and `exiting` paths, reached here by `--exit-after`);
the quit guard with downloads going in one of two profiles; a link
from another application with two profiles open; the settings window
of one profile while another is open; tab drags with two profiles'
windows on screen (a drop on another profile's window is expected to
make a new window in the tab's own profile); the update's restart
(`--restore` with no `--profile`); Windows entirely (the lock, the
loopback handoff and `--data-dir` are plain `std`, the PowerShell
relaunch line changed shape). Paladin, the engine with the flag off:
type-checked, linted, and a debug build run as two processes on two
profiles at once, each loading its page and exiting 0, with no lock
and no list written; its "open in another profile" was not clicked.

Known and left: a start that names no profile opens only the profile
that was in front unless the others restore their windows, as Chromium
does; two starts in the same instant both find the lock free only if
the system's lock is broken, so that race is not handled further; the
`Request::QuitAll` list is written before each profile's own guard
runs, so a Quit that one profile's download prompt cancels leaves the
list naming them all until the browser does quit (it is rewritten
then). Open item 2 (an integration test of the shell with a fake
engine) would now have real work to do: `Shell::after_turn`,
`carry_out` and `reap` have no unit tests, only the runs above.

## Status and handoff (2026-11-19)

Ten improvements the owner listed, ranked by RICE and made one commit
each, in that order (the convention bullets on the strip, tab widths,
the recording mark, the Launch Panel and zoom say how each hangs
together; the CHANGELOG has an entry for each):

1. `be55e71` the Launch Panel opens a typed address as typed.
2. `424227d` its completion leaves off the query and the fragment.
3. `256d829` the strip's "+" outside the scrolling tabs, and the drag
   area with its grip.
4. `<select>` not opening: reported for Nautilus on macOS, where it
   could not be reproduced from here (it opens on Windows). Nothing
   changed in osmena; Nautilus's handoff of the same date has what is
   known and how to tell. Closed 2026-11-22 in Nautilus: it needed a
   second window open, on any system (Nautilus's C15 and its handoff
   of that date).
5. `6f93c29` Shift twice turns the field from searching to asking.
6. `065d669` the field's icon: favicon, magnifier or sparkles.
7. `fcaf015` the recording mark (`EngineEvent::MediaCaptureChanged`).
8. `4ba5199` tabs down to 40 points, the active one at 64, animated.
9. `3873193` the fade at a scrolled end of the row.
10. `5ceac60` a touchpad's pinch zooms the page.

Both browsers pin `5ceac60`, each change adopted in a commit of its
own. Nautilus reports the capture from CEF's `on_media_access_change`;
Paladin reports none (Servo does not say), so it shows no mark.

Verified: `cargo test` (531 tests, one ignored), clippy with
`-D warnings` and fmt after every change; CI green on `main`. By eye,
in a debug Nautilus built against this checkout on Windows at 100%
scale, captured with `PrintWindow`: 22 tabs with the "+" and the grip
in place right of them (3); "why", Shift twice, "is Sky" typed with a
capital, Shift twice, by scripted keys: the chip went Google, Claude,
Google, the row "Ask Claude" with sparkles and back, and the capital
toggled nothing (5); "gi" with GitHub's favicon in the field and the
sparkles while asking (6); a page calling `getUserMedia` with
Chromium's fake device, the dialog answered Yes: the engine logged
`media in use: MediaCapture { microphone: true, camera: false }` and
the tab drew the red dot left of its globe (7); 30 tabs at 40 points
with centred icons and the row fading out at its right end (8, 9);
two posted `WM_MOUSEWHEEL` messages with `MK_CONTROL` and no key held,
which is what Windows sends for a pinch: the zoom chip read 125% (10).

Not verified: anything on macOS (the `PinchGesture` path, the grip
and the drag area beside the traffic lights, the shell's macOS-target
clippy, which needs a C compiler this session did not have; CI's
macOS jobs compile and lint it); a real touchpad on Windows (the
message was imitated); the camera, and the mark going out when the
page lets go (unit-tested only); the mark on a collapsed folder's
chip by eye; the active tab's growth and the close control's fade as
motion (stills only, and in the 30-tab capture the active tab was
scrolled out of sight); the fade at the left end; a dark system
theme; dragging tabs of unequal widths by hand; the Launch Settings'
"Ask with" row by eye; Paladin (type-checked against `256d829`,
not run).

Observed and left alone: the strip does not scroll to bring the
active tab into view (opening 30 tabs leaves the last, active one off
the right end), which narrower tabs make rarer but not impossible; a
narrow inactive tab cannot be closed from under the pointer, by
Chromium's own rule, only with the middle button or once selected;
`youtube.com/watch?v=…` completes to `youtube.com/watch`, which is
what "leave off the query" means for a site that keeps the page in
the query (the full address is still among the matches).

## Status and handoff (2026-11-17)

A page's request for the microphone or the camera (the convention
bullet above and the CHANGELOG's Added entry), made for Nautilus,
where a Twilio call failed with error 31401 because nothing answered
the request. Made on the branch `fix/media-permission` in a worktree
and merged to `main` the same day; Nautilus adopts it in the same
change set.

Verified: `cargo test` (the grants, the question's words, `apply` and
`dispatch` for a request, an allowed origin, a refusal, a warming tab
and a tab that is gone, the dialog's result mapping), clippy with
`-D warnings`, fmt; and in Nautilus's bundle on the Mac with the real
headset microphone: the sheet on the window with the brand's icon,
Allow clicked by the owner giving the page a live track, a second
request from the same origin granted with no dialog, and a refusal
(scripted through a temporary hook, since removed) giving
`NotAllowedError` and asking again at the next request.

Not verified: Block by a real click, the camera, the dialog on
Windows (Yes and No there; never shown), two requests from two tabs
at once (the second dialog follows the first), a request from a tab
that is not the active one, Paladin (not built: it reports no such
requests, and the new `TabHost` method is defaulted). Not done: a
place to see or revoke what was allowed (quit forgets it), allowing
for longer than the run, the system's own permission (macOS asks for
the microphone itself the first time, per app signature).

## Status and handoff (2026-11-16)

Alt codes on Windows (the convention bullet on text with no key event
of its own, and the CHANGELOG's Fixed entry). Verified: `cargo test`
(three new tests of `AltCodes`), clippy with `-D warnings`, fmt, and a
debug Nautilus built against this checkout, driven with `keybd_event`
(Alt held, the keypad's digits, Alt released): a page's textarea
received `a`, U+2014, `b`, U+E9 for a, Alt+0151, b, Alt+0233, read off
the title its `input` handler set; the address bar showed `x—y` in a
capture. Not verified: the settings window's fields and a prompt's by
hand (the same `Event::Text`), Paladin (not built; its `ImeCommit` is
Servo's composition end, never tried without a composition), the
macOS-target clippy pass (no stand-in C compiler for `ring` in this
session; the module is plain Rust off Windows). Not done: the emoji
panel (Win+.) and IME text for pages, which winit also drops or never
sends while egui has IME off (open item 3).

## Status and handoff (2026-11-08, night)

The Launch Panel's field completes an address ahead of the typist (the
Launch Panel bullet under Conventions, and the CHANGELOG's Added
entry). `osmena_core::completion` ranks the pages whose address starts
with the typing by visits, then the shorter address, then recency,
with a never-visited bookmark last; the chrome's `Launcher::completion`
holds the pick, `address_field` fills the field and selects the rest
(`select_range` in chrome.rs), works the completion out again on any
change that is not a deletion (Backspace, Delete, a cut) and drops it
once the typing holds a space. `Head` is what the field stands for
and is drawn as the dropdown's first row (`head_row`: the completed
page through `suggestion_row`, the typed address with the globe, or
the words with a small magnifier and "Search <engine>", through
`action_row`) and opened by Enter when no match is picked; the
matches follow under a `hairline`; the engine's name fades in as a
chip at the field's right end while the text is a search (the field's
right margin grows to keep the text clear of it; egui margins are
`i8`, so the name is cut at `CHIP_MAX_CHARS`). `magnifier` takes its
radius now.

Verified: `cargo test` (401 tests, one ignored: the three new ones
cover the ranking by visits, the user's case kept, `www.` skipped
and matched, the typed slash kept, the scheme only after its colon,
a phrase and a word inside the address completing nothing, the front
page winning at equal visits, the bookmark as last resort), clippy
with `-D warnings`, `cargo fmt --check`; and by eye in a debug
Nautilus built against this checkout on Windows, light theme, driven
by scripted keys on a profile seeded with six history entries, with a
capture after each step: "gi" shows `github.com` with `thub.com`
selected in the tinted selection and the GitHub row lit at the top of
the dropdown, the two other matches under the hairline; Backspace
leaves "gi", the Google chip at the field's right end and a lit "gi
Search Google" row with the three matches under it; "t" completes
again; a space makes it a search; "do" completes to the most visited
docs.rs page (5 visits, a deep page, since the root was never
visited); Down picks Example Domain (its address in the field, the
head row unlit); Up brings the completion and its selection back;
Enter opened the docs.rs page in a new tab. The debug run exited
cleanly on close.

Not verified: a dark system theme; the chip and the selection against
other swatches (the probe profile had the default); Delete and Ctrl+X
by hand (the rule is the same code path as Backspace); a custom engine
with a long or empty name (cut at 14 characters, "Search" when empty,
by code only); Paladin (nothing it implements changed; its pin moves
with Nautilus's); macOS.

## Status and handoff (2026-11-08, evening)

The chrome refresh, after Thorium with Zen's softness (the brief is
`docs/prd/08-chrome-refresh.md` in the parent workspace; the theme and
Launch Panel bullets under Conventions say how it hangs together).
`Palette` gained `accent`, `selection`, `surface`, `card`, `hairline`,
`field`, `field_focus`, `hover` and `ink`; `theme::tint` lays the
accent and the popup surface over both egui styles, called every frame
by both windows and acting only when the colour changes. The toolbar's
Back, Forward, Reload and Stop are `nav_button`s (painted glyphs in a
disc that fills under the pointer, faded when inert); `icon_button_rect`
is a disc; the strip's "+" is `plus_button`; the address bar is a filled
pill with `ADDRESS_MARGIN` and `background_color(palette.field_at(
focused))`. The Launch Panel draws on its own surface with a fade and
rise (`ENTRANCE_SECS`, keyed off the frame the field takes focus), a
magnifier in the field, cards with no hairline, `layout` with per-kind
heights and per-row maxima, `drop_index` by the slots' rects, the
question tiles' caption at the card's foot, and Most visited as a shelf
of shortcut discs (`WidgetKind::TopSites` spans three columns).

Verified: `cargo test` (the tint sets both styles once per colour, the
grid's spans and per-row heights, a row as tall as its tallest tile,
the drop index, and a WCAG test holding the ink on the surface, card,
field, focused field and selection at 4.5:1 and the accent on the
surface and focused field at 3:1 for every swatch in both modes),
clippy with `-D warnings` on Windows and for osmena-chrome on the
macOS target, `cargo fmt --check`. By eye, in a debug Nautilus built
against this checkout on Windows (Shell swatch, light system theme,
captured with `PrintWindow` after scripted Ctrl+T and a click on the
gear): the toolbar's round painted buttons and filled address pill;
the panel on its cream surface with the Walnut ring on the lit field,
the magnifier, Weather | Ask Claude | Ask ChatGPT on one row with the
captions at the cards' feet, the shelf with one disc (the probe
profile's only site, drawn as its initial) and no hole; the matches
dropping down on the tinted surface; the Launch Settings with Google
and Fahrenheit lit in the tinted selection and the field unlit. The
settings window tints too but was not opened. A run that seemed to
exit on its own turned out to be the window closed by hand while the
machine was in use: `--exit-after 12` ran clean.

Not verified: a dark system theme by eye (the shades are reasoned and
contrast-tested only); hover states (the discs, the shortcut's close
control, the faded nav buttons' absence of a hover fill) since no
pointer was moved; a shelf of five sites with real favicons; the
entrance animation (a still capture); Paladin (not built: no trait or
shell interface changed, both browsers only bump their pins); macOS.
Observed and left alone: a tooltip of a toolbar button under a parked
pointer still shows over the open panel.

## Status and handoff (2026-11-08)

Added the blocked sites feature (see the convention bullet on blocked
sites above, and the README's bullet of the same name): a per-profile
list in `blocked.toml` keyed by registrable domain; the guard that every
user-started navigation passes through in `dispatch`; the block page the
chrome paints over `about:blank`, with its three lines; "Block on this
profile" in a tab's menu, with its prompt; and the settings window's
"Blocked sites" section between Bookmarks and Downloads. The engine side
of the contract is in place (`EngineEvent::NavigationBlocked`;
`Engine::configure_blocked_sites` and `TabHost::replace_with_blank`,
both defaulted). The Nautilus and Paladin changes in this change set
added the engine's before-navigate hook the same day (see the browsers'
adoption below). Without an engine hook, the model's own behaviour is
this: a link, script or redirect onto a blocked site is caught only by
the `UrlChanged` rule, which re-blocks the tab after the request has
gone out, and Back on a tab blocked in place stays on the block page,
because the default `replace_with_blank` pushes an entry.

Verified: `cargo test` (395 tests, one ignored: chrome 110, core 229,
shell 50, xtask 6), clippy with `-D warnings`, and `cargo fmt --check`.
The tests cover the reduction through the public suffix list
(subdomains, `co.uk`, IP addresses, `localhost`, punycode, host-less
schemes); the `blocked.toml` round trip and a missing or bad file; every
`dispatch` flow (the typed address, a new tab, a search, a question, a
restored tab waking on the block page without being warmed, the
close-tab wake, the reload re-roll, the prompt's distinct sites,
blocking across windows, deferred tabs only marked, an already blocked
site changing nothing, and unblocking sending tabs back with the list
configured first); the `apply` rules (the engine's blocked navigation,
the blank page behind a block page, Back clearing it, a URL change onto
a blocked site re-blocked); the tab menu's entry and its enabled rule;
the prompt's words and answers; the block page's sizing rule and its
drawing at narrow and wide rects; a WCAG contrast test of the block
page's three lines against the painted mesh, across the swatches (floors
3:1 and 4.5:1, the worst cases 13.06 and 8.90 on light, 8.47 and 6.66 on
dark); the strip's gradient mesh, asserted byte-identical to its state
before the refactor; the settings field's parser and its notice; and
that an open prompt takes every key.

Verified by hand in a debug Nautilus built against this checkout on
Windows, by scripted input, twice: once after the block page landed and
again after the settings section and the Escape fix. The tab menu's
"Block on this profile" is enabled on example.com and disabled on
about:blank in a new window. The prompt reads "Block site" with its
words, a red Block and Cancel; Cancel and Escape add nothing. Escape
failed on the first run, because a buttons-only prompt left egui without
keyboard focus, so the shell never sent it the key; the
`takes_every_key` change fixed it and the re-run passed. Block turns the
page into the gradient with one of the three lines, the site line and
the settings hint; the address bar keeps `https://example.com/`; the
strip title is the address, with no favicon. Clicks on the page and
plain keys do nothing, and Ctrl+L focuses the address bar. Reload
re-rolls the line (twice in the run). The line fits one row at 420 px
wide. A typed `example.com/other` is blocked at once, with exactly one
`load started` (about:blank) in the log. A second tab navigated onto
example.com is blocked, and Back returns it to example.org with the page
cleared. `blocked.toml` holds `sites = ["example.com"]`. The look was
checked in the default, "wine" and "blush" swatches: the colour fades
out above the big line, and the three lines stand on the toolbar's fill.
In the settings window, the section reads "No blocked sites." when
empty; junk gives the red "Not a site."; `https://WWW.Example.COM/x`
adds `example.com` and blocks the open tab at once; a duplicate leaves
`blocked.toml`'s modification time unchanged; `news.bbc.co.uk` and
`127.0.0.1` list as `127.0.0.1`, `bbc.co.uk`, `example.com`; Remove
unblocks without a question and the tab returns to example.com on its
own; `blocked.toml` lists the other two. Ctrl+Q exited cleanly on every
run. A profile whose `blocked.toml` reads `sites = 3` logged the warning
and started normally (checked when the blocked.toml loader landed).

Not verified: macOS; a held key across the moment a block page appears;
the Block button by click (Enter was used); a resize by the window
border (`SetWindowPos` was used). Observed and left alone: a rejected
entry keeps its text in the field, as the extensions field does; the
Remove buttons sit a pixel or two below their row labels, the grid the
extensions section uses; CEF logs "Timeout of new browser info response"
after a block load, which has not been traced.

Known limitation, recorded in the README's TabHost bullet: Forward after
Back from a block page lands on the bare `about:blank`.

Both browsers adopted revision a5fc846 on 2026-11-08, each on its own
`main`. Nautilus cancels a main-frame navigation to a blocked site in
`on_before_browse` and reports `NavigationBlocked`, and swaps the tab's
entry for `about:blank` through `location.replace`. Paladin denies a
navigation in `request_navigation`, frames included since Servo does not
name the frame (its S15), and swaps the entry through
`evaluate_javascript`. Both were checked by hand on Windows with
scripted input: a page script's link to a blocked site was refused
before any request for it (Nautilus logs `blocked navigation to
https://example.com/`, Paladin the same line), the tab menu's block
replaced the page, Remove returned it, and Back went to the page before.

Not verified in Paladin: a redirect onto a blocked site (it reaches the
model's `UrlChanged` rule, S15), an `<iframe>` onto one by hand,
DevTools on a blocked tab; macOS in either browser.

Two follow-ups are open. `apply`'s blank-page exemption compares the
exact string `about:blank`, so a URL change to `about:blank#x` on a
blocked tab clears the block; it should match the scheme and path and
ignore the fragment, with a test. A typed `view-source:https://<blocked
site>/` is exempt from the guard and from both hooks by AC1.4 and AC5.2,
so the engine fetches the blocked site to show its source; whether
`site_for` should refuse it is a design decision still open.

## Status and handoff (2026-11-06, evening)

Restored tabs are warmed: after a session restore the deferred tabs
load one after another in hidden engine tabs, half a second apart in
strip order, each let go once its page has loaded and reported its
favicon (`App::tick_warms` in osmena-shell; `WARM_SPACING` 500 ms,
`WARM_GRACE` 3 s after the load with no favicon, `WARM_LIMIT` 20 s).
The model side is `Tab::warming`, only ever set with `deferred`:
`show_tab` shows rather than creates a warming tab, `close_tab` and
`close_window` close its engine tab, `apply` counts a warming tab's
load as no visit and ends the warm on `TabClosed` or `TabCrashed`
(`command::end_warm`). Before its turn a restored tab shows the icon
on disk for its site (`App::warm_tabs`). Verified with the debug
Nautilus on a six-tab session: the five warms started 0.5 s apart,
four ended in under a second with title and favicon, example.com (no
favicon) after the 3 s grace, and the strip showed every icon; the
run wrote the five icons to the profile's `favicons/`. Paladin was
not run; its `close_tab` unregisters the webview before Servo
reports it closed, so no `TabClosed` echoes back either.

Tab titles centre by the band from a capital's top to the baseline
(`TEXT_BAND` is "H", not "Hg"): with descenders counted in, the
capitals sat a pixel or two above the favicon's middle. Measured off
a capture of the same build: capitals on rows 19–27 against a 16-px
favicon on 15–30, half a pixel below its centre, which is as close
as an 8-px cap height gets.

## Status and handoff (2026-11-06, later still)

CI had been red since "the weather tile follows this device", for two
reasons neither of which a Windows checkout shows: on macOS clippy
read the `match` in `locale.rs`'s test as a `single_match`, because
the `None` arm is empty once its `#[cfg(windows)] panic!` is compiled
out; and on Windows the job hit the 30-minute cap because
`launch::location`'s test waited on `RequestAccessAsync` for a consent
prompt no runner can answer (the log says "has been running for over
60 seconds", then nothing). Both fixed. Platform-conditional code
needs its other arm linted: the recipe that found the first is a
scratch crate holding a copy of the module with `#[cfg(windows)]` and
`#[cfg(not(windows))]` rewritten to two Cargo features, clippied with
only the non-Windows one on. It reproduces CI's error on the old file
exactly, so a clean run means something; `cfg(all())` as the stand-in
does not work, since clippy lints that as `non_minimal_cfg`.

Units nobody has chosen follow the country the tile is showing (see
Conventions), which is what covers a system with no locale to read:
macOS from the Dock, some Linux sessions. Verified on Windows by
driving the debug Nautilus against a profile whose `settings.toml`
names no units: the forecast went out as `temperature_unit=fahrenheit`
with nothing stored, the tile drew 67°F in New York, the Launch
Settings lit "Fahrenheit (°F)", and nothing was written to the file.
Not verified by hand: a device in a Celsius country (the resolution
is unit-tested both ways), and the named-place branch end to end.

## Status and handoff (2026-11-06, later)

Fahrenheit and Celsius now have a labelled row of their own in the
Launch Settings ("Temperature", the two named in words), where they
were two bare degree signs under the weather place that did not read
as a control. The default they start from was wrong on Windows:
`Units::for_locale` was fed `LC_ALL`/`LC_MESSAGES`/`LANG`, which
Windows never sets, so every fresh profile measured in Celsius
wherever it was. The shell reads the locale from the system
(`locale.rs`, `GetUserDefaultLocaleName`) and hands it to the model
before any profile loads. Verified on Windows by driving the debug
Nautilus with a fresh profile: `en-US`, and the tile opened on 67°F,
H 69 L 61; clicking "Celsius (°C)" refetched and drew 19°C, H 20
L 16, with the second Open-Meteo call in the log. Not verified: the
locale on macOS and Linux (both still read the environment; a Mac
bundle started from the Dock has none and would need `NSLocale`).

## Status and handoff (2026-11-06)

The weather tile follows this device (see Conventions), with the
Launch Settings gear redrawn as a cog and two drawing faults in the
tile fixed (the cloud's overlapping translucent circles, the dangling
unit after the high and low). Verified: `cargo test`, clippy, fmt,
and the debug Nautilus built against this checkout on Windows, driven
to open the panel and captured with `PrintWindow`: the tile found
"New York City, New York" through the system and BigDataCloud and
drew 19°C with the drizzle glyph, the high and low; the log shows
both services answering 200. The gear and the cloud were judged from
magnified crops of that capture. Not verified: the refusal path by
hand (this machine allows location, so the "Try again" and place-field
branch was never drawn), a location that ages out, macOS and Linux
(where `location::current` is a stub that says so), and the Launch
Settings view's new rows by eye. One flake seen and not a bug: an
earlier run drew "Open-Meteo is having trouble; try again later" from
a genuine 5xx; `get_text` now logs every service's URL and status at
debug, which is how that was settled.

## Status and handoff (2026-10-19)

Added 2026-11-05 (night, on the branch `worktree-tab-presentation`,
not merged): the strip on the pixel grid with icons fitted to their
pixels (`favicon.rs`), Chromium's order as tabs narrow (`tab_layout`),
the title fade, the throbber and the globe, and the active tab open
into the toolbar with egui's panel separator off (see Conventions and
the CHANGELOG). Verified: `cargo test` (the resampler's identity,
premultiplied averaging and letterboxing, the layout rules, the edge
row), clippy, fmt, and a debug Nautilus built from a copy of its
source against this checkout, on Windows at 100% scale: twelve tabs
of 70 points show crisp centred favicons, no titles and the edge line
under them; the active tab's body meets the toolbar with no line;
example.com shows the globe; a page served slowly shows the turning
arc; five tabs of 165 points show titles fading out before the close
cross. Not verified: hover (no synthetic input was sent), a
fractional display scale (only the edge-row test covers its
arithmetic), the bookmarks bar and Launch Panel icons by eye, macOS,
Paladin (nothing it implements changed). To see the GL window in a
capture, `PrintWindow` with `PW_RENDERFULLCONTENT` on the window of
the started process works; `CopyFromScreen` shows whatever is over it.

Added 2026-11-05: the Profiles menu in Chromium's shape (the "Other
<brand> Profiles" heading, "Add <brand> Profile…", "Open Guest
Profile", "Manage Profiles…"; the Delete submenu gone), guest profiles
and the Manage Profiles dialog (see Conventions). Verified: `cargo
test` (the menu's three shapes, the guest marker and listing, the
dispatch of the new commands and the guest guards, `create_guest`
and the sweep with aged markers), clippy, fmt, and scripted runs of
Nautilus on Windows: a staged guest directory started with
`--profile guest --exit-after 10` shows "Nautilus – Guest", and the
directory is gone a moment after the exit (the first try showed the
in-process delete failing on a file Chromium holds until the process
ends; the detached helper now finishes it). Not verified: macOS and
its menu bar, the Unix helper, a real "Delete profile" of the current
profile through the same helper, and the menu and the Manage Profiles
dialog by eye unless the commit says otherwise. Later the same day the
"☰" button moved from the strip to the toolbar's right end, right of
the avatar (`menu_button`, strokes like the window controls).
Added 2026-11-03, from Nautilus's macOS reports (see its handoff for
the causes): the default browser (see Conventions), the modifier
keys' own flag (`keyutils::with_own_modifier`), the Dock left to a
bundle's icon (`icon::set_dock_icon`), and osmena-xtask's
`logo-macos.svg`. Verified: `cargo test` (the offer's commands, the
setting, the URL filter, the modifier flags, the macOS icon source),
clippy, fmt, and Nautilus's bundle on Apple silicon built against this
checkout: the status reads "No" with Comet the default, the Dock keeps
the bundle's icon, `open -a` with a URL loads it in place of the home
page at launch and as a new tab while running, an `.html` file opens.
Not verified: "Make default" and the system's question (it would
change the user's default browser), the bar and the settings section by
eye, Paladin (not built against this revision; nothing it implements
changed, but its pin moves with Nautilus's), the Windows build (no
Windows target here; the non-macOS branches are stubs, CI will tell).

Added 2026-10-31: the Launch Panel (see Conventions): the wide modal,
the field's dropdown over the tiles, the five tiles, the edit mode
with drag and remove, the Launch Settings, the Open-Meteo and Google
fetchers, `Brand::google_client_id`. Verified: `cargo test` (the
widget order and settings round trip, `top_sites`, the fetch policy,
the commands, the grid and drop index, the Open-Meteo and Drive
parsers on captured JSON, the PKCE vectors, the redirect parse, the
account file), clippy, fmt, and scripted runs of Nautilus on Windows
(the panel with the field focused, the matches dropping over the
tiles, Most visited with favicons, a place lookup, the settings view).
Not verified: the Connect click opening the consent tab (a Windows
Firewall prompt raised by a page load sat over the test window; the
listener's I/O has a loopback unit test), a real Google sign-in (no
client id was registered when this shipped; `docs/LaunchPanelOps.md`
in the parent workspace says how), the Drive list against a live
account, Paladin by hand (type-checked), macOS (the aarch64 clippy
pass is clean).
Known: the panel's scroll box is sized from the screen, so a very
short window scrolls the tiles rather than shrinking them.

Added 2026-10-30 (fifth): session restore (see Conventions). Verified:
`cargo test` (the file's round trip, the rebuild with deferred tabs
and folders, showing and closing deferred tabs, the crash offer),
clippy, fmt, and a scripted run of Nautilus on Windows: two tabs and a
moved window come back at the same place on the next start with the
second tab faint until clicked, when it loads; a killed run leaves the
offer bar on the next start. Not verified: the update restart's
`--restore` end to end, folders in a restored strip by eye, macOS, a
window on a monitor that is gone.

Added 2026-10-30 (fourth): downloads (see Conventions). Verified:
`cargo test` (the list's upserts, trimming and TOML, the commands, the
quit guard), clippy, fmt, and a scripted run of Nautilus on Windows: a
release asset served as an attachment lands in the configured
directory under its name, a second copy as "latest (2).toml", the
toolbar button appears, Ctrl+J opens the popover with both rows and
their sizes, `downloads.toml` records both as complete. Not verified:
pause, resume and cancel on a long download, the quit prompt, Open and
Show in folder (they spawn the system's programs), the folder dialog,
macOS.

Added 2026-10-30 (later still): page zoom (see Conventions). Verified:
`cargo test` (the steps, the site table, the fan-out over a host, the
reset, the default), clippy, fmt, and a scripted run of Nautilus on
Windows: Ctrl+= twice shows the 125% chip and a larger page, Ctrl and
the wheel step in and out, the chip's popover offers −, + and Reset,
a new tab on the same site opens at the site's level, Ctrl+0 resets
both tabs and forgets the site in `zoom.toml`. Not verified: Paladin's
`set_page_zoom` in a running Paladin, the settings window's "Page zoom"
by hand, macOS.

Added 2026-10-30 (later): find in page (see Conventions). Verified:
`cargo test` (the commands, the tab switch, the result folding, the
menus), clippy, fmt, and a scripted run of Nautilus on Windows: Ctrl+F
opens the bar, typing highlights the matches with the count, Enter and
Shift+Enter step with the active match turning orange, a miss reads
"No matches", Escape closes. Not verified: F3 while the field has the
keyboard, the macOS Edit menu entries, Paladin (whose engine reports
`find: false`, so the entries are disabled).

Added 2026-10-30: bookmarks (see Conventions): the star in the toolbar
and its popover, the bookmarks bar with favicon chips, overflow and
group drop-downs, the Bookmarks menu with import and export of HTML
bookmarks files and per-group rename and delete, bookmarks among the
address-bar and launcher suggestions, the favicon cache. Verified:
`cargo test` (the bookmark operations, the HTML round-trip with a
Chrome export, the merged ranking, the commands and prompts, the
menus, the cache), clippy, fmt. Not verified by hand yet: the popover's
placement under the star and under a chip, chip dragging, the "»"
overflow, the file dialogs on either platform, the bar on macOS.

Added 2026-10-29 (later): updates over the air (see Conventions). The
browsers' CI publishes a GitHub release per green push to `main` with a
`latest.toml` manifest (`ci/update-manifest.sh` in each browser); the
shell fetches it with `ureq` (rustls, platform trust store), downloads
the platform's asset, verifies it with `sha2`, and the chrome offers the
restart. Verified: `cargo test` (the manifest, the build order, the
commands, the menu entry), clippy, fmt, the macOS target check
(`cargo clippy --target aarch64-apple-darwin` with a stand-in C compiler
for `ring`), and a scripted run of Nautilus on Windows against a local
server: the check 15 s after start, the download and verification, the
pill in the toolbar, the click quitting the browser, the helper running
the (fake) installer with `/S` after the exit and relaunching the same
profile; a second run reused the verified download. Not verified: the
real NSIS installer in silent mode over a running install (its template
kills every `<binary>.exe`, then installs over the previous location),
anything on macOS (the bundle swap and `open -n … --args --profile`),
the settings window's Updates section by hand, the "Release notes"
button, and the release job itself before the first push.

What exists: the five crates, extracted in one day from Paladin and Nautilus,
both of which now build on them and pin the same revision. The repository is
public at <https://github.com/thomasmost/osmena>; CI (fmt, clippy, tests on
macOS and Windows runners, no engine needed) was green on every push.

Added the same day: frameless browser windows (the tab strip as title bar,
window controls, resize borders, a setting to restore the system frame),
Chromium-style default shortcuts with the new commands behind them (reopen
closed tab, tab 1–8 and last, home, full screen), the shortcut editor
in the settings window with `keymap.toml` persistence, and the extension
UI (puzzle menu, pinned actions beside the address bar, the Extensions
section of the settings window) over an engine contract Nautilus
implements and Paladin leaves at its defaults.

Added later the same day: tab folders (chip in the strip, drop-down
list, folder menu) and bookmark groups (`bookmarks.toml`, the window
menu's Bookmarks submenu), both reached from the tab context menu
through prompts drawn by the chrome.

Added 2026-10-20: the page's context menu (`PageContext` from the
engine, `menus::page_menu`, `PageCommand` back to the engine, `PageTools`
on `EngineInfo`), background tabs beside their opener and new windows
from a page's request, the address-bar search (`Settings::search`),
clipboard writes in the shell, and egui-winit's `clipboard` feature so
the address bar pastes from the system clipboard.

Verified 2026-10-20 with Nautilus on Windows, by scripted input on a
local test page: the link, image, text-field, selection, and plain-page
menus show the expected entries and shortcuts; "Open link in new tab"
adds a tab beside the current one without activating it; "Copy link
address" then Ctrl+V in the address bar pastes the URL; "Copy image"
puts the image on the clipboard; Print opens the system dialog; "View
page source" opens a `view-source:` tab; Inspect opens the developer
tools; address-bar text that is not a URL loads a Google search; Ctrl+Q
afterwards exits cleanly. Paladin builds and its tests pass against this
revision; its page menu was not run by hand. Not verified: the media
entries (no video was tried), spelling suggestions, "Paste as plain
text", Shift-click and middle-click on a link, the Search fields in the
settings window by hand.

Verified: `cargo test` (205 tests), clippy with `-D warnings`, formatting;
both browsers build against this revision; Nautilus on Windows launches
frameless with the controls at the strip's right end, opens the settings
window on `Ctrl+,`, captures a chord in the editor (New tab rebound to
`Ctrl+Y`), writes it to `keymap.toml`, and the new chord opens a tab;
with an extension installed and pinned, its icon and the puzzle button
appear in the toolbar and clicking the icon opens the popup under it;
the tab context menu shows the folder and bookmark entries, the folder
prompt prefills "Folder A", the chip appears collapsed with its count
and expanded with its tab after it, its drop-down lists the tab, its
menu opens, the bookmark prompt writes `bookmarks.toml`, and the window
menu has the Bookmarks submenu. Not verified: picking an existing folder
or group in a prompt, Rename, Ungroup, "Open all", the puzzle menu and
the settings window's Extensions section by hand, dragging and
resizing a frameless window by hand, Aero snap, full screen, the macOS
title bar style (nothing has run on macOS since the extraction), and the
browsers' manual checklists beyond launch.

Decisions, with reasons:
- Separate repositories, not a monorepo: Paladin's Servo build (60 git crates,
  a patch table, Servo's toolchain pin) must not be a cost of building Nautilus.
- Four crates rather than three tiers: `osmena-engine` holds the traits so an
  engine crate implements them without depending on egui or winit.
- Branding by injection: `Brand` and `EngineInfo` statics owned by the binary
  and the engine crate, passed by reference, no globals.
- Two page-paint paths, `PagePaint::Blit` (Servo) and `PagePaint::Frame` (CEF),
  both in one `BrowserWindow`; the frame path registers its texture with egui
  after the UI pass that created it (the painter is not reachable inside it).
- Licence MIT OR Apache-2.0 with "the osmena contributors" as the holder; the
  owner has not chosen a name. Nothing is published to crates.io; the names
  are free and the manifests are ready.

Added 2026-10-22 (later): the browsing history (`osmena-core::history`,
`history.toml`, 5000 entries, least recently visited evicted) recorded
in `apply`; the new-tab launcher in place of a blank page (`Ctrl+T` and
"+" open it; Enter, Up/Down, Escape, click outside); history matches
under the address bar. Verified: `cargo test` (the ranking, the arrow
pick, recording and persistence), clippy, formatting, and a scripted
run in Nautilus (see its handoff). Not verified by hand on macOS. Open:
the launcher has no bookmarks or open-tab matches yet, only history;
the history has no UI to browse or clear it.

Added 2026-10-22, from a review of click capture and the shell/page
boundary: pointer events carry the keyboard modifiers (the fix for a
link click turning into a download after Alt+Tab, when Nautilus kept the
Alt of the last key event), the pointer capture follows the tab that
got the press, held keys and buttons are released in the page on focus
loss, the folder drop-down closes on a page click and prompts are modal
(`ChromeState::popup_open`), the back and forward mouse buttons
navigate, egui's delayed repaints are waited for instead of redrawn at
once, `FrameRef::dirty` with partial texture uploads, and page focus
gated on the window's. Verified: `cargo test`, clippy, formatting, and
both browsers built against the revision. Not verified by hand: any of
it in a running browser; the Alt+Tab download path is the one to try
first (hold Alt, switch away, release, click a link).

Added 2026-10-26: profiles as the user sees them. The toolbar's avatar
button and the menu bar's Profiles menu share `menus::profiles_menu`;
the profile dialog (`chrome::draw_profile_prompt`) and the delete
confirmation are prompts like the folder and bookmark ones;
`osmena-shell::profiles` makes and deletes directories and keeps the
`running.pid` claim. Verified: `cargo test` (the slug, the siblings
listing, the dialog's prefill and answers, the menu), clippy, fmt, the
macOS type-check, and a scripted run in Nautilus on Windows (see its
handoff). Not verified by hand: the macOS menu bar's Profiles menu
(never run on a Mac), the delete-current-profile handover on macOS
(the directory is removed after `cef::shutdown`, which on macOS has not
been watched), and copying extensions from a profile whose snapshot
lists an unpacked extension (the store install fails and the engine
reports it). Known: two browsers sharing the default profile's
bookmarks each keep their own copy in memory and reload it on focus and
before adding; a change made in both within the same moment loses one.

Added 2026-10-28: the profile dialog's avatars come in two palettes,
`Avatar::PALETTES` ("Sea creatures", ten glyphs, then "Assorted", the
first round's 24), drawn as one labelled six-column grid each under the
initial; five sea glyphs were added (`SpoutingWhale`, `Dolphin`, `Fish`,
`TropicalFish`, `Blowfish`), chosen from what egui's NotoEmoji fallback
font covers (crab, shark, squid, jellyfish, seal, and the other newer
sea emoji are not in it; check the font's cmap before adding a glyph).
Verified: `cargo test`, clippy, fmt, and a scripted run in Nautilus on
Windows (the dialog with both palettes, a pick). Not verified: macOS.

Added 2026-10-29: the avatars come in three tabs (`Avatar::PALETTES`:
"Sea creatures", 22, with shark, seal, otter, squid, jellyfish, crab,
lobster, shrimp, oyster, coral, crocodile and merperson new; "Emoji",
the 24 most used in Unicode's frequency ranking; "Assorted"), each
tab as tall as the longest so the buttons stay put, opening on the
current avatar's tab. They are drawn from their own font,
`assets/fonts/NotoEmoji-Avatars.ttf` (46 KB: Google Fonts' current
`NotoEmoji[wght]` at weight 400, subset to the 65 avatar glyphs with
fontTools), because egui's NotoEmoji is old enough to lack most of
them. The chrome colours are seven hues of three shades
(`ChromeColor::FAMILIES`, 21 swatches, the eight old names unchanged),
drawn by `chrome::swatch_grid` in both the settings window and the
dialog. Verified: `cargo test`, clippy, fmt; Nautilus builds against
it.

Known and left alone: a native menu (`native_menu`, `TrackPopupMenu` on
Windows) blocks inside the event loop, so pages freeze under any
context menu and the engine's wake requests queue up until it closes.
Acceptable for a menu; do not add anything long-running there.

Open items, most useful first:
1. Run both browsers' manual checklists against the current revision, with
   the frameless window first: move, resize from every edge, maximize by
   double-click and by the control, snap, full screen and back; then
   Nautilus's extensions checklist item.
2. An integration test of `osmena-shell` with a fake `Engine` (no window
   system is needed for the model and routing, but the window code itself has
   no test).
3. IME for page fields (E1 in the browsers' `docs/upstream-issues.md`).
4. macOS: first built and run there on 2026-10-20 (with Nautilus); the
   native menus' position was fixed from that run but not yet re-checked
   by hand, nor has the rest of the chrome on macOS.

All three checkouts live side by side under `vibes/browser-project/`
(`osmena`, `paladin`, `nautilus`); Paladin's Servo and stylo fork checkouts
stay at `~/vibes/servo` and `~/vibes/stylo`. `~/.cargo/config.toml` on the
development Windows box carries a `[patch."https://github.com/thomasmost/osmena"]`
table pointing at the osmena checkout, so both browsers build against
uncommitted osmena changes; while it is active `cargo` rewrites the
browsers' `Cargo.lock` with path sources for the osmena crates. Before
committing a browser's lock, disable the table (rename its key), run
`cargo metadata` to put the git sources back, commit, and re-enable it.
Cargo fetches the pinned revision from GitHub even when the table is
active, so GitHub must be reachable.
