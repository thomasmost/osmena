# Changelog

All notable changes to the osmena crates. The crates version together.

## Unreleased

### Added

- An error page for a load that failed, drawn by the chrome
  (`chrome::draw_load_failure`): what happened in plain words, the
  address, Try Again, and, for a name no site has, a search for it, sent
  only on a click. An engine reports `EngineEvent::LoadFailed { tab,
  failure }` (`LoadFailure`, `LoadFailureKind`) in place of showing a page
  of its own; `Tab::failed` holds it until a page arrives (`UrlChanged`).
  The tab keeps the address and is named after the site, and an address
  that did not load is no visit in the history. An engine that reports no
  such event changes nothing.
- Update channels. `osmena_core::update::Channel` (`Stable`, `Developer`),
  `UpdateSource::developer_manifest_url`, an optional `channel` in a
  manifest and in `AvailableUpdate`, `Brand::channel` stamped from
  `OSMENA_BUILD_CHANNEL` through `update::build_channel`,
  `Browser::update_channel`, `Command::SetUpdateChannel`,
  `EngineAction::SetUpdateChannel` and `osmena_core::follow_channel`. The
  browser keeps one choice for every profile in `update.toml` in the
  brand's data directory, Stable by default, and the settings window's
  Updates section has a Channel row for a brand that names a developer
  manifest. A browser that has one channel sets
  `developer_manifest_url: None` and `channel: None` and shows nothing new.
- On macOS the system's About panel names the build as the settings window
  does: "Version 0.1.0 (build 150, stable)", "(build 150)" for a build with
  no channel stamp, "(local build)" for one made outside CI. It read the
  bundle's own build version there before. `Brand::build_note` is the text
  in the brackets; `menus::MenuBarInput` has a new field `about`
  (`AboutText`), and `SystemItem::About` carries the two texts, so
  `SystemItem` is no longer `Copy`.
- `EngineEvent::TabWasDownload { tab, opener }`: a tab a page opened never
  showed a page, because its address was a download. `apply` closes it and
  shows its opener again (not the tab to its right); the only tab left
  stays. `TabHost::close_tab` now says that a download started from the
  tab goes on: an engine whose downloads end with the browser keeps it.
- The address bar of an open tab leads with an icon: the page's own at
  rest; while typing, the icon of what Enter opens (the page the field
  completed to, a picked match, a typed address), a globe for a site
  with no icon kept, a magnifier for a search (`AddressLead`,
  `address_lead`). The field's text starts 20 points further right.
- A folder has an icon, picked from a palette in the dialog that names
  it. `Folder::icon` (`FolderIcon`, 24 of them, `FolderIcon::ALL` in
  rows of `COLUMNS`, the default `Folder` first) is new, as are
  `FolderTarget::New`'s `icon`, `Prompt::RenameFolder`'s `icon`,
  `Command::SetFolderIcon { folder, icon }` and `SessionFolder::icon`
  (a session file without one reads as the default). "Move to folder…"
  and a folder's "Rename…" both show the palette; a folder moved to
  another window keeps its icon. The drawings are 22 new glyphs of the
  icon font, in outline, with the star and the globe. A browser that
  builds a `Folder` or a `FolderTarget::New` itself needs the new field.

- "New tab in folder", first in a folder's context menu
  (`menus::folder_menu`). `Command::NewTabInFolder { folder, open }` with
  no `open` asks the Launch Panel, as a new tab does, through
  `EngineAction::ShowLauncher`, which gained `folder: Option<FolderId>`;
  the panel opened for a folder (`ChromeState::open_launcher_for`) sends
  what it opens (`NewTab` with a URL, `SearchInNewTab`, `AskInNewTab`)
  inside the same command, and `dispatch` opens the tab as it would alone
  and then puts it at the folder's end, with the folder expanded. A folder
  that went while the panel was up leaves it any new tab.
  `ChromeState::open_launcher` is unchanged; a browser that names
  `ShowLauncher` itself needs the new field.
- Links for another application (`zoommtg:`, `zoomus:`, `mailto:`,
  `msteams:`). An engine that refuses a navigation to a scheme no browser
  shows reports `EngineEvent::ExternalLinkRequested { tab, url }`; `apply`
  answers `EngineAction::AskExternalLink { window, tab, url }`, which the
  shell turns into a dialog of the system's naming the application
  (macOS: "Open Zoom?", with Open and Cancel; Yes and No elsewhere), and the
  answer is `Command::AnswerExternalLink`, whose `dispatch` emits
  `EngineAction::OpenExternal(url)` for the shell to hand to the system
  (`NSWorkspace` on macOS, `ShellExecuteW` on Windows, `xdg-open`
  elsewhere). The answer stands per scheme for the tab's address
  (`Tab::external`, `ExternalAnswers`), so a page that asks twice is asked
  about once; a scheme with no application on macOS is refused with no
  dialog. A warming tab asks nothing, and an `http`, `https`, `file`,
  `data`, `blob`, `about`, `javascript`, `ws`, `wss` or `view-source`
  address is never handed over whatever the engine says
  (`external::is_external`). Only the scheme is logged. No trait changed;
  an engine that does not report keeps its behaviour.
- A touchpad's pinch can magnify the page about the pointer.
  `EngineInfo::pinch_zoom` (new field, so an `EngineInfo` literal needs
  it; `false` keeps today's behaviour) says the engine can, and the
  shell then sends the macOS gesture to the view under the pointer as
  `EngineInput::Pinch { factor, x, y }` and leaves the model's zoom
  alone. The factor is half of what the system reports
  (`pinch::PINCH_GAIN`).
- `osmena_engine::glow`: the crate re-exports the `glow` it is built
  against, so an engine that answers `TabHost::paint_page` with a
  `PagePaint::Blit` names the GL context type the shell hands its blit
  without a dependency of its own to keep in step.
- Tab sleeping, in the model and the contract. `Command::SleepTab(tab)` is
  refused with no action for a tab that must stay awake (the tab on show;
  deferred, warming, crashed, blocked or unresponsive; capturing; showing
  its own side panel; not `http`/`https`; `Settings::tab_sleep` off) and
  otherwise, for a tab not already asked about, answers
  `EngineAction::AskSleep(tab)`, which the shell forwards to the new
  defaulted `TabHost::ask_sleep`. The engine answers with
  `EngineEvent::SleepAnswer { tab, verdict }` (`SleepVerdict::May` or
  `Refused(SleepRefusal)`); on `May`, for a tab that may still sleep, the
  tab becomes deferred with `Tab::slept` set and the answer is
  `EngineAction::CloseTab`. An engine's `close_tab` must report no
  `TabClosed`; one that arrives for a tab with no engine tab is now
  ignored. New: `Settings::tab_sleep` (`TabSleep`, default `Min15`),
  `Tab::asking_sleep`, `Tab::slept`, `Tab::woke`,
  `ExtensionRequest::DiscardTab`. A browser adopts it by implementing
  `ask_sleep`; a browser that does not needs no change, and its tabs never
  sleep.
- Tab sleeping, in the shell and the chrome: a time kept for every live
  tab behind another, `Command::SleepTab` sent when `Settings::tab_sleep`
  has passed and again after another full time for a tab that stayed
  awake; a "Tab sleep" row in the settings window; a "Memory saved" chip
  beside the address bar for a tab that slept and was woken
  (`ChromeContext::tab_sleep` is a new field); and a run log line for each
  sleep and for each refusal the engine gives. With the `test-hooks`
  feature, `OSMENA_TEST_TAB_SLEEP_SECS` makes the time seconds for a
  scripted run, from one second to one day, and Off stays off; any other
  value is no time, and the setting's minutes stand.
- `osmena_core::diagnostics::PAGE_TEXT_TARGET` (`"web_page_text"`): the
  log target of text a page wrote, such as a tab's title. It is for
  stderr only. The recorder refuses it and its sub-targets at info and
  debug, whatever the target prefixes, and page text is never logged at
  warn or error. An engine uses the same string, so one `RUST_LOG` filter
  shows both.
- `QuitTab`, `QuitLine`, `quit_lines`, `title_length_text` and `WindowTitle`
  are new public items: a tab as the scripted quit names it, the two
  quit lines with their log targets (`quit_lines`), a title's length as
  text, and a system window's title.

### Fixed

- The Launch Panel's field showed a globe for most completed pages: it
  asked for the site's icon, but the shell held icons only for
  bookmarked sites, the five most visited and sites loaded in this
  run. The chrome now notes a host whose icon it wanted and was not
  given (`chrome::site_icon`, `ChromeState::take_site_icon_misses`),
  and the shell reads it from the profile's `favicons` and draws again
  (`FaviconCache::preload` says whether it found any).
- An engine that asks for turns faster than it can take them no longer
  freezes the whole browser. On macOS winit hands over every user event
  sent while it drains them, so a spin that asked for another turn kept
  the drain going and no click, key or frame got through (an engine's own
  native dialog, a passkey prompt, froze every window, and the watchdog
  recorded stalls and hangs "in pump/engine.spin"). Now the
  engines are pumped at most once a pass of the event loop for a wake
  (`pump_gate.rs`); a wake that comes after is served in the next pass,
  after the system has delivered its input. The engines' `Waker` also
  keeps at most one wake in the queue. No trait changed.

- `scrub` reduces a `data:` or `javascript:` address to its scheme: the
  token at a word start, followed by a character that is not white
  space, is kept with its colon and the rest of its line is replaced by
  `…`. A `data:` address may hold spaces and quotes, so the line's rest
  goes with it.
- The recorder refuses `PAGE_TEXT_TARGET` and its sub-targets below warn
  whatever the target prefixes are, so page text is not recorded at info
  or debug. Warn and error records are still taken from any target. An
  empty target prefix is dropped: it would have recorded every crate's
  debug lines.

### Changed

- `Brand` and `UpdateSource` each have a new field (`channel`,
  `developer_manifest_url`), so every literal of either names it.
  `Brand::describe_build` adds the channel of a stamped build:
  "… (build 131, stable)".
- A new tab opens right of the active tab, not at the end of the strip,
  and joins its folder; when that folder is collapsed the tab goes after
  it, outside. This covers every `Command::NewTab` with a URL,
  `SearchInNewTab`, `AskInNewTab` and `OpenBookmarkGroup`. A tab an
  extension opens still goes to the end, and "New tab in folder" to the
  folder's end.
- "Reopen closed tab" puts the tab back where it was in the strip, and in
  its folder (expanding it), as near as the strip now allows; tabs closed
  together each go back to their own place. A tab closed in another window
  opens right of the active one. It holds across a restart that brings the
  windows back. `Browser::closed_tabs` is now a list of `ClosedTab { url,
  window, index, folder }`, and `Session::closed_places`
  (`SessionClosedPlace`) is new; a session file without it still loads,
  and older builds still read `closed_tabs`.
- A folder's chip leads with its icon where the disclosure triangle
  was.
- An expanded folder is one body in the strip: its chip's fill and
  outline run on behind its tabs, a pixel over them and a pixel past
  the last (`Hugs`, `hug_rect` in `chrome.rs`), also while the folder
  is dragged by its chip.
- The completion in the Launch Panel's field and the address bar ranks
  a site before a page (`osmena_core::completion`): of the pages that
  start with the typing, the site whose pages were visited most together
  wins, then its most visited page. When that page holds fewer than half
  the site's visits, the site's front page is completed instead, whether
  or not it was ever visited. A site visited under many addresses (a
  calendar with a page for every week) no longer loses to one much
  visited page of a site visited less.
- A visit is counted when a tab arrives at a page, not at every load
  that completes there: a reload, a frame's load, the load that wakes a
  slept tab, a tab a session brings back and a tab moved to another
  window add nothing to `HistoryEntry::visits` (`Tab::visited`); they
  only keep the page recent (`History::revisit`). Counts already in
  `history.toml` stay as they are.
- For an engine without `pinch_zoom`, a pinch needs twice the travel for
  a zoom step (`PINCH_STEP` 0.30, from 0.15): the owner found it about
  twice too sensitive.
- The address bar's and the Launch Panel's matches are worked out when
  the typing, the history or the bookmarks change, not on every frame the
  list is drawn: `osmena_core::SuggestionCache` keeps them by the query,
  `History::stamp` (new: another number after every `record` and
  `retitle`) and `Bookmarks::fingerprint` (new). Working them out reads
  every remembered page, up to 5000. `History`'s equality is still that of
  its entries.
- A profile's session and history are written off the main thread. The
  shell makes the text as before and hands it to a writer thread of the
  profile's own (`saver.rs`), which writes the files in the order they
  were handed over and skips a text the file already holds; the sync to
  disk that makes a write safe against a crash (about 5 ms each on an
  Apple SSD, more on a slow disk) no longer holds up the engine's thread.
  A profile's close waits for both files before it tears anything down.
  `osmena_core::write_atomically` is public for it.
- `GlutinSurface::present` no longer waits for the display's refresh: the
  surface is made with `SwapInterval::DontWait`, so the thread that
  presents, which is the one an engine's own work runs on, is not kept in
  the swap. The shell paces frames itself: a window draws at most one frame
  for each refresh of the display it is on (`repaint::FramePace`, inside
  `RepaintSchedule`: `admit` at `RedrawRequested`, and a frame refused is
  asked for again by `poll` when the refresh has passed). The interval is
  the monitor's, read at the window's opening and at every beat, and
  60 Hz for a display that does not say. `RepaintSchedule::install` takes
  the window. An engine with a `Surface` of its own is paced the same way
  and keeps whatever swap interval it set.

- A pointer move over a page no longer draws a frame of the window. The
  browser window gives egui a move only when the pointer is the chrome's
  (`egui_move` in `window.rs`); on the way from the chrome onto a page
  egui is told once that the pointer is gone, so hover states and tooltips
  end. Whether the pointer is over a menu or an overlay drawn over the page
  is now judged from the window's own cursor position and the layers of
  the last pass (`BrowserWindow::over_egui`), not from the position egui
  was last given. A click or a wheel turn that reaches the chrome with no
  move before it (a popup opened by a key under a resting pointer) gives
  egui the pointer's position first.

- The "Memory saved" chip of a tab that slept and was woken is drawn in
  the profile's accent: its label, a one-pixel edge and a light wash
  over the toolbar. It was a small grey label on a 6% fill, the zoom
  chip's look, and was not noticed in a real toolbar. The zoom chip is
  unchanged.

- A tab that loads in the background no longer redraws its window 60
  times a second: the strip's spinner turns only for the active tab
  (a background tab's arc is drawn still), and a page painted behind
  another tab asks for no frame. The repaint tally is off unless the
  browser's logger is asked for `osmena_shell::repaint` at debug
  (`RUST_LOG=osmena_shell::repaint=debug`); then, about once a second for
  each window that drew frames, it writes how many frames were drawn and
  what asked for them, to that logger and to the run log.
- A button's release that a native menu or a dialog the window is told
  of took (its own menus, the page's menu, the shell's file, folder and
  device dialogs), and that the window then makes itself, is a line of
  the run log (`release <button> for the <side> was taken by a menu or a
  dialog (<what>): <done>`) and no longer an `input-wedge` incident with
  a report. A page's context menu that opens on the press takes the
  release every time, so each right-click was an incident, and the fifty
  reports kept could fill with them. A capture released with no such
  menu or dialog during its hold is an incident as before.
- No title text is recorded. `TabFacts` carries a tab's title's length
  in characters (`title_length`), not its text: a dependent that builds
  a `TabFacts` sets the length. The snapshot and the Diagnostics panel
  show a tab as `tab <id> <address> (title: <n> characters)`, or
  `(no title)` when the title is empty.
- `SystemWindow::title` is a `WindowTitle`. A browser's own window keeps
  its title (the brand and the profile's name); any other window of the
  process is listed with its class and its title's length only.
- The scripted-quit line (`--exit-after`) records each tab by its id, its
  address and its title's length. The titles go on a second line under
  `PAGE_TEXT_TARGET`: shown on stderr under the default filter, never
  recorded.
- The warm-up log line for a restored tab records its title's length, as
  its address is recorded through `page_address`.
- `PointerCapture::press` takes the time of the press.
  `PointerCapture::reconcile` and `reconcile_capture` take the time of
  the check, and release a button the system reports up only at a second
  check at least 150 ms after the first (`CONFIRM_AFTER`; `recheck_at`
  gives the time of that check). A button the system reports down again,
  or whose release arrives in between, is not released.
- A browser window that is fully covered or minimised draws no frame,
  waits for no repaint, and tells its engine: the active tab through the
  new defaulted `TabHost::set_covered(tab, covered)` (default: `hide` when
  covered, `show` when not), and the side panel's view with `hide` and
  `show`. A tab switched to meanwhile is shown at the uncover, and a
  window given the keyboard is uncovered whatever was said before.
  `set_covered(tab, false)` can come for a tab switched to while the
  window was covered, which never received `set_covered(tab, true)`: it is
  shown as `show` shows it. An engine must paint in full when a tab is
  uncovered, as on a tab switch; one that lets go of hidden tabs' pixels
  overrides `set_covered` to keep a covered tab's. On macOS and X11 a
  covered window is one that `WindowEvent::Occluded` reports (macOS
  reports a minimised window so too); on Windows only a window minimised
  to nothing is known to be out of sight.

- A window lets go of the page texture of a view not on show for 30
  seconds: a tab that is not its active tab, or a side panel the window
  does not draw. The next frame the engine hands over through
  `PagePaint::Frame` makes it again. The active tab always keeps its
  texture, also while its window is covered or minimised; a covered
  window's side panel does not, and is made again from the first frame
  handed over after the uncover. An engine that paints into memory may let
  its own frame go on the same schedule, and should keep the frame of a
  tab hidden through `TabHost::set_covered`: a `paint_page` that hands
  nothing draws white until the page paints.

- The address bar of an open tab completes ahead of the typist, as
  the Launch Panel's field does: before the first space it fills in
  the most visited page whose address starts with the typing (`gi`
  becomes `github.com`), the rest selected so the next character
  replaces it. Enter opens that page in the tab; the page heads the
  list under the bar, lit while it is what Enter opens; Backspace,
  Delete or a cut leaves the typing alone; Up from the first match
  comes back to it. The same `osmena_core::completion`, with the same
  three bounds (a page and never a query or fragment, a typed address
  never carried deeper, nothing once there is a space).

- Closing a tab closes the Launch Panel open over its window: with
  the panel up, the close-tab key (Cmd+W, Ctrl+W) closed the tab under
  it and left the panel standing over the next one.
  `ChromeState::close_launcher` is new; the shell calls it for
  `Command::CloseTab`.

- A page comes before the browser for every shortcut that is not
  reserved. On an engine that says when a page left a key alone
  (`EngineInfo::unhandled_keys`), the key of a keymap command goes to
  the page that has the keyboard first, and the command runs only if
  the page leaves it alone: a document editor that answers Cmd+F
  (Ctrl+F) with its own find gets the key, where the browser's find bar
  opened over it and the page saw nothing. As in other browsers, the
  page cannot take the commands that open, close and switch tabs and
  windows, reopen a closed tab, quit, or open the Diagnostics panel
  (`CommandKind::reserved`, by the command, whatever keys it is bound
  to); those run at once and
  the page never sees their keys. Nothing changes while a field of the
  chrome has the keyboard, under a prompt, a crash panel or a block
  page, or on an engine that does not report (its commands run at
  once, as before). An extension's shortcut still comes before the
  page.

- For a browser's own code: `EngineInfo` has a new field,
  `unhandled_keys`, which every `EngineInfo` literal must name. `true`
  is a promise to send `EngineEvent::KeyUnhandled { tab, code }` for
  every key-down of the shell's (`EngineInput::Key`) that no handler
  of the page cancelled and the engine did not use itself,
  auto-repeats included, for a tab's view and a side panel's alike;
  an engine that sets it and stays silent swallows every shortcut that
  is not reserved. `false` needs nothing. `osmena_chrome::routing` has
  `page_first`, `KeyRouter::hold_back` and `KeyRouter::left_alone`;
  `route_key` and `KeyRouter::route` are unchanged. On macOS the shell
  adds `performKeyEquivalent:` to winit's view class
  (`key_equivalents.rs`), so the chords a page comes before reach the
  window and not the menu bar's items.

- A shortcut's row in the settings window's Extensions section reads
  keys first: "Shift+Cmd+L: Lock the vault" where it read "Lock the
  vault: Shift+Cmd+L", and "No shortcut: Generate a password" for a
  command with no keys. The row is cut at the column's width from its
  end, so a long description can no longer push the keys out of sight;
  the pointer over a row is still told the whole of it (and, over a
  row with a checkbox, what the checkbox does).

- `osmena_chrome::input::extension_chords` takes the switched-off
  shortcuts as a second argument (`&Settings::extension_shortcuts_off`)
  and leaves them out, which is the one place the switch touches key
  routing: `route_key`, `KeyRouter` and `extension_taking` are
  unchanged. The order rule is the old one, the first command listed
  that can fire wins a chord two declare; a shortcut that is off cannot
  fire, so, like a disabled extension's, it holds the chord for nobody
  and the next command that declares it gets it.

- For a browser's own code, with the entry under Added below:
  `Settings` has a new field, `extension_shortcuts_off` (a
  `ShortcutsOff`, re-exported from `osmena_core`), so a `Settings`
  literal that names every field needs it (`..Settings::default()`
  does not). `shortcut_verdict` takes a third argument, whether the
  user switched the shortcut off (`ShortcutsOff::is_off`), and
  `ShortcutVerdict` has a new variant, `Off(KeyChord)`: a `match` on
  it needs the arm. The keymap comes first, as in the key router: a
  chord the keymap holds is `Overridden`, switched off or not.

- `Command::MoveTabsToNewWindow` is a struct variant, `{ tabs, place,
  folder }` (it was `MoveTabsToNewWindow(Vec<TabId>)`), and
  `Command::MoveTabsToWindow` is `{ tabs, window, index, folder }` (it
  was `{ tabs, window }`). `place` is an optional `WindowGeometry` for
  the new window: when it is `Some`, `dispatch` emits
  `EngineAction::PlaceWindow` ahead of the `OpenWindow`, as a restored
  session does. `index` is where the tabs go among the target window's
  own, as `MoveTabs` counts, with its rule for folders; `None` is the
  end, as before. `folder` is the folder the tabs are moved as: they
  arrive in a new folder of that name, expanded or not as it was;
  `None` moves loose tabs. Every literal needs the new fields, and
  `None` throughout is the old behaviour. `TabDrop` carries `folder`
  too.

- Of several windows of the profile under dropped tabs, the one in
  front takes them: the one that last had the keyboard, since winit
  tells no stacking order (it was whichever the shell came to first).

- Tabs dragged off the strip and dropped over their own window (over
  the page, say) now open a new window there; it used to do nothing.
  Every tab of a window dropped on that window still does nothing.

- Every open profile can run in one process. An engine says so with the
  new `EngineInfo::profiles_in_process` (a required field: every
  `EngineInfo` literal needs it; `false` keeps a profile a process, as
  before). When it is true, opening another profile (the Profiles
  menu, "Open in profile", a new or guest profile) opens it in the
  running process with an engine, a model and windows of its own, so
  all profiles' windows belong to one application: one Dock icon and
  one menu bar on macOS (the bar follows the profile in front), and
  the system's window cycling goes through all of them. A profile that
  is open already comes to the front instead of starting again.
  Closing a profile's last window closes that profile and leaves the
  others; the browser quits with the last one. Quit quits every open
  profile, each through its own guard for downloads still going.

- For a browser: `StartEngine` is now `Box<dyn FnMut(&Profile,
  Arc<dyn Waker>) -> Result<E, EngineError>>`. It takes the profile
  (where it took the engine directory, which is `profile.engine_dir`)
  and, with `profiles_in_process`, is called once for each profile
  opened, while earlier engines live. Every engine is dropped before
  the closure is, inside the event loop: a runtime the engines share
  goes in the closure. `Engine::spin` is called on each open engine
  after every event. `Profile::shared_engine_dir` and
  `Profile::shared_engine_data` name the one directory such an engine
  may keep every profile under and a profile's part of it
  (`profile-<name>`); deleting a profile removes that too.

- With `profiles_in_process`, the browser is one process per data
  directory: a second start hands its command line (the profile, the
  addresses, `--restore`) to the running browser over a loopback port
  and exits with status 0, and the running one opens them, or a new
  window when no address was given. The lock is `instance.lock` in the
  brand's data directory, with the port and a token in `instance.toml`
  (readable by the user alone).

- `--profile` has no default any more (`CliArgs::profile` is an
  `Option<String>`). Without it, a browser that runs profiles together
  opens the profile that was in front at the last quit, and behind it
  the others that were open then, those whose settings bring their
  windows back (all of them with `--restore`); the list is
  `open-profiles.toml` in the brand's data directory. With nothing to
  go by, and for any other engine, it is the default profile as
  before.

- The update's restart brings back every profile that was open (it
  passes `--restore` and no `--profile`) when they share the process.

- The minimum Rust version is 1.89 (the single-instance lock uses
  `File::try_lock`).

- The profile avatars are redrawn: plain silhouettes made to read on
  the toolbar's disc of twenty pixels, where the thin outlines of the
  emoji font they came from since the palettes turned to grey. The
  whale is the one profiles had before the palettes, as it was drawn.
  The 24 emoji faces are their features alone, drawn on the disc, which
  is then the face. Every avatar keeps its name in `settings.toml` and
  its place in the dialog's tabs. `OsmenaAvatars.ttf` (24 KB) replaces
  `NotoEmoji-Avatars.ttf`.

- The chrome's glyphs are drawings on one grid in one weight, sharp at
  one pixel per point: the toolbar's Back, Forward, Reload and Stop,
  the star, the downloads' arrow, the menu's three lines, the strip's
  plus, a tab's close cross and its globe, the Launch Panel's
  magnifier and sparkles. They were strokes worked out in code, most
  of them split over two rows of pixels. The extensions button is a
  puzzle piece in outline, as the star is until a page is bookmarked;
  it was the only solid glyph in the toolbar. The Launch Settings'
  gear is a cog; it read as a sun, on a panel with a weather tile.
  The find bar's previous, next and close, the downloads popover's
  close and a download's "Forget" are the same glyphs in a disc, where
  they were characters in button frames, two of them from a fallback
  font.
- The macOS menu bar's entries are built only when the profile in front
  changed, when its model may have changed, or when a beat passed. The
  model may have changed when a non-empty batch of commands or of engine
  actions was carried out; an engine event other than a page's paint or a
  cursor change came in; the settings or the keymap were saved from the
  settings window (live, or when it closed with its edits saved); a browser
  window gained or lost the keyboard; the profiles were listed again (one
  made or deleted in this process, or a browser window gaining the
  keyboard); or an update check reported or another profile's update
  status changed. The History menu's recent pages come from
  `History::recent` (new): one pass over the history with ten kept, not a
  sort of all of it.
- `Surface::begin_frame` is documented to make the context current only
  when it is not already, and `GlutinSurface`, the public implementation,
  does so only then rather than on every frame (on macOS each call is a
  set of AppKit calls). An implementor of `Surface` that relied on
  `begin_frame` making its context current every frame has to check that
  itself. A window moved to another display makes its context current
  again on `WindowEvent::Moved`: glutin updates the context when it makes
  it current, and a resize updates it alone.

### Added

- A watchdog thread posts a beat to the event loop once a second
  (`AppEvent::Beat`) and judges the answer: a beat unanswered for 2 s
  is a stall, recorded as an incident with its length and the phase the
  main thread was in when it comes back; 15 s is a hang, whose report
  the watchdog writes itself from the last published snapshot. On macOS
  a hang's report comes with `/usr/bin/sample`'s stacks of every thread,
  and a stall's incident names the sample's file when one was started for
  it and did not fail (not every stall is sampled, and the file is written
  a few seconds after the stall begins). Native
  menus, system dialogs and system window drags are marked as modal
  phases and not judged, and a process that was suspended is not
  judged for the time it stood still.
- `osmena_shell::diagnostics::watch_if_asked`, for the first line of a
  browser's `main`: `if let Some(code) = watch_if_asked() { exit(code) }`.
  A browser that calls it gets an exit watcher: `run` starts the
  browser's own executable with `--diagnostics-watcher <run log>` and a
  pipe, and a pipe that closes without the word `clean` has
  `run-<…>-post-mortem.md` written at once, with the run log's tail,
  the run's incidents and, on macOS, the crashed thread from the
  system's `.ips` file. A browser that does not call it gets the same
  file at its next start. The call must come before anything that
  parses the command line or starts an engine's helper processes.
- A `test-hooks` feature of `osmena-shell`, for scripted runs and never
  for a packaged build: `OSMENA_TEST_FAULT` is a comma list of
  `<name>[:<argument>]@<seconds>`: `panic@4` panics in the front profile's
  turn, `block:20@4` blocks the main thread for twenty seconds, `wedge`,
  `show` and `save` leave a press with no release in the profile's first
  window's pointer capture, open the Diagnostics panel and save a report,
  `minimise` and `restore` minimise that window and bring it back, and
  `next` switches it to its next tab. The feature also reads
  `OSMENA_TEST_TAB_SLEEP_SECS` (the tab sleeping entry above). Every line
  a hook logs begins `TEST HOOK`.

- `osmena_core::diagnostics`, the vocabulary a browser describes
  itself in when something goes wrong: `Fact`, `Snapshot`, `Incident`,
  `Finding`, the bounded `Journal`, `findings` (the rules that read a
  snapshot for input that is stuck), `render` (one Markdown report per
  incident) and `page_address` (a page's address without query and
  fragment, the only form in which one is recorded). Pure, with no
  file and no window; the shell and the chrome use it.
  `Profile::diagnostics_dir` is `<brand data dir>/diagnostics`.
- Files dragged into a browser window from another application reach
  the page. The shell follows the drag (winit names the files and not
  the place, so the pointer is asked of the system on a short timer
  while files hover: `file_drop.rs`) and tells the view under it with
  three new `EngineInput`s: `FilesHovered { paths, x, y, modifiers }`
  as the files come over a page or a side panel and move,
  `FilesLeft`, and `FilesDropped`. Over the chrome, or under a prompt
  or a popup, the files are nobody's. For a browser: an engine that
  matches `EngineInput` exhaustively needs the three arms; ignoring
  them is the old behaviour. The pointer is asked for on macOS only;
  elsewhere the window's last pointer event stands in.

- An extension's keyboard shortcut can be switched off, one shortcut at
  a time, so that the page keeps the keys (an extension that suggests
  Ctrl+Shift+X, Cmd+Shift+X on macOS, no longer has to take
  strikethrough from a document editor). In the settings window's
  Extensions section every shortcut an extension suggests keys for has
  a checkbox in front of it; cleared, the row still shows the keys
  ("Shift+Cmd+X: Activate the extension") and says under them "Off:
  Shift+Cmd+X is left to the page", and the key goes where it would
  had the extension suggested none: to the page, or to a field of the
  chrome, or to the next extension that suggests the same keys. A
  shortcut whose keys the keymap holds keeps its "Not active" line and
  has the checkbox all the same. The extension's toolbar action still
  runs on a click, and the action's shortcut (`_execute_action`) and a
  named command's are switched alike. The switch is kept per profile
  by extension id and command name, not by the keys, as
  `[extension_shortcuts_off]` in `settings.toml` (`<extension id> =
  ["<command>", …]`; absent while none is off, and an older file
  loads with every shortcut on), so it outlives an update that
  suggests other keys and an extension that is removed and installed
  again. In the model: `Settings::extension_shortcuts_off`
  (`ShortcutsOff`) and `Command::SetExtensionShortcut { extension,
  command, enabled }`, which answers `EngineAction::SaveSettings` only
  when something changed and does not ask that the extension or the
  command be installed. The engine is not told: no trait of
  `osmena-engine` changed, `Extension::commands` still carries the
  suggested chord, and what the extension itself reads
  (`chrome.commands.getAll`) still reports the shortcut as assigned. A
  browser that wants the extension to see the switch would need a new
  call on `Engine` for it; neither browser needs a change beyond its
  pin (and the two `Changed` entries above, if it calls those
  functions).
- The settings window has a sheet of its own: `cargo test -p
  osmena-shell sheet -- --ignored` writes pictures of the Extensions
  section to `target/sheets`, light and dark, through the chrome's
  rasteriser (`raster.rs`, compiled into the shell's tests too; its
  own tests moved to the chrome's `raster_tests.rs`, so they run once).

- A drag scrolls a crowded strip. While the pointer of a drag is held
  near an end of the row that has tabs out of sight past it, the row
  scrolls that way at a steady pace, so a tab (or a folder) can be
  taken to a place that could not be seen when the drag began.

- A folder dragged off the strip moves as a folder. Let go over
  nothing it gets a window of its own; over another window of the
  profile it goes there, at the gap of the strip it was dropped on
  (beside a folder already there, never inside it) or at the end.
  Either way it is made again around its tabs with its name and
  whether it was expanded.

- A folder is dragged by its chip. A press on the chip that travels
  takes the whole folder along the strip, the chip riding with its
  tabs after it (alone when the folder is collapsed); a click still
  drops its list down. It lands as the folder it was, with its name
  and whether it is expanded, through the new `Command::MoveFolder {
  folder, index }` (the index counts the window's other tabs, as
  `MoveTabs` does); a folder never lands inside another, the gap
  opening before or after it instead. Tabs dragged as tabs, a
  selection across folders included, still all take the folder of the
  place they land.

- Tabs dropped on another window's strip land in the gap they were
  dropped on, joining a folder when that is between two of its tabs
  (`ChromeState::strip_drop_index`, from how that strip stood in its
  last frame). Dropped anywhere else on the window they go to the end.

- Tabs tear off. A drag pulled more than a tab's height above or below
  the strip is detached, as in Chromium: the gap it held in the row
  closes, the tabs ride with the pointer over the window, and moving
  back over the strip puts them in the row again. Let go while
  detached, they get a window of their own, the size of the one they
  left and placed so the tabs are under the pointer where they were
  held (`TabDrop::origin`). A drop off every monitor places it on the
  source's monitor; only when neither is on a monitor is it left to the
  system.

- `tools/glyphs/build.py` builds the chrome's two glyph fonts
  (`OsmenaIcons.ttf`, `OsmenaAvatars.ttf`) from the SVG drawings under
  `osmena-chrome/assets/icons` and `assets/avatars`, reading the code
  points from `Icon::code` and `Avatar::glyph`. A new glyph is a
  variant, a drawing named after it, and a rebuild; tests hold the
  fonts, the variants and the drawings to one another.
- `cargo test -p osmena-chrome sheet -- --ignored` writes pictures of
  the chrome, its glyphs, the avatars, the profile dialog, the find
  bar and the Launch Panel to `target/sheets`, rendered with no window
  and no GPU (`raster.rs`, test-only): how a glyph is judged by eye,
  and what the new pixel tests of the glyphs stand on.
- `--data-dir <dir>` (hidden): every profile under `<dir>` instead of
  the per-user data directory, so a build can run beside the installed
  browser with its own profiles and its own process. Scripted runs
  should pass it: without it a launch is handed to the browser the
  user has open.
- Diagnostics, first part: every run is recorded under
  `<data dir>/diagnostics/`. A run log (`run-<start>-<pid>.log`) gets a
  line, written at once, for every command and engine action by name,
  for every engine event by name except five that come many a second (a
  frame, the cursor's shape, the status line, a download's update, a key
  a page ignored), which are counted; every pointer press and release
  with the side and view it was routed to, focus changes, native menus
  and dialogs, and any turn of the event loop over 250 ms with the phase
  that took the time. Pointer moves and plain keys are counted, never
  named. A panic on any
  thread, a crashed tab and an engine error each leave a Markdown
  report there (one per panic site; one a minute per kind otherwise).
  Five runs and fifty reports are kept.
- `osmena_shell::diagnostics::install_logger(inner, shown)`: a browser
  that hands its logger over gets the shell's and its engine's `log`
  lines at debug level in the run log, whatever its own logger shows.
  A browser that does not is recorded without them.
- `Engine::diagnose` and `TabHost::diagnose`, both defaulted to nothing:
  what an engine holds for itself and for a view, shown in a report's
  snapshot.
- A Diagnostics panel over the window, opened by Shift+Opt+Cmd+D on
  macOS and Ctrl+Shift+Alt+D elsewhere, from the View menu and from the
  window menu: what the window's input is doing, a pointer test, the
  run's incidents, and four actions (save a report, copy one, show the
  reports folder, reset input), all of it worked by keys alone. The
  command is `CommandKind::Diagnostics` (`diagnostics` in
  `keymap.toml`), reserved, so a page is never offered its key. New
  commands and engine actions of the same names: `ShowDiagnostics`,
  `SaveDiagnosticReport`, `CopyDiagnosticReport`, `RevealDiagnostics`,
  `ResetInput`. `ChromeContext` has a `diagnostics` field. A browser
  whose `match` on `Command` or `EngineAction` is exhaustive needs an arm
  for each of the five; the defaulted `diagnose` methods need nothing.

- `TabHost::reset_input` (defaulted): the engine lets go of what it holds
  for a view's pointer and keys. The shell calls it for every view of a
  window on "Reset input" (`Command::ResetInput`).
  `ChromeState::pointer_holds`, `take_dropped_holds`, `dragging_tabs`,
  `dragging_bookmark`, `end_drags` and `reset_input`; `PointerCapture::reconcile`,
  `recheck_at`, `buttons`, `view` and `held_for`.
- A panic inside one profile's turn of the event loop no longer ends the
  browser. The profile's windows close and open again from its session.
  The status area says where the fault's report was saved, or that a
  fault at the same place was reported earlier in the run and where, or
  that no report could be saved. A second fault within a minute of the
  reopening leaves the profile closed. A profile's close begins at its first
  step (a Quit under way, its session being written, or its last window
  gone), and a fault from then on is not reopened: the profile ends. A fault
  that ends a closing profile makes the exit code a failure, and so does a
  panic in a profile's final shutdown or drop, even when other profiles stay
  open, or as a faulted profile's old instance is dropped (that profile is
  still reopened if its fault says so). A reopening refused on its last try (or that panics), and a profile
  that stays closed after a second fault, are each said in one sentence as a
  notice in the status area of the profile in front. A panic outside a
  profile's turn still ends
  the process, and so does one that reaches the boundary of a callback
  declared `extern "C"`, and a `Drop` that panics during an unwind. No
  browser's code changes for this (`boundary.rs`,
  `ProfileApp::teardown_after_panic`).
- `EngineEvent::TabUnresponsive { tab, unresponsive }`, `Tab::unresponsive`,
  `Command::EndUnresponsive { tab, stop }`, `EngineAction::EndUnresponsive
  { tab, stop }`, and `TabHost::end_unresponsive` (defaulted to nothing).
  A page that has not answered for as long as the engine waits shows a bar
  above the active tab's page with Wait and Stop; Stop ends the page's
  process, Wait leaves it, and an answer takes the bar away. An engine that
  never sends the event needs nothing. The new event, command and action
  are variants: a browser whose `match` on them is exhaustive needs an arm
  for each.
- `Browser::notice`, `Command::DismissNotice`, and `ChromeContext::notice`:
  a message of the shell's own in the status area, shown until it is
  dismissed and never saved. It is no engine error, and the status area
  shows an engine error first. The shell uses it to say that a profile was
  restarted after a fault, or that a profile was not reopened after one; a
  notice already shown stays, with the next one after it.
  `Command::DismissNotice` is a variant, so a
  browser's exhaustive `match` on `Command` needs its arm.

### Fixed

- The status area's text wraps inside the window. A long restart notice, or
  an engine's error with a long address, ran off the window and took its
  dismiss button with it; now the text breaks onto further lines at word
  boundaries (a word too long for a line is broken where it must be), a
  one-line text sits centred beside its dismiss button, and the button stays
  in the window down to its smallest size.
- A mouse button whose release a native menu or a system dialog took is
  released in the view that got its press (macOS, where the system is
  asked which buttons are down). A check runs as soon as the menu or
  dialog returns and on every beat, and the button is released by a check
  at least 150 ms after the first one that still finds it up, so a release
  that is merely late is not released twice. A drag of tabs or a bookmark
  chip held through the release ends with no drop. Until now the capture
  kept the button and every pointer event went to that view. A folder's list no longer keeps the
  pointer from the page after its folder has left the window; that is
  recorded as an `input-wedge` incident. A list left open when full
  screen begins is closed without a report. A pointer that moves over the
  focused window while no pointer event arrives is recorded as
  `pointer-starved` (macOS), with the snapshot's list of the system's
  windows.

- The browser no longer hangs on a click beside the bookmark popover.
  With the popover open (the star, or a chip's "Edit…"), any press
  outside it froze the window for good: a click on the page, on the
  star again, on the toolbar, or on a row of the group list where it
  drops down past the popover's edge. The chrome judged the press in a
  closure handed to `Context::input`, which egui runs with its context
  locked, and asked `Popup::is_any_open` there, which waits for the
  same lock. Done, Remove, Enter and Escape never took that path and
  worked. The popup is now asked about before the input is read: a
  press outside closes the popover and keeps the bookmark, as it was
  meant to, and a row of the group list can be picked.

- A bookmark on the bar is no longer moved by a later click after a
  drag of its chip ended with no release (the window lost the keyboard
  under the drag, Escape, or the bar was hidden with the button down).
  The bar kept such a drag until any button went up anywhere and took
  that for the drop. A chip's drag is now on only while egui holds the
  chip, like a drag of tabs; only the chip's own release drops it, and
  Escape calls it off.

- macOS: Undo, Redo, Cut, Copy, Paste and Select All from the menu bar
  (and so their Cmd shortcuts) go to the side panel when it has the
  keyboard. They went to the page behind it. `Command::Page` is now
  carried out for a side panel's view as for a tab. And they go nowhere
  while a crash panel or a block page covers the page, and to the
  chrome while a prompt that takes every key is up, as keys do
  (`routing::edit_target`); before, Paste from the menu bar reached
  the page under them.

- A folder's chip was drawn on top of a tab, and the row began well
  right of where it should, whenever a folder and a tab of one window
  had the same number (a profile's first folder while its first tab is
  still open, which is what an extension's first `GroupTabs` makes).
  The strip animated the chip's place and the tab's under one key
  (`("strip-slide", id)`: a `FolderId` and a `TabId` hash as their
  number), so the two pulled one value between their two places for as
  long as both were in the row, and the value never came to rest.
  The key names the kind now (`tab_slide_id`, `chip_slide_id`).

- macOS: a tab can be dragged from anywhere on it. The transparent
  title bar a frameless window keeps lies over the upper part of the
  strip, and a press there moved the window instead of starting a drag
  of the tab, because winit's content view left
  `mouseDownCanMoveWindow` at AppKit's default. The shell makes that
  answer "no" on winit's view class, so every winit view in the
  process answers no: a frameless browser window's content view, which
  is the one this is for, and also the settings window's and a
  system-framed browser window's views, whose title bars sit above
  their content and never asked. A frameless window is moved by the
  strip's empty stretch and its grip alone (still zoomed by a
  double-click there; the traffic lights are untouched). A window with
  the system title bar is as before.
- A drag of tabs no longer dies when its pointer leaves the window.
  The system reports the pointer gone as an event apart from its
  moves, and the strip took a frame without a pointer for the end of
  the drag; it now goes by egui's own hold on the pressed tab and the
  pointer's last known place.
- Escape calls a drag of tabs off: the tabs slide back and the release
  that follows does nothing. `ChromeState::takes_every_key` is true
  while a drag is on, so the key reaches the chrome whatever has the
  keyboard.
- A drag of tabs is called off when its release can no longer come:
  the window loses the keyboard (Alt+Tab, a modal dialog) or goes full
  screen, where no strip is drawn. The tabs stay where they were, no
  key stays the drag's, and a click later is not taken for the drop.
  Before, the drag held on, and the next click tore the tabs off the
  window.
- Tabs dropped over their own window, with another window behind it,
  no longer go to that window behind: the window in front under the
  pointer decides, the source included. Dropping every tab of a window
  over it still changes nothing, and now only when that window is in
  front.
- A window torn off a maximized one opens at the size a new window
  does, not at the maximized size, and its content is never larger than
  the monitor it is placed on; a drop near a monitor's edge pulls its
  content back onto the monitor (a system frame is not counted and may
  overhang the edge). A window not maximized keeps its size in points, so it is
  the same window on a monitor of another scale. Its frame is taken
  off its content corner in the monitor's pixels, and it is placed by
  the corner the platform's position takes: its content corner on macOS
  (the system frame's), its outer corner elsewhere. The placement is
  `tab_drop::torn_off_place`, a pure function.
- Tabs dropped over a minimized window (macOS keeps a minimized
  window's frame, so the pointer seemed to be over it) no longer go to
  that window: the drop goes to the window in front that is shown, or
  tears off.
- Two folders of one name in a window stay two folders through a
  session file: each tab names its folder by its place in the window's
  list (`SessionTab::folder_index`), which is written beside the name.
  A session file without it is read by name, as before. A folder whose
  tabs the file has apart comes back gathered where its first tab is,
  so the strip draws what the model holds.
- A dragged tab keeps the point it was taken by under the pointer.
  An inactive tab becomes the active one as its drag begins and, in a
  crowded strip, grows from 40 points to 64; the hold was measured on
  the old width (and from where the pointer had got to, not where it
  pressed), so the tab rode off-centre and could land a place too far
  right. Of several tabs dragged together, the one pressed is the one
  that stays under the pointer.

- The toolbar's Reload is an arrow again: an arc turning clockwise
  into an arrowhead. It had been drawn as an all but closed ring with
  a tick on it.
- A profile's avatar is centred on the pixel grid, the disc and the
  glyph together; the glyph could sit a fraction of a pixel off its
  disc.
- A guest profile's name, and the name of any profile deleted while it
  was open, is not given to a new profile until the browser has quit,
  and what the engine wrote of it after the deletion is removed when
  the last engine has gone and swept at the next start
  (`profiles::sweep_engine_data`). An engine that keeps running after
  a profile closes may still hold that profile's data in memory, and
  may write its directory once more as it lets go.
- A question or the Launch Panel opened in full screen is drawn there.
  It was opened and never drawn, and held the pointer and every key
  with nothing on screen to answer until full screen ended.

### Added

- A tab whose page is using the microphone or the camera carries a
  recording mark: a red dot at the left of its icon, fading out and
  back in every 2.4 seconds, with "Using the microphone" (or the
  camera, or both) under the pointer after the title. The mark is
  never left out as tabs narrow: it takes its room before the icon,
  the two are centred together on a tab that shows nothing else, and
  on a tab too narrow for both the mark stays. A collapsed folder's
  chip carries the mark for the tabs it hides. For an engine crate:
  report `EngineEvent::MediaCaptureChanged { tab, capture }` with a
  `MediaCapture { microphone, camera }` (re-exported from
  `osmena-core`) each time what the page has open changes, the last
  time with both `false`; `apply` keeps it in the new `Tab::capture`
  and clears it when the tab crashes. An engine that never reports it
  shows no mark, and nothing else changes for it.
- The icon at the left end of the Launch Panel's field says what
  Enter will do: the site's own favicon while the field stands for a
  page (the completed page, a typed address, or the match picked with
  the arrows; a globe for a site whose icon the profile has not kept
  yet), a magnifier while it searches or is empty, and sparkles in
  the profile's accent while it asks (`FieldIcon` in
  `osmena-chrome`'s `launch.rs`, tested).
- The Launch Panel's field asks as well as searches: Shift tapped
  twice turns it from searching to asking, and twice again turns it
  back. While it asks, the chip at its right end names who is asked
  ("Claude"), the hint reads "Ask Claude", nothing completes the
  typing and no page is offered under it, the first row of the
  dropdown is the question with sparkles and "Ask Claude", and Enter
  opens the question in a new tab through that question widget's
  template (`Command::AskInNewTab`, as the tile does). A Shift held to
  type a capital or extend a selection, a long hold, and two taps with
  anything between them are no double tap (`DoubleShift` in
  `osmena-chrome`, tested). Who is asked is
  `LaunchSettings::preferred_ask`: the new `ask_with` setting
  (`[launch] ask_with = "ask_chatgpt"`), chosen on the Launch
  Settings' new "Ask with" row through `Command::SetPreferredAsk`;
  until it is chosen, the question tile that comes first on the
  mosaic, and Claude's when there is none.
- The model knows extension side panels, extension keyboard commands
  and what an extension asks of the browser (this is `osmena-core`; the
  shell's half is the entry below). For an engine crate: `Extension` gains
  `side_panel: bool` and `commands: Vec<ExtensionCommand>` (a name, a
  description and the `KeyChord` the extension suggests), and
  `ExtensionSupport` gains `side_panels: bool` (`false` keeps today's
  behaviour; the struct literals are under Changed). A side panel is a
  `SidePanel` (the extension, its page, the engine view that renders
  it) on `Window::panel` or `Tab::panel`;
  `Window::shown_panel` is the active tab's, else the window's, and a
  panel's view has an id of the tabs' kind that is in no strip
  (`Window::has_panel_view`, `Browser::window_of_panel_view`). An
  engine asks on an extension's behalf with
  `EngineEvent::ExtensionRequest { token, extension, request }`, where
  `ExtensionRequest` is `OpenTab`, `CloseTabs`, `ActivateTab`,
  `MoveTab`, `GroupTabs`, `UngroupTabs`, `UpdateFolder`, `OpenWindow`,
  `OpenSidePanel` or `CloseSidePanel`; `apply` answers each with the
  ordinary actions and then exactly one `EngineAction::ExtensionReply`
  carrying the token (`Done`, `Tab`, `Folder`, `Window`, or `Refused`
  with the extension API's own sentence, such as "No tab with id: 7.",
  when a tab, folder or window is not in the model, in which case
  nothing changed). A new tab or window passes the blocked-sites guard.
  A group made without a folder is a new folder, expanded, named
  "<Extension name> Session", and an empty title puts that name back.
  The model picks a panel view's id and asks for it with
  `EngineAction::CreateView`; `EngineAction::CloseView` follows when
  the panel is replaced or closed, or its tab or window closes, and a
  `TabClosed` or `TabCrashed` naming the view removes the panel with
  nothing asked; `osmena_core::window_losing_panel` names the window
  that panel was in, for a shell that redraws it before `apply` drops
  the panel. `Command::CloseSidePanel` closes the panel a window
  shows; `Command::ExtensionCommand` becomes
  `EngineAction::ExtensionCommand` for an enabled extension that
  declares the command (`Extension::has_command` says whether it does).
  `Browser::focused_window` is the window a request that names none
  lands in: `Browser::focused` while that window exists, else the first
  window. The shell sets `Browser::focused` when a browser window gains
  focus (see the engine contract entry below).
- A page that asks for the microphone or the camera (`getUserMedia`)
  is answered by the user. An engine reports the request as
  `EngineEvent::MediaAccessRequested` (a `MediaRequest`: an id of the
  engine's own, the origin, which devices) and holds the page's call
  open; `apply` answers `EngineAction::AskMediaAccess`, the shell asks
  in a dialog of the system's on the tab's window ("Allow a.example to
  use your microphone?", Allow or Block; a sheet on macOS), and the
  answer, `Command::AnswerMediaAccess`, reaches the engine through the
  new `TabHost::answer_media_access` (defaulted to nothing). An origin
  the user allowed is not asked again until the browser quits
  (`Browser::media_grants`, in memory only); a refusal is not kept, a
  restored tab loading out of sight is refused without a question. An
  engine that reports no such requests needs nothing.

- The engine contract and the shell for a side panel and for extension
  shortcuts. An engine that sets `ExtensionSupport::side_panels` gets a
  second view in a window: `TabHost::{create_view, close_view,
  set_view_origin}` for the panel's page, which then answers
  `resize_content`, `paint_page`, `input`, `set_focused`, `show` and
  `hide` under its own id; `Engine::strip_changed` with every window's
  strip (`WindowStrip`, `StripTab`; `StripSnapshot` is the owned form)
  whenever it changes; `Engine::extension_reply` for each
  `EngineEvent::ExtensionRequest`; and `TabHost::extension_command` for
  an extension's shortcut. All six are defaulted, so an engine without
  side panels needs no change. `strip_changed` goes to every engine
  that runs extensions (`EngineInfo::extensions` is `Some`), whatever
  `side_panels` says, and the shell now sets `Browser::focused` to the
  browser window with the focus. The shell carves the panel from the
  right of the page area (`routing::panel_shown` says whether a window
  draws one: the engine has `side_panels`, the window is not in full
  screen, the model has a panel; `routing::split_content` says where,
  360 points wide under a 36-point header, absent when the page would
  get under 320 points), sizes and paints the view there, sends the pointer
  over it to the view in its own coordinates (`PointerTarget::Panel`; a
  drag across the boundary stays with the side that got the press) and
  gives it the keyboard on a click, until a click in the page or a tab
  switch. A shortcut an enabled extension declares fires as
  `Command::ExtensionCommand` when the keymap holds no such chord
  (`input::extension_chords`, `KeyTarget::ExtensionCommand`); a chord in
  the keymap always runs the keymap's command. `input::route_key` and
  `routing::KeyRouter::route` take the extensions' chords as a last
  argument; `input::KeyRoute` gains `Extension(usize)` (the index of
  the chord an extension declared); `KeyTarget` gains `ExtensionCommand`
  and is no longer `Copy`; `PointerTarget` gains `Panel`;
  `PointerContext` gains `over_panel`. Also new in `osmena-chrome`:
  `input::{ExtensionChord, extension_chords}`,
  `routing::{ContentRegion, ContentSplit, PanelRects, PanelTransition,
  ViewPixels, content_region, drawn_panel_view, keyboard_view,
  panel_shown, panel_transition, split_content, view_pixels}`, and
  `theme::{SIDE_PANEL_WIDTH, SIDE_PANEL_HEADER, SIDE_PANEL_MIN_PAGE}`.
  `osmena-engine` gains `WindowStrip`, `StripTab`, `StripSnapshot` (with
  `of` and `lend`), `WindowSnapshot` and `TabSnapshot`. `osmena-shell`
  gains no public item: its window and app modules are private.
- The Launch Panel's field completes an address ahead of the typist.
  Before the first space, the most visited page whose address starts
  with the typing stands in the field, the rest of its address after
  the caret selected in the profile's accent (`github.com` after `gi`,
  spelt as the user typed it, without the scheme and `www.` and a front
  page without its slash); the next character replaces the selection
  and the completion is worked out again, and Enter opens the page.
  Backspace or Delete takes the completion away and leaves the typing,
  and a space makes the text a phrase: either way Enter then searches.
  The dropdown's first row is always what Enter opens, lit while no
  match is picked: the completed page with its title, the typed address
  with a globe and "Open", or the words with a magnifier and "Search
  Google" (the engine's name); the matches follow under a hairline, and
  while the text is a search the engine's name sits in a small chip at
  the field's right end, faded in. Up and Down still pick a match; Up
  from the first brings the completion back. The ranking is
  `osmena_core::completion`: visits, then the shorter address, then the
  later visit; a never-visited bookmark completes only what nothing in
  the history does.
- The side panel's chrome. A panel an extension opens has a header
  over it: the extension's icon and name (cut with an ellipsis when
  long; an extension no longer installed is named by its id) and a
  close control, with a hairline under the header and between page and
  panel (`chrome::draw_side_panel_header`, which answers
  `Command::CloseSidePanel`). Its sizes are `theme::SIDE_PANEL_PADDING`,
  `theme::SIDE_PANEL_GAP` and `theme::SIDE_PANEL_CLOSE`. It is drawn wherever
  `routing::panel_shown` and `routing::split_content` give the panel
  its rectangles: the engine has `ExtensionSupport::side_panels`, the
  window is not in full screen, the model has a panel for the active
  tab or the window, and the window is wide enough. On such an engine
  the extensions menu gains "Close side panel", enabled while the
  window has a panel in the model; the "☰" menu and the macOS menu bar
  are unchanged. A pinned toolbar action without a popup is a live
  button, and a live row of that menu. The settings window lists each
  extension's shortcuts under it. One that will not run its command is
  marked "Not active" with the reason: the keymap holds its keys (the
  action that has them is named), an earlier enabled command holds them
  (another extension's, or this extension's own earlier command), or the
  extension is off. Who holds a chord is `osmena_chrome::input::extension_taking`,
  the rule `route_key` applies too. `osmena_core::extension::shortcut_verdict`
  and `ShortcutVerdict` (both re-exported from `osmena_core`) give the
  keymap's answer alone: unassigned, free, or overridden by the
  `CommandKind` that holds the chord. The header, the "Close
  side panel" entry and the panel need `side_panels`; the pinned-action
  button and the shortcut list show on any engine that runs extensions.

### Changed

- A strip with tabs scrolled out of sight says so: the row fades into
  the strip over 36 points at each end that has more tabs beyond it,
  instead of being cut off at the edge, and the fade comes and goes
  as the row is scrolled (`scroll_overflow`, `strip_fade`: the
  strip's own colour curve, solid at the outer edge and clear at the
  inner). The strip's edge line runs on under it.
- Tabs narrow further before the strip scrolls: an inactive tab's
  least width is 40 points, its icon between the paddings, where
  every tab's was 64. The active tab keeps 64 (`TAB_ACTIVE_MIN_WIDTH`),
  so its close control always shows beside its icon, and a tab that
  is recording gets 13 more than either for its mark
  (`tab_min_width`). The tabs share what room there is around the
  ones held at their least widths (`tab_share`, which replaces
  `tab_width_for`), and a folder's chip now takes its width out of
  that room, so a strip with folders no longer scrolls sooner than it
  must. A tab grows to its new width when it is selected and shrinks
  back when another is, at the pace its neighbours slide, and the
  close control fades in as the room for it opens (`close_reveal`).
  A narrow inactive tab is closed with the middle button or once
  selected: at 40 points the pointer over it has no room to show the
  control.
- The strip's "+" no longer scrolls away with the tabs, and a
  frameless window can always be taken hold of. The "+" stood at the
  end of the scrolling row, so a strip with more tabs than fit pushed
  it out of sight, and the same tabs took the whole of the drag area
  between them and the window controls. The "+" now stands outside
  the scrolling tabs, straight after them, and at least
  `GRAB_MIN_WIDTH` (56 points) right of it is the drag area whatever
  the tab count, on Windows and macOS alike; a grip of dots at its
  left end, beside the "+", marks it and lights under the pointer
  with the grab cursor. A window with the system's title bar keeps
  the "+" in sight and has no grip.
- The Launch Panel's completion leaves off an address's `?query` and
  `#fragment`: `sho` completes to `shop.example/list`, not to
  `shop.example/list?page=2&sid=…`, and Enter opens the bare page.
  Addresses that differ only there count as one page, their visits
  together; the row carries a title only when the bare page itself
  was visited or bookmarked. The matches under the field are
  unchanged and still list the full addresses.
- The Launch Panel opens a typed address as typed. A typing that
  already reads as an address (`docs.rs`, `https://example.com/a`)
  was completed to the most visited page starting with it, often one
  deep inside the site, and Enter went there. The completion now
  either is the very page typed or finishes the host still being
  typed (`github.co` on its way to `github.com`); it never adds a
  path, a port, a query or a fragment to an address. For a caller:
  `osmena_core::completion` takes a fourth argument,
  `typed_is_address`.
- `Extension`'s `action_title` is now set for any toolbar action, with
  or without a popup; before, an action without a popup read as `None`.
  `Extension` and `ExtensionSupport` have new fields (`side_panel` and
  `commands`, and `side_panels`), so an engine's struct literals must
  name them (`false` and an empty list keep today's behaviour).
  `ExtensionSupport`'s `PartialEq` now compares `side_panels` too.
- The chrome's look, after Thorium with Zen's softness: the toolbar's
  Back, Forward, Reload and Stop are painted glyphs (an arrow, an arc
  with an arrowhead, a cross) in round 28-pt buttons that fill only
  under the pointer and fade when they cannot act, where they were
  text glyphs in egui's grey button frames; every other toolbar
  button's hover is a disc too, and the strip's "+" is a painted plus
  in one. The address bar is a filled pill a shade darker than the
  toolbar with no ring at rest, and the page's colour with the
  profile's accent ring while it has the keyboard; it is a notch
  taller. Each profile's colour now gives an accent (the deep shade of
  the swatch's family in a light system theme, the pastel in a dark
  one; `Palette::accent`, installed on the egui context by
  `theme::tint` whenever the colour changes): the focus ring of every
  field, the text selection, the picked suggestion, the lit chips in
  the Launch Settings, the links. Popups (the suggestions, the
  popovers, the prompts, the status) sit on a surface tinted by the
  swatch with a faint hairline and a wide soft shadow, radius 12.
- The Launch Panel: a surface of its own (the tinted surface, radius
  18, a deep soft shadow, no hard line) that fades and rises in over
  140 ms; the field a filled pill with a magnifier, lit like the
  address bar; the tiles cards (the surface a shade towards the
  swatch, radius 14, no hairline; lifted on a shadow while dragged)
  on rows as tall as their tallest tile, so a question tile alone on
  a row is short; and **Most visited** is a shelf across the panel's
  width (`WidgetKind::TopSites` spans three columns) of shortcut discs
  holding the site's favicon, or its initial in the accent, with the
  host under it and the close control at the disc's corner, so the
  mosaic without the Drive tile has no hole. Ask fields are filled
  pills too.

### Added

- Blocked sites. A profile keeps a list of websites the browser refuses
  to show, keyed by registrable domain so `youtube.com` covers
  `www.youtube.com` and `m.youtube.com` (the public suffix list keeps
  `bbc.co.uk` a site and `co.uk` not). A tab's context menu offers
  "Block on this profile" behind a confirmation; the settings window
  gains a "Blocked sites" section to add, view and remove them, the only
  place a site is unblocked. Every navigation the user starts is checked
  in the model (a typed address, a new tab, a search, a restored tab)
  before any request goes out, and the engine's before-navigate hook
  stops links, scripts and redirects before any request where it sees
  them. A load the hook misses (an engine without one, or a redirect, a
  popup's first page, or a step Back or Forward it does not see) may be
  requested once, and is then replaced by the block page through the
  `UrlChanged` rule. The tab shows a block page the chrome paints over
  `about:blank`, one of three lines on the profile's colour, with the
  attempted address in the address bar; Back returns to the page before,
  Reload re-rolls the line. Blocking replaces the history entry of every
  open tab on the site; unblocking sends them back to their pages. The
  list is `blocked.toml` in the profile (`osmena_core::blocked`,
  `Tab::blocked`, `Command::{PromptBlockSites, BlockSites,
  UnblockSite}`, `EngineEvent::NavigationBlocked`,
  `Engine::configure_blocked_sites`, `TabHost::replace_with_blank`, both
  defaulted).
- Restored tabs get their titles and favicons without being opened.
  After a session restore the deferred tabs are warmed one after
  another, half a second apart from left to right, window by window:
  each loads in a hidden engine tab until its page has loaded and
  reported its favicon, or a few seconds have passed without one, and
  then the engine's tab goes while the model's stays deferred, faint,
  with what came in, to load afresh when first shown. A warming tab
  the user reaches first is simply shown, since the engine has it; a
  warm is no visit in the history. Until a tab's turn comes it shows
  the favicon on disk for its site, if there is one (`Tab::warming`,
  `Command::WarmTab` and `WarmDone`, `EngineAction::WarmTabs`; the
  spacing and the limits are the shell's).
- The Launch Panel's weather tile follows this device. Opening the
  panel asks the system where it is, which is what asks the user for
  permission, names the position through BigDataCloud and fetches the
  forecast for it; a location stands for an hour. A place named on the
  tile still overrides it and asks the system nothing, and the Launch
  Settings move between the two ("Use my location", or a place). A
  system that will not say leaves the tile saying so, with Try again
  and the place field; a refusal is not put to the user again at every
  opening, only when they ask. Windows asks WinRT's `Geolocator`;
  other systems answer that they cannot yet, so the tile falls back to
  naming a place (`EngineAction::FetchLocation`, `LaunchUpdate::
  Location`, `LaunchData::located`).
- Fahrenheit and Celsius are a row of their own in the Launch
  Settings, labelled "Temperature" and named in words, where they were
  two bare degree signs tucked under the weather place and read as a
  caption rather than a control.
- With nobody having chosen units — no country in the system's locale
  when the profile was made, and no visit to the Launch Settings — the
  weather tile measures the way the country it is showing does. A
  device that turns out to be in the United States reads Fahrenheit
  without anyone saying so, and a place named in France reads Celsius.
  `WeatherSettings::units` is an `Option<Units>` now, `None` meaning
  nobody has said; `WeatherSettings::units(&located)` resolves it, and
  `Place` carries the country it is in (`Units::for_country`). A
  choice, once made, stands wherever the device goes.

### Fixed

- Two fingers spread or pinched on a touchpad did not zoom the page.
  On Windows the system turns the gesture into the wheel with Ctrl,
  in the wheel message's own key state and with no key held; winit
  takes the modifiers from the keyboard, so the shell saw a plain
  wheel and scrolled. The event loop's message hook now notes the
  message's Ctrl flag (`pinch.rs`) and the window zooms on it as it
  does for Ctrl and a real wheel. On macOS the gesture is winit's
  `PinchGesture`, which the shell ignored: it now zooms the page under
  the pointer a step for every 15 per cent of magnification. Both are
  the model's per-site zoom in steps (`ZoomIn`, `ZoomOut`), not a
  smooth magnification of the picture, and an engine needs nothing
  new for it.
- A site's icon drawn at two sizes in one frame (on the bookmarks bar
  and on the Launch Panel's shelf) was fitted and uploaded to the GPU
  anew for each, every frame: the chrome kept one texture per site.
  It keeps one per site and size.
- Alt codes typed nothing on Windows: holding Alt and keying 0151 on
  the numeric keypad gave no em dash, in a page or in a field of the
  chrome. Windows posts the character as a `WM_CHAR` after Alt's
  release, and winit drops a `WM_CHAR` that follows no key-down. The
  shell's message hook (`alt_code.rs`) picks that message out and
  delivers the character to whatever has the keyboard: a field of the
  chrome or of the settings window as egui's text event, the active
  page as `EngineInput::ImeCommit`, which an engine must therefore
  accept with no composition open.
- A fresh profile on Windows always measured in Celsius. The units
  follow the system's locale, which osmena read from `LC_ALL`,
  `LC_MESSAGES` and `LANG`: Windows sets none of them, so every new
  profile fell through to the default. (A system with no locale at all
  now falls back to the country instead, above.) The shell now asks the system
  (`GetUserDefaultLocaleName`) and tells the model through
  `settings::set_system_locale` before a profile is loaded. A profile
  that already has a settings file keeps its answer, and the Launch
  Settings override it either way.
- The Launch Settings gear was a ring with spokes, which read as a
  steering wheel; it is a cog now, with eight teeth standing off a
  ring around a hollow hub.
- The weather tile's cloud had a dark bow tie across its middle: it
  was three translucent circles and a bar, and the fill compounded
  wherever they overlapped. The cloud is one filled outline now.
- The weather tile read "H 20° L 14° °C", with the unit left dangling
  after temperatures that already carried a degree sign. The unit is
  on the current temperature now ("19°C") and the range is bare.

- Tab favicons blurred at some tab widths. A 16-pixel icon drawn at a
  position between pixels (which an odd or fractional tab width gives
  every tab after the first) was resampled by the GPU into a smear,
  and a larger icon was shrunk the same crude way. Every icon (tabs,
  the folder list, the bookmarks bar, pinned extensions, the Launch
  Panel's Most visited tile) is now resampled once on the CPU
  (Lanczos, in premultiplied colour, aspect kept) to exactly the
  pixels its slot covers at the display's scale and drawn on pixel
  boundaries; tabs, chips and the strip's edge snap to the same grid.
- The active tab had a one-pixel line between it and the toolbar:
  egui's default separator under the strip panel, painted over the
  tabs. It is off. The strip's own edge line now stops at the active
  tab, whose body opens into the toolbar (its fill runs a pixel past
  the strip, so no seam opens at a fractional display scale either),
  and runs on under the other tabs, which stop a pixel short of it.

### Changed

- Tab titles and folder names are 11.5 px, a notch down from 12.5, and
  are placed by the band their letters fill rather than by the box the
  text is laid out in. That box keeps room over the capitals for
  accents the title may not have and stops at the descenders, so
  centring it hung every title about two pixels below the middle of
  its favicon. The band runs from the top of a capital to the
  baseline, so the body of the words sits on the icon's centre line
  and descenders hang under it as on a page (a band that counted the
  descenders in lifted every title a pixel or two above the middle,
  since few letters reach below the line); it is measured from a
  reference letter, not from the title, so a title in lower case is
  placed no differently from its neighbours.
- Tabs lay out by Chromium's rules as they narrow (`tab_layout`): the
  active tab keeps its close control first and its icon second, an
  inactive tab keeps its icon (centred when nothing else fits) and
  shows the close control hovered only while there is room beside the
  icon; the title is left out under two glyphs' room rather than
  showing a lone ellipsis, and a title that does not fit is cut at a
  glyph and fades out over its last 20 points instead of ending in
  "…". A tab that shows less than its whole title gives it in a
  tooltip.
- A loading tab shows a turning arc in its icon's place, and a page
  without a favicon a globe, so titles line up whatever the page has.
  The close control's cross is drawn as strokes rather than a font's
  "×". A multi-selected tab's outline and a folder chip's are open
  at the bottom, like the active tab's.
- `keyutils::key_input_from_winit` gives a modifier key's own event its
  modifier on the press and not on the release (`with_own_modifier`):
  winit reports the key before the `ModifiersChanged` it causes, so
  Shift's press arrived without Shift and its release with it, which
  CEF on macOS read the wrong way round.
- macOS: the Dock icon is set from `Brand::icon_png` only outside an
  app bundle with an icon of its own (`CFBundleIconFile` or
  `CFBundleIconName`); in a bundle the system shows the bundle's icon.

### Added

- Guest profiles and the Manage Profiles dialog. "Open Guest Profile"
  in the Profiles menu makes a profile named "Guest" (the next free
  `guest` directory, marked by an empty `guest` file in it; grey, a
  ghost avatar, nothing shared) and starts a browser for it, which
  deletes the directory on its way out; a guest left behind by a
  crash is swept at the next start of any browser once it is a minute
  old and unclaimed. A guest is listed nowhere, cannot be edited, and
  its window is titled "<brand> – Guest". "Manage Profiles…" opens a
  dialog with a row per profile (this browser's first, with its
  avatar): Open for another, Edit… for this one, Delete… for any but
  the default and a guest, and "Add <brand> Profile…" and "Open Guest
  Profile" under them. New: `Profile::guest`,
  `Profile::{guests, guest_marker_path}`, `profile::{GUEST_PROFILE_NAME,
  GUEST_MARKER_NAME}`, `Command::{OpenGuestProfile,
  PromptManageProfiles}`, `EngineAction::OpenGuestProfile`,
  `Prompt::ManageProfiles`, `menus::CurrentProfile::guest`,
  `osmena_shell::profiles::{create_guest, sweep_guests}`.
- The default browser, on macOS. `osmena-core`: `DefaultBrowser`
  (`Unsupported`, `Yes`, `No`) on `Browser::default_browser`, with
  `Browser::default_browser_dismissed` and
  `Browser::offers_default_browser`; `Settings::check_default_browser`
  (on by default); `Command::{MakeDefaultBrowser,
  DismissDefaultBrowser, NeverAskDefaultBrowser}` and
  `EngineAction::MakeDefaultBrowser`. `osmena-chrome`:
  `ChromeContext::default_browser_offer` and the bar under the toolbar
  ("<brand> isn't your default browser." Make default, Don't ask
  again, Not now). `osmena-shell`: `default_browser.rs` reads the status
  at start and on every window focus (supported only in a bundle whose
  `Info.plist` claims `http`), asks `NSWorkspace` to set the `http`
  handler (and `https` if it did not follow), and answers the `GURL`
  and `odoc` Apple Events: the URLs open as tabs of the focused window,
  brought to the front, the launch's own link in place of the home
  page; the settings window's Default browser section. A browser opts
  in through its bundle's `Info.plist`.
- `osmena-xtask`: the `.icns` is rendered from `assets/logo-macos.svg`
  when the browser has one (everything else still from `logo.svg`).
- The Launch Panel. `Ctrl+T` and "+" open a wide modal in place of the
  one-field launcher: the same field at the top (its matches now drop
  down over the rest), a mosaic of tiles under it, and a gear at the
  bottom right. The default tiles, in order: Recent Drive files (two
  columns; the five files the connected Google account opened last),
  Weather (today at a place the user names on the tile; Open-Meteo, no
  key), Ask Claude and Ask ChatGPT (a question opens the service with
  it in a new tab), Most visited (the five hosts with the most visits
  in the history, favicons from the cache, a close control hides a
  host). The gear flips the panel to the Launch Settings: the search
  engine as presets (Google, DuckDuckGo, Bing, Brave, Kagi) or custom
  (the same `Settings::search` the address bar uses), the two question
  templates, the weather place and units, the Google account (Connect,
  Disconnect), and the tiles in edit mode (drag to reorder, close to
  remove, "Restore default widgets"). New in `osmena-core`:
  `launch.rs` (`WidgetKind`, `LaunchSettings` as `[launch]` in
  `settings.toml` with `widgets`, `ask_claude`, `ask_chatgpt`,
  `weather`, `hidden_sites`; `top_sites`; `LaunchData` on
  `Browser::launch` with `Fetched<T>`, `WeatherReport`, `DriveState`,
  `DriveFile`; `LaunchUpdate` folded by `LaunchData::apply`),
  `UrlTemplate` (the type `SearchSettings` now aliases, with
  `SEARCH_PRESETS`, `claude()`, `chatgpt()`), `Settings::launch`,
  `Profile::google_path`, `Command::{AskInNewTab, MoveWidget,
  RemoveWidget, RestoreWidgets, HideTopSite, SetSearch,
  SetAskTemplate, LookUpPlace, SetWeatherPlace, SetWeatherUnits,
  ConnectGoogle, DisconnectGoogle, RefreshLaunch}`,
  `EngineAction::{LookUpPlace, FetchWeather, BeginGoogleSignIn,
  ForgetGoogle, FetchDriveRecent}` (the shell's; `ShowLauncher` now
  comes with the fetches the open panel needs, never while one is
  going or the data is fresh). `Brand::google_client_id:
  Option<&'static str>` (required field): the brand's Google Cloud
  "Desktop app" OAuth client; `None` leaves the Drive tile out. The
  shell's `launch/` module does the fetching on threads (Open-Meteo;
  Google OAuth 2.0 for installed apps with PKCE and a loopback
  redirect through a normal tab, the refresh token in the profile's
  `google.toml`, the Drive v3 files list) and answers through
  `AppEvent::Launch`. New shell dependencies: `serde_json`, `toml`,
  `getrandom`. Nothing changes for engines.

- Session restore. `Session` (`session.rs`: `SessionWindow` with a
  `WindowGeometry`, `SessionTab`, `SessionFolder`, the closed tabs;
  `session.toml` in the profile, `Profile::session_path`) is captured
  by the shell (`Session::capture`) two seconds after the windows or
  tabs change and at exit, and restored at start when
  `Settings::restore_windows_on_launch` (now acted on: "Continue where
  you left off") or the hidden `--restore` flag says so
  (`command::restore_session`: each window's active tab loads and the
  others are `Tab::deferred`, created in the engine when first shown;
  `EngineAction::PlaceWindow` before each `OpenWindow` puts the window
  where it was, unless that is off every monitor). A run that did not
  end cleanly (the `running.pid` claim names no live process) leaves
  `Browser::crashed_session`, offered in a bar under the toolbar
  (`Command::{RestoreSession, DismissRestore}`). The update's restart
  passes `--restore`. Deferred tabs are drawn faint and never asked of
  the engine until shown; closing one asks nothing.
- Downloads. `Browser::downloads` (`Downloads`, `Download`,
  `DownloadId`, `DownloadState`; `downloads.toml` in the profile,
  `Profile::downloads_path`, the newest 200 finished ones kept) is fed
  by `EngineEvent::DownloadUpdated` (the engine's id and a
  `DownloadReport`), folded by `apply`, which asks `SaveDownloads` only
  when a state changes. `Command::{ToggleDownloads, CancelDownload,
  PauseDownload, ResumeDownload, RetryDownload, OpenDownload,
  RevealDownload, RemoveDownload, ClearDownloads, OpenDownloadsFolder,
  PickDownloadsDirectory, SetDownloadsDirectory, ForceQuit}`;
  `CommandKind::Downloads` (`Ctrl+J`; `Cmd+Shift+J` on macOS);
  `EngineAction::{ToggleDownloads, CancelDownload, PauseDownload,
  ResumeDownload, StartDownload, OpenPath, RevealPath,
  OpenDownloadsFolder, SaveDownloads, PickFolder}`;
  `Prompt::QuitWithDownloads` (quitting, or closing the last window or
  tab, with downloads going asks first; `Browser::quit_confirmed`).
  `Settings::downloads` (`DownloadSettings`: the directory, `None` for
  the system's Downloads folder, and `ask_where_to_save`), shown in a
  Downloads section of the settings window with the system's folder
  dialog. The engine contract: `EngineInfo::downloads`,
  `Engine::{configure_downloads, cancel_download, pause_download,
  resume_download}` (`DownloadPolicy`), `TabHost::start_download`, all
  defaulted. The chrome: a downloads button at the toolbar's right end
  with a progress ring and a popover (`ChromeContext::downloads`); the
  ☰ menu's Downloads entry and the macOS Window menu's.
  `download::{describe_bytes, describe_download, system_downloads_dir}`.
- Page zoom. `Tab::zoom` (percent) is set by `Command::{ZoomIn,
  ZoomOut, ZoomReset, SetZoom}` (`CommandKind::{ZoomIn, ZoomOut,
  ZoomReset}`: `Ctrl+Equal` or `Ctrl+NumpadAdd`, `Ctrl+Minus` or
  `Ctrl+NumpadSubtract`, `Ctrl+Digit0` or `Ctrl+Numpad0`; `Cmd` on
  macOS) through Chromium's step table (`zoom::ZOOM_STEPS`,
  `next_step`); every tab on the same host follows and the site keeps
  its level in `Browser::zoom` (`SiteZoom`, `zoom.toml` in the profile,
  `Profile::zoom_path`), the default being `Settings::page_zoom`
  (100, "Page zoom" in the settings window). `apply` gives a tab its
  site's level on `UrlChanged`; `EngineAction::{SetZoom, SaveZoom}`;
  `TabHost::set_zoom` with a default that does nothing;
  `command::apply_default_zoom` for a changed default. The shell turns
  the wheel with `Ctrl` (`Cmd`) held over the page into zoom steps. The
  chrome shows a chip with the level beside the address bar while it is
  not the default, with a popover for −, + and Reset
  (`ChromeContext::page_zoom`); the ☰ menu gains a "Zoom (n%)" submenu
  and the macOS View menu Zoom In, Zoom Out and Actual Size.
  `model::site_key` is the host key both the favicon cache and the zoom
  table use.
- Find in page. `Window::find` (`FindState`: text, match case, current
  and total) is the find bar, drawn at the top right of the page while
  open; `Command::{OpenFind, CloseFind, FindText, FindNext,
  FindPrevious}` with `CommandKind::{Find, FindNext, FindPrevious}`
  (`Ctrl+F`; `Ctrl+G`/`Ctrl+Shift+G`, and `F3`/`Shift+F3` on Windows;
  `Cmd` on macOS); `EngineAction::{Find, StopFinding, FocusFind}`;
  `EngineEvent::FindResult` (the count and the active match's ordinal,
  folded into the active tab's state, interim counts only growing);
  `TabHost::{find, stop_finding}` with defaults that do nothing;
  `EngineInfo::find`, which disables the menu entries and drops the
  commands for an engine that cannot search. A search follows the
  active tab: switching, opening or closing a tab ends it in the old
  tab and starts it over in the new one. The ☰ menu gains "Find in
  page…" and the menu bar's Edit menu "Find…", "Find Next", "Find
  Previous".
- Bookmarks as the everyday surface over the groups that already
  existed. The toolbar's star (`CommandKind::BookmarkPage`, `Ctrl+D`)
  bookmarks the page into the last-used group and opens the bookmark
  popover (`Prompt::Bookmark`: name, group or a new group, Remove,
  Done); on a bookmarked page the star is filled and opens the popover
  to edit. The bookmarks bar (`Settings::show_bookmarks_bar`,
  `CommandKind::ToggleBookmarksBar`, `Ctrl+Shift+B`) under the toolbar
  shows the "Bookmarks bar" group as chips with favicons, a "»" chip
  for the overflow, and the other groups as drop-down chips; chips load
  on click, open behind on middle click, have a context menu
  (`menus::bookmark_menu`) and drag to reorder. The Bookmarks menu
  (`menus::bookmarks_entries`, in the ☰ menu and the menu bar) gained
  "Bookmark this tab…", "Bookmark all tabs…", the bar's check item,
  import and export of an HTML bookmarks file (`bookmarks_html`, the
  Netscape format; the shell shows the system's file dialog with
  `rfd`), and per-group rename and delete (with a confirmation prompt).
  Suggestions under the address bar and in the launcher now come from
  `osmena_core::suggest::suggestions`, which merges the bookmarks with
  the history (a bookmark ranks above a history match of the same tier
  and is drawn with a star). The shell keeps a favicon cache
  (`favicons/<host>.png` in the profile) so the bar shows a site's icon
  before any tab of it is open. New: `Bookmarks::{BAR, bookmarkable,
  site_key, contains, find, bar, all, is_empty, remove, update,
  rename_group, delete_group, move_within, merge}`,
  `Command::{ToggleBookmark, PromptEditBookmark, EditBookmark,
  RemoveBookmark, PromptRenameBookmarkGroup, RenameBookmarkGroup,
  PromptDeleteBookmarkGroup, DeleteBookmarkGroup, MoveBookmark,
  ToggleBookmarksBar, PickBookmarksFile, ImportBookmarks,
  ExportBookmarks}` with `Command::changes_bookmarks`, `BookmarksFile`,
  `Prompt::{Bookmark, RenameBookmarkGroup, DeleteBookmarkGroup}`,
  `EngineAction::{PickFile, ExportBookmarks}`,
  `Settings::{show_bookmarks_bar, last_bookmark_group}`,
  `Profile::favicons_dir`, `menus::{BookmarksMenu, bookmarks_entries,
  bookmark_menu, bookmark_group_menu, bookmark_overflow_menu,
  bookmark_label}`, `ChromeContext::{bookmarks, show_bookmarks_bar,
  site_icons}`, `MenuRequest::{Bookmark, BookmarkGroup,
  BookmarkOverflow}`.

### Fixed

- Deleting the profile a browser runs (now also a guest's exit) left
  the directory behind on Windows with Chromium, which still holds a
  file in it when the shell tries: `profiles::delete_at_exit` retries
  for a moment and then leaves the removal to a detached helper that
  waits for the process to exit (PowerShell on Windows, `sh` on Unix),
  the way the updater reopens the browser.

### Changed

- Tabs, after Chromium's: the active tab's body is rounded at the top
  and flares out at the bottom through concave quarter circles into a
  new one-pixel edge along the strip's bottom (`Palette::strip_edge`),
  in the toolbar's fill with a one-pixel outline that the edge
  continues on either side, painted over its neighbours
  (`active_tab_body`; a collapsed folder chip holding the active tab
  takes the same shape). The other tabs are opaque fills lifted from
  the swatch towards white (idle 50%, hovered 60%, selected 70%;
  `Palette::{tab_idle, tab_hover, tab_selected}`) instead of faint
  veils over the strip's gradient, so a title reads on any swatch.
  Tab titles and folder names are a little smaller (12.5 px,
  `TAB_FONT_SIZE`) and take their ink from the fill they sit on
  (`Palette::ink_on`: dark on the lifted fills, light only on a
  dark-mode toolbar), where they used to be white on a dark swatch.
- The "☰" window menu button moved from the tab strip's right end to
  the toolbar's, right of the profile avatar, drawn as three strokes
  (`menu_button`) like the window controls. The strip's right end now
  holds only the window controls on a frameless window.
- The Profiles menu is shaped like Chromium's: the current profile and
  "Edit…", then, only when there are others, an "Other <brand>
  Profiles" heading over them, then "Add <brand> Profile…", "Open
  Guest Profile" and "Manage Profiles…". The "Delete Profile" submenu
  and the "No Other Profiles" line are gone: a profile is deleted from
  the Manage Profiles dialog or, for the current one, the Edit dialog.
  `menus::profiles_menu` takes the brand name first; `Profile` has a
  `guest` field (set by `resolve` and `sibling` from the marker file)
  and `Profile::others` and `siblings` leave guests out.
- `BrowserWindow::open` takes an optional `WindowGeometry`.
- `EngineInfo` has new fields, `find` and `downloads`;
  `menus::window_menu` takes `can_find` and `can_download` and
  `MenuBarInput` has both; `SettingsWindow::handle_event` takes whether
  the engine downloads. An engine that reported a download's progress
  as status text should report `EngineEvent::DownloadUpdated` instead.
- `menus::window_menu` and `MenuBarInput` take a `BookmarksMenu` (the
  bookmarks and whether the bar is shown) in place of `&Bookmarks`; the
  Bookmarks submenu is always enabled, since it holds the actions.
  `BrowserWindow::handle_event` takes the favicon cache's icons. A
  bookmark group named by an empty string is the bar ("Bookmarks bar"),
  where it used to be "Bookmarks".

- Updates over the air. A browser whose `Brand` names an
  `UpdateSource` (the URL of a `latest.toml` manifest; for a GitHub
  repository `…/releases/latest/download/latest.toml`) and carries a
  build number (`Brand::build`, from the `OSMENA_BUILD_NUMBER`
  environment variable at compile time through `update::build_number`)
  checks the manifest 15 seconds after it starts and every six hours,
  downloads the asset for its platform into `<brand data dir>/updates/`
  and verifies its SHA-256, and then shows a green "Restart to update"
  pill at the toolbar's right end. Clicking it (or the window menu's
  "Restart to update <brand>", the application menu's on macOS, or the
  settings window's button) quits and installs: on Windows a hidden
  helper waits for the exit, runs the NSIS installer silently (`/S`,
  which also closes other windows of the browser) and starts the same
  profile again; on macOS the running bundle is swapped for the
  unpacked one and reopened for the same profile. A failed check or
  download shows in the status area until dismissed. "Check for
  updates…" sits above Settings in the window menu and under About in
  the macOS application menu (disabled for a build with no number: a
  local build never updates itself); the settings window's new Updates
  section shows the running build, the "Check for updates and download
  them in the background" switch (`check_for_updates` in
  `settings.toml`, on by default), the status, "Check now", "Restart to
  update" and "Release notes". The hidden `--update-manifest <url>`
  flag points a numbered build at another manifest (a local server) for
  trying the flow. The model: `osmena_core::update` (`UpdateSource`,
  `BuildId`, `Manifest`, `Asset`, `AvailableUpdate`, `UpdateStatus`,
  `platform_key`, `build_number`), `Brand::{version, build, updates}`
  with `build_id`, `can_update` and `describe_build`, `Browser::update`,
  `Profile::updates_dir`, `Command::{CheckForUpdates, InstallUpdate,
  DismissUpdateFailure}`, `EngineAction::{CheckForUpdates,
  InstallUpdate}`, `menus::UpdateMenu`, `ChromeContext::update`, and
  `osmena_shell::update` (the thread, the download, the installers).
- Profiles have a name, a colour and an avatar, and can be made and
  deleted from the browser. The toolbar ends in the profile's avatar
  (its glyph, or the name's first letter, on the profile's colour),
  whose menu is the Profiles menu, the same one the macOS menu bar
  shows: the current profile (checked) and "Edit…", the other profiles
  by name (each starts a browser for it), "Add Profile…", and a "Delete
  Profile" submenu. "Edit…" and "Add Profile…" open the profile dialog
  over the page: the name ("Name your <brand> profile"), the theme
  colour (the chrome colour grid), the avatar (the initial, or a
  flat monochrome glyph offered in three tabs: "Sea creatures", 22 of
  them, "Emoji", the 24 most used emoji in Unicode's frequency
  ranking, and "Assorted", 24; `Avatar::PALETTES`, `AvatarPalette`)
  and, for a
  profile other than the default one, "Share bookmarks with the Default
  profile" (the profile reads and writes the default profile's
  `bookmarks.toml`; turning it off keeps a copy) and, when the engine
  runs extensions, "Copy extensions from the Default profile" (the
  default profile's extensions this one lacks are installed from the
  store; a new profile does it at its first start). The history is
  never shared. Deleting asks first; deleting the current profile
  starts the default profile, quits, and removes the directory on the
  way out; a profile open in another browser (`running.pid` in its
  directory names a live process) is refused. The model: `[profile]` in
  `settings.toml` (`ProfileSettings`: `name`, `avatar`,
  `share_bookmarks`, `copy_extensions`), `Avatar`, `ProfileEntry` and
  `Profile::siblings` (the other profiles with their names), `Browser::
  profiles` and `Browser::bookmarks_path`, `profile::directory_name_for`
  (a new profile's directory is the slug of its name), `ProfileForm`,
  `Command::{PromptEditProfile, PromptAddProfile, PromptDeleteProfile,
  SaveProfile, CreateProfile, DeleteProfile}`, `Prompt::{Profile,
  DeleteProfile}`, `EngineAction::{CreateProfile, DeleteProfile,
  SwitchBookmarks, CopyExtensionsFromDefault}`, `menus::profiles_menu`,
  `MenuRequest::Profiles`, `chrome::{paint_avatar, swatch_grid}`, and
  `extensions.toml` in the profile, the installed extensions as the
  engine last reported them, which is what another profile copies.
- A browser window's title names the profile when it is not the
  default one ("<brand> – Work").
- The chrome's typeface is Inter (SIL Open Font License, bundled in
  `osmena-chrome/assets/fonts`), with its medium weight for headings;
  egui's fonts stay behind it for the glyphs it lacks. `theme::install`
  sets it, with the shared style, on every window's egui context.
- The `Shell` chrome colour, a warm sand, light enough that the strip's
  text turns dark; and `Brand::chrome_color`, the swatch a fresh profile
  of that brand starts with (a required field: every brand chooses).
- The chrome colours are seven hues in three shades each, a pastel, the
  middle shade and a deeper, more natural one (`ChromeColor::FAMILIES`):
  Shell, Driftwood, Walnut; Mist, Slate, Graphite; Lagoon, Ocean, Abyss;
  Mint, Forest, Pine; Lavender, Plum, Aubergine; Blush, Rose, Wine;
  Peach, Amber, Umber. The eight earlier names keep their colours. The
  settings window and the profile dialog show them as a grid
  (`chrome::swatch_grid`, which replaces `swatch_row`), a hue per
  column; a new profile starts on the current colour's shade of the
  next hue.
- Avatars are drawn from a font of their own, `theme::AVATARS`: the
  current monochrome Noto Emoji (SIL Open Font License, bundled in
  `osmena-chrome/assets/fonts`), cut down to the avatars' glyphs, since
  egui's older copy lacks the newer emoji.
- The macOS menu bar: the application menu (About, Settings…,
  Services, Hide, Hide Others, Show All, Quit), File, Edit, View,
  History (Back, Forward, Home, Reopen Closed Tab, the ten most
  recently visited pages), Bookmarks (Bookmark This Tab… and the
  groups), Profiles (the current one checked, the others open a
  browser for that profile), Tab and Window (the system's, with the
  open windows). Every entry is a `Command` for the focused window or
  one the system carries out; the shortcuts shown are the keymap's.
  The Edit entries carry the standard chords and reach the page as
  `PageCommand`s, or a focused text field of the chrome or the
  settings window as the key presses they stand for. `menus::menu_bar`
  builds it, `native_menu::MenuBar` shows it; the shell rebuilds it
  after any event that changes what it shows.
- `Command::OpenProfile`: start a browser for another profile with no
  tabs (its new-window page). Nothing for the current profile.
- `MenuEntry::Disabled` (an item that cannot be picked and has no
  command) and `MenuEntry::System` (an item the system provides) for
  the menu bar; `native_menu::install_event_handler` and
  `take_menu_ids` route every menu pick through one queue the shell
  drains, for popups and the menu bar alike.

### Changed

- `Brand` has three new required fields, `version`, `build` and
  `updates`; `menus::window_menu` takes a `menus::UpdateMenu`, and
  `MenuBarInput` has an `updates` field; `SettingsWindow::handle_event`
  takes the update status and whether the build can update; the shell
  depends on `ureq` (rustls with the platform's trust store) and `sha2`.
- `menus::tab_menu` and `MenuBarInput` take the other profiles as
  `ProfileEntry`s (the "Open tab in profile" submenu shows their
  names), and `MenuBarInput::profile` names the current one;
  `BrowserWindow::open` takes the window's title; `ChromeContext`
  carries the brand and the profile's directory, name and avatar.
- Inputs share one padding (10 px by 5 px, `theme::INPUT_MARGIN`); the
  address bar and the launcher's field are pills; widgets, menus and
  windows round at 8, 10 and 12 px, matching the tabs; buttons have
  8 px by 4 px padding and text is a half point larger.
- A new tab (Ctrl+T, the "+" button) no longer opens a blank page. It
  opens the launcher: a large field over the window in which the user
  types an address or a search, with the history's matches under it
  (Up and Down pick one). Enter opens the result in a new tab; Escape
  or a click outside opens nothing. `Command::NewTab` without a URL now
  answers with `EngineAction::ShowLauncher`; the `new_tab_url` setting
  still names what a new window opens on, and the settings window
  labels it "New window URL".
- `FrameRef` carries `dirty`, the rectangles (`PixelRect`) that changed
  since the frame was last handed out, and the shell uploads only those
  to the page texture when the frame's size is unchanged. An engine
  that does not track them passes an empty slice, which means all of
  it.
- `EngineInput::MouseMove`, `MouseButton`, and `Wheel` carry the
  keyboard `modifiers` held at that moment, from the window's own
  modifier state. An engine must use them instead of remembering the
  modifiers of the last key event it saw: those go stale when a
  modifier is released while the window is not focused (Alt+Tab), or
  when its release was never delivered (the tab that got the press
  closed), and a stale Alt or Ctrl turns the next click on a link into
  a download or a background tab.
- Tabs in the strip are all one standard width (200 points) instead of
  each taking its title's width; when they no longer fit they all
  shrink alike, down to a minimum (64 points), and only then does the
  strip scroll. A title that does not fit is elided with an ellipsis,
  and a narrow inactive tab shows its close control only while hovered.
- The tab strip fades from the chrome colour at its top into the
  toolbar's fill at its bottom edge, so strip and toolbar meet without
  a line; the active tab, which shares the toolbar's fill, now sits on
  the strip without an edge under it (`Palette::strip_at`).

### Fixed

- The new-tab launcher opened dimmed, its field and suggestions under
  the grey backdrop, once a launcher had been cancelled by a click
  outside the box: that click raised the backdrop above the box in
  egui's layer order, and the two kept that order. The backdrop is now
  painted into the box's own layer, under it, and a press anywhere
  outside the box (the toolbar included) cancels the launcher.
- A tab shown or created in a window that did not have keyboard focus
  (a tab activated by a drag into a window behind another, a new tab in
  a window the user had left) was told it had focus, so two windows
  could each show a blinking caret and page key handlers thought they
  were foremost. Page focus now follows the window's.
- The window redrew continuously, spinning the engine each time, while
  the address bar or a prompt's field had focus (the caret blink asks
  egui for a repaint half a second ahead, and the shell treated that as
  a request for one now), and for as long as a tooltip was pending. The
  shell now takes egui's repaint requests through its callback and
  waits until the requested moment.
- A folder's drop-down list stayed open after a click on the page: the
  click went to the page, so the list never saw it. It now goes to the
  chrome, which closes the list, as a click outside any other popup
  does. A prompt (move to folder, bookmark, rename) is modal the same
  way: clicks on the page wait for the answer.
- A key or mouse button held in a page when the window lost focus
  (Alt+Tab, a click into another window) stayed down in the page: the
  system sends no release for it, and the real one, when it came, was
  dropped as a release nobody here saw pressed. The window now releases
  such keys and buttons in the page as it loses focus, each in the tab
  that got its press.
- A mouse button pressed in a page and released after a keyboard tab
  switch (Ctrl+Tab while dragging) released in the newly active tab,
  which had never seen the press, while the first tab kept the button
  down. The pointer capture now remembers the tab that got the press,
  as the key router does for keys, and sends it the moves and the
  release.
- macOS: the tab context menu, the page context menu, and the window
  menu opened along the bottom edge of the window instead of at the
  pointer. muda mirrors the y coordinate for an AppKit view with its
  origin at the bottom; winit's view has its origin at the top.

### Added

- Typing in the address bar drops the history's matches down under it;
  Up and Down put a match's address in the field, a click on one loads
  it.
- Browsing history: every page that finishes loading is remembered in
  the profile's `history.toml` with its title, visit count, and last
  visit (`History` in `osmena-core`; `EngineAction::SaveHistory` asks
  the shell to write it, which it does a few seconds after the last
  change and at exit). Blank, internal, and view-source pages are not
  kept; the least recently visited entry goes when there are 5000.
- Tabs are reordered by dragging them along the strip: the dragged
  tab (or selection) rides with the pointer, the others slide out of its
  way, and it lands where it is let go. Tabs also slide to their places
  after a close or any other reorder. A drag that leaves the window
  still moves the tabs to the window under the pointer or a new one.
- `Command::MoveTabs { tabs, index }` reorders tabs within their window;
  a tab dropped between two tabs of a folder joins it, one dropped
  anywhere else leaves its folder.
- The back and forward buttons of a mouse go back and forward in the
  active tab, wherever the pointer is over the window.
- `--exit-after <seconds>` (hidden from `--help`): the browser quits
  that long after its engine started, through the normal Quit path,
  after logging each open tab's title and URL. For scripted smoke tests
  of a build: a CI job can start the browser on a page, let it load,
  and check the log and the exit code.
- The page's context menu, shaped like Chromium's, over what the engine
  finds under the pointer: a link opens in a new tab (beside the opener,
  without taking its place) or a new window, is saved, or has its
  address copied; an image opens in a new tab, is saved, copied, or has
  its address copied; a video or audio loops, shows its controls, is
  saved, or has its address copied; selected text is copied, searched,
  or printed; an editable field gets spelling suggestions, undo, redo,
  cut, copy, paste, paste as plain text, delete, and select all, with
  their shortcuts; a plain page gets back, forward, reload, save, print,
  and view source; "Inspect" is last. Entries whose tool the engine
  lacks are left out (`EngineInfo::page_tools`).
- A search for address-bar text that is not a URL, and for selected
  text from the page menu: `[search]` in `settings.toml` names the
  provider and its URL (`{query}` stands for the text; a Google search
  by default), editable in the settings window's General section. A
  command-line argument that is not a URL is searched too.
- A page's request for a new tab says whether it should open in the
  background (a middle- or Ctrl-click) or in a new window (Shift-click);
  background tabs open beside the opener, in its folder, and leave the
  active tab alone.
- `osmena-core`: `PageContext`, `Media`, `MediaKind`, `EditState`,
  `Misspelling`, `PageCommand`, `PageTools` (`EngineInfo::page_tools`),
  `SearchSettings` (`Settings::search`), `RgbaImage` (`Favicon` is now
  an alias of it), `Command::{Search, SearchInNewTab, NewBackgroundTab,
  OpenInNewWindow, CopyText, Page, ContextMenuClosed}`,
  `EngineAction::{CreateHiddenTab, CopyText, Page, ContextMenuClosed}`,
  `EngineEvent::{NewWindowRequested, ContextMenuRequested,
  ClipboardImage}`.
- `osmena-engine`: `TabHost::{page_command, context_menu_closed}`,
  defaulted to nothing.
- `osmena-chrome`: `menus::page_menu`; menu labels show a literal `&`.
- `osmena-shell`: the clipboard (`arboard`) for "Copy link address",
  "Copy image address", and "Copy image".

- Tab folders and bookmark groups, from the tab context menu, which
  gains "Close all selected", "Move tab(s) to folder…", and "Bookmark
  all selected…". Moving to a folder asks for a name (prefilled "Folder
  A", "Folder B", … or an existing folder of the window); the folder's
  tabs sit together in the strip behind one chip that, collapsed, shows
  the name and count and lists its tabs on a click, and, expanded, is
  followed by its tabs. The chip's menu expands or collapses, renames,
  ungroups, or closes the folder. Bookmarking asks for a group name or
  an existing group; groups persist in `bookmarks.toml` in the profile
  and appear under "Bookmarks" in the window menu, each with "Open all"
  and its pages.
- `osmena-core`: `Folder`, `FolderId`, `StripItem`, `Tab::folder`,
  `Window::{folders, folder, folder_tabs, strip_items,
  suggested_folder_name}`, `Browser::{bookmarks, window_of_folder}`,
  `Bookmarks` (`bookmarks.rs`), `FolderTarget`, `Prompt`,
  `Command::{MoveTabsToFolder, SetFolderExpanded, RenameFolder, Ungroup,
  CloseFolder, BookmarkTabs, OpenBookmarkGroup, PromptMoveToFolder,
  PromptBookmarkTabs, PromptRenameFolder}`, `EngineAction::{SaveBookmarks,
  ShowPrompt}`, `Profile::bookmarks_path`.
- `osmena-chrome`: `MenuRequest::Folder`, `menus::folder_menu`,
  `ChromeState::{open_prompt, has_prompt}`; the chrome draws prompts as a
  small window over the page.

### Fixed

- The address bar copies and pastes through the system clipboard
  (egui-winit's `clipboard` feature); before, Ctrl+V in it read a
  private clipboard of egui's own and never what another program (or
  "Copy link address") had put there.

### Changed

- `menus::window_menu` takes the bookmarks; `tab_menu` has three more
  entries.
- `EngineEvent::NewTabRequested` carries `background`;
  `EngineAction::AdoptTab` carries `background`. The address bar issues
  `Command::Search` for text that is not a URL instead of ignoring it.
- Browser extensions, for engines that run them: the toolbar ends in a
  puzzle-piece button whose menu lists the installed extensions (click
  one to open its action's popup), a "Pin to toolbar" submenu, and the
  ways to add one (the extension on the active tab's store page, the
  store itself, an unpacked directory); pinned extensions sit as icons
  beside the address bar. The settings window gains an Extensions
  section: enabled, in toolbar, remove, load unpacked, install by store
  URL or id. Pinned ids persist as `pinned_extensions` in
  `settings.toml`.
- `osmena-core`: `Extension`, `ExtensionSource`, `Browser::extensions`
  (with `pinned_extensions`, `extension`, `is_pinned`),
  `Settings::pinned_extensions`, `EngineInfo::extensions` with
  `ExtensionSupport` (store name, URL, and the store page's item id),
  `Command::{OpenExtensionAction, PinExtension, SetExtensionEnabled,
  UninstallExtension, InstallExtension}`,
  `EngineAction::{SaveSettings, OpenExtensionAction, SetExtensionEnabled,
  UninstallExtension, InstallExtension}`, and
  `EngineEvent::ExtensionsChanged`.
- `osmena-engine`: `Engine::{install_extension, set_extension_enabled,
  uninstall_extension}` and `TabHost::{open_extension_action,
  close_extension_popups}`, all defaulted to nothing, and `ScreenRect`.
- `osmena-chrome`: `ChromeContext::pinned`, `MenuRequest::Extensions`,
  `menus::extensions_menu`, `MenuEntry::Check` (a check item, shown as a
  native check mark), and `ChromeState::{action_anchor,
  extensions_menu_anchor}`.

### Changed

- `EngineInfo` has a new field, `extensions`; an engine without them sets
  it to `None`.
- `SettingsWindow::handle_event` takes the extension list and support;
  `take_commands` returns what its Extensions section asked for.

- Browser windows open without the system title bar: the tab strip is
  the title bar (drag its empty space to move the window, double-click
  it to maximize, right-click it for the system menu on Windows) and,
  except on macOS, ends in minimize, maximize, and close controls; the
  window's edges still resize it. A new setting, "Use the system title
  bar and borders" (`system_title_bar` in `settings.toml`, off by
  default), restores the system's frame; on macOS it applies to windows
  opened afterwards.
- Chromium-style default shortcuts, and new commands behind them: reopen
  closed tab (`Ctrl+Shift+T`), switch to tab 1 to 8 and to the last tab
  (`Ctrl+1` to `Ctrl+9`), open homepage (`Alt+Home`; `Cmd+Shift+H` on
  macOS), full screen (`F11`; `Ctrl+Cmd+F`), close tab also on `Ctrl+F4`,
  next and previous tab also on `Ctrl+PgDn`/`Ctrl+PgUp`, and the address
  bar also on `Alt+D`. The window menu lists the new commands. The Command
  key stands in for Ctrl on macOS throughout.
- A keyboard shortcuts editor in the settings window, laid out like a
  game's controls screen: every action has a primary and a secondary
  slot; click one and press the new chord (Esc keeps the old one,
  Backspace clears it, right-click clears it); a chord in use moves to
  the action it is given to, and a note says what lost it. "Reset to
  defaults" restores the platform's bindings. Changes persist to
  `keymap.toml` in the profile (`[bindings]`, one array of chords per
  action; an action left out keeps its default), which hand edits may
  also change; a chord that does not parse is reported at startup like a
  malformed `settings.toml`.
- `osmena-core`: `Command::{ActivateTabAt, ActivateLastTab,
  ReopenClosedTab, Home, ToggleFullscreen}`, `EngineAction::SetFullscreen`,
  `Window::fullscreen`, `Browser::closed_tabs`; `CommandKind` has
  `name`, `label`, and `from_name`; `Keymap` has `chords_for`,
  `set_chords`, `set_slot`, `unbind`, `to_toml`, `parse`, `load`, and
  `save`; `KeyChord` displays and parses as `Ctrl+Shift+KeyT`.
- `osmena-chrome`: `ChromeContext::{frameless, maximized}`,
  `WindowRequest`, `routing::resize_edge`, and `chrome::describe_chord`
  is public; `menus::window_menu` takes whether a closed tab can be
  reopened.
- `osmena-core`: the browser model, commands, events, input, keymap,
  settings, and profiles extracted from Paladin and Nautilus, plus `Brand`
  and `EngineInfo` for the strings and facts that differed between them.
- `osmena-engine`: the `Engine`, `TabHost`, and `Surface` traits, the
  `PagePaint` handoff (blit or pixel frame), and a glutin `Surface` behind
  the `glutin` feature.
- `osmena-chrome`: the egui chrome, native menus, routing, key utilities,
  icon, and fatal dialog, parameterised by brand and engine.
- `osmena-shell`: the winit application, browser window, settings window,
  process glue, and `run`, generic over `Engine`.
- `osmena-xtask`: icon generation as a library, for vector logos and for
  SVGs that frame raster artwork.
