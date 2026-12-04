# Tab Sleeping, Frame Release and Redraw Cost Design

## Summary

This plan lets the browser discard background tabs that have been hidden
for a set time (5, 10, 15 or 30 minutes, or Off), so their memory is
returned. A discarded tab stays in the strip with its address, title and
icon, and it reloads when the user shows it. Two smaller pieces of work
ride along because one memory review found all three problems together.
The first is releasing the retained frame and GPU texture of hidden tabs
that are still live. The second is cutting the redraw cost on the main
thread: the browser redraws continuously while nothing changes, and it
does needless work per frame.

The approach follows a pattern the codebase already uses for warming
restored tabs: the shell keeps the clock, and the pure model decides. The
shell notes when each tab was hidden and sends a "sleep this tab" command
once the timeout passes. The model refuses it for tabs that must stay
awake, such as the active tab, a crashed tab, or a tab using the camera.
Otherwise the model asks the engine whether sleeping is safe. The engine
(Chromium through CEF, in Nautilus) refuses if DevTools is open, a
download is running, or a script in the page finds playing audio or edited
form fields. If the engine allows it, the model puts the tab in the state
a restored, not yet loaded tab has, and the engine tab is closed. Showing
the tab later reloads it through the existing path, and a "Memory saved"
chip appears in the toolbar. The work is phased so each part can be
measured alone: a scripted run records footprint and idle CPU first, then
the redraw fixes and the frame release, then the sleeping contract, the
timers and the chip, and Nautilus's answer.

## Definition of Done

Confirmed by the owner on 2026-12-03.

**Tab sleeping**

1. A background tab hidden for the timeout is discarded: its browser is
   closed, it stays in the strip with its address, title and icon, and it
   reloads when shown.
2. Settings offer 5, 10, 15 (default) or 30 minutes, or Off, for the whole
   browser.
3. Chrome's exemptions apply: the active tab, audio playing now or in the
   last minute, camera, microphone or screen capture, DevTools or an
   extension's debugger attached, unsaved form edits, an active download,
   non-web pages and PDFs. Any of these the engine cannot detect through
   CEF is named in the design with how it will be found out, or listed as
   not covered.
4. On return to a slept tab, a chip in the address bar says memory was
   saved.
5. A scripted run measures the footprint before and after.

**Also in this plan** (the owner chose "all three")

6. A hidden live tab's retained frame and page texture are released
   (about 37 MB per tab at 3024x1564 in the review's measurement), and
   the tab paints again when shown.
7. The redraw cost on the main thread is cut: what asks for redraws while
   nothing changes is found and stopped, and the per-frame costs the
   review measured (the context update, the history sort) are removed.

**Out of scope**

- Restoring a slept tab's back/forward history (the loss is accepted for
  now; CEF has no API for it, CEF issue 4388).
- Freezing pages.
- Sleeping on memory pressure.
- Shared-texture painting.

## Glossary

- **Tab sleeping (discarding)**: Closing a background tab's browser to free memory while keeping its entry in the strip; the page reloads when the tab is shown.
- **Deferred tab**: A tab in the strip with no engine tab behind it, as after a session restore. Sleeping reuses this state.
- **Warming**: Loading restored tabs one by one in hidden engine tabs so they get titles and favicons. Sleeping copies its structure: the shell ticks, the model decides.
- **Command / EngineAction / EngineEvent**: The three vocabularies of the data flow. The chrome or keymap emits a `Command`, the pure `dispatch` updates the model and returns `EngineAction`s for the shell to forward to the engine, and engine callbacks come back as `EngineEvent`s folded in by the pure `apply`.
- **TabHost**: The osmena-engine trait through which the shell talks to one window's engine tabs. New methods are defaulted so engines that do not implement them need no change.
- **Engine contract**: The traits (`Engine`, `TabHost`, `Surface`) and the `PagePaint` handoff that an engine crate implements without seeing egui or winit.
- **Nautilus / Paladin**: The two browsers built on osmena, on Chromium (through CEF) and Servo. This plan's engine side is Nautilus only.
- **CEF (Chromium Embedded Framework)**: The embedding API Nautilus uses for Chromium. It has no way to restore navigation entries (CEF issue 4388), which is why a slept tab loses its Back history.
- **Runtime.evaluate (DevTools)**: A DevTools-protocol call that runs a script in a page. Nautilus uses it to detect playing audio and edited form fields.
- **SleepVerdict / SleepRefusal**: The engine's answer: `May`, or `Refused` with a reason. The reasons are for logs and tests; the model treats all refusals alike.
- **Hidden-since time**: The new per-tab time the shell keeps to know when a hidden tab has reached the timeout.
- **Frame / PagePaint::Frame**: The page's pixels in memory, which Nautilus's engine hands to the shell, which uploads them to a texture. Frame release empties it for long-hidden tabs.
- **Page texture**: The GL texture the shell keeps per tab to draw its page; destroyed for views not shown for 30 s.
- **show_view**: Nautilus's call that shows a hidden view again and invalidates it so the page repaints in full.
- **Footprint**: macOS's per-process memory figure, used by the measurement run, by process kind (browser, GPU, renderer).
- **GPU process / renderer process**: Chromium's separate processes for graphics and for page content.
- **egui `repaint_causes()`**: egui's report of what asked for a redraw; logged to find the source of idle repaints.
- **Occluded window**: A window fully covered by others (winit's `WindowEvent::Occluded`).
- **Make current**: Binding a GL context to the thread. On macOS glutin updates the context every time, which costs a round trip to the window server.
- **Chip (`zoom_chip`)**: A small indicator in the toolbar with a popup menu; the "Memory saved" chip copies its style.
- **Session file**: The on-disk record of windows and tabs. The `slept` mark is not written to it.
- **test-hooks bundle**: A Nautilus build with the scripted runs' hooks, used by the measurement run with a short test timeout.

## Architecture

Three pieces of work share this plan because one review found them
together (the measurements are under "Additional Considerations"). They
touch different code and are ordered so each can be measured alone.

### Tab sleeping

The approach chosen: the model decides, and asks the engine at the moment
a tab is a candidate. Nothing tracks pages continuously.

A slept tab is a deferred tab. `Tab::deferred` (`osmena-core/src/model.rs`)
already means "a tab of the strip with no engine tab", `show_tab`
(`osmena-core/src/command.rs`) already creates the engine tab when one is
shown, and the extension bridge already reports a tab that loses its
browser as `discarded`. What is new is the way in.

- **Shell** (`osmena-shell/src/app.rs`): keeps a "hidden since" time per
  live tab beside the warm timers. In `about_to_wait`, before `sync_strip`,
  a tab hidden for `Settings::tab_sleep` gets `Command::SleepTab(tab)`. A
  tab that was refused, or that did not sleep, is re-armed for another full
  timeout. A settings change re-arms every tab; Off clears the timers.
- **Model** (`osmena-core`): `SleepTab` is refused, with no action, for a
  window's active tab; a tab that is deferred, warming, crashed, blocked or
  unresponsive; a tab capturing the camera or microphone (`Tab::capture`);
  a tab showing its own side panel (`Tab::panel`); a tab whose address is
  not `http` or `https`; and when the setting is Off. Otherwise the tab is
  marked as asking and the answer is `EngineAction::AskSleep(tab)`.
- **Engine contract** (`osmena-engine`): one defaulted method and one
  event. An engine that does not implement the method never answers, so
  nothing sleeps there.
- **Model, on the answer**: on `May`, for a tab still asking and still not
  active, set `deferred`, clear `load`, `capture` and `unresponsive`, set
  `slept`, and answer `EngineAction::CloseTab`. On `Refused`, or for a tab
  that became active or navigated meanwhile, clear the asking mark and do
  nothing else. `UrlChanged` and activation clear the asking mark.

The contract:

```rust
// osmena-core/src/settings.rs
#[serde(rename_all = "kebab-case")]
pub enum TabSleep { Off, Min5, Min10, #[default] Min15, Min30 }
// Settings { tab_sleep: TabSleep, .. }; TabSleep::timeout() -> Option<Duration>

// osmena-core/src/command.rs
Command::SleepTab(TabId)
EngineAction::AskSleep(TabId)

// osmena-core/src/event.rs
EngineEvent::SleepAnswer { tab: TabId, verdict: SleepVerdict }
pub enum SleepVerdict { May, Refused(SleepRefusal) }
pub enum SleepRefusal {
    DevTools, Debugger, Audio, FormEdits, Download, Popup, Busy, NoAnswer,
}

// osmena-core/src/model.rs
// Tab { asking_sleep: bool, slept: bool, .. }

// osmena-engine/src/lib.rs, TabHost
fn ask_sleep(&self, _tab: TabId) {}
```

`SleepRefusal` is for the run log and the tests; the model treats every
refusal alike.

**Nautilus's answer** (`nautilus-engine/src/host.rs`, with a pure verdict
function beside `facts.rs`): refused at once when the tab has DevTools
open (`host.has_dev_tools()`), an extension's debugger (`ViewState::debugged`),
a drag, a pending media request or an unresponsive callback (`Busy`), a
live popup it opened (`Popup`), or a download in progress that its client
started (`Download`). Otherwise one script is evaluated in the page through
DevTools (`Runtime.evaluate`, the way the extension manager and the relay
evaluate): `Audio` when any media element is playing and not muted,
`FormEdits` when any `input`, `textarea` or `select` differs from its
default value or selection or any element is `contenteditable` and focused.
No answer within 2 s is `NoAnswer`.

**The slept mark and the chip.** `Tab::slept` tells a slept tab from a
restored one. It is not written to the session file. While the active tab
has it and is no longer deferred, `osmena-chrome/src/chrome.rs` draws a
"Memory saved" chip beside `zoom_chip`, in its style; a click opens a popup
menu that says "This tab was put to sleep in the background, and has been
reloaded. The time set in Settings is 15 minutes." (the time set, not a
time the tab waited; with Off, the first sentence alone), with a smaller
line saying that its Back history and anything typed in it were not kept,
and an entry that opens the settings window. The mark is cleared at the
tab's next `UrlChanged` to another page or when the tab is next hidden. The
chip shows no figure: the engine has no per-tab memory number.

**The setting.** A drop-down row in `draw_general`
(`osmena-shell/src/settings_window.rs`), like Page zoom's, with a note
that a slept tab reloads and loses its Back history.

**Extensions.** `chrome.tabs.discard` (`nautilus-engine/src/bridge/router.rs`)
becomes an `ExtensionRequest` that runs `SleepTab`, under the same rules.

### Frame release

- **Engine** (`nautilus-engine/src/host.rs`, `delegate.rs`, `frame.rs`): a
  view that has been hidden and not painting for 30 s has its `Frame`
  emptied, popup and drag images included. A view kept painting for a
  debugger, or paused for a popup widget, keeps its frame.
  `delegate::show_view` already invalidates, so the page paints in full
  when shown.
- **Shell** (`osmena-shell/src/window.rs`): after a frame, a page texture
  whose view has been neither the window's active tab nor its shown side
  panel for 30 s is destroyed (an extension of `drop_stale_textures`).

No contract change: `paint_page` already hands out nothing for an empty
frame, and the shell already draws white for a view with no texture.

### Redraw cost

1. A debug line logs egui's `repaint_causes()` so the source of an idle
   repaint is named in the run log.
2. `throbber` (`osmena-chrome/src/chrome.rs`) asks for repaints only for a
   window's active tab; a background tab's spinner is drawn still.
3. `BrowserWindow` (`osmena-shell/src/window.rs`) records
   `WindowEvent::Occluded` and minimisation. While covered or minimised it
   draws nothing, its repaint deadline is `None`, and its active tab is
   hidden through `TabHost::hide` and shown again through `TabHost::show`.
4. The glutin surface (`osmena-engine/src/glutin.rs`) makes its context
   current only when it is not already, so `begin_frame` twice a frame no
   longer costs two context updates.
5. The macOS menu bar (`osmena-shell/src/shell.rs`, `app.rs`,
   `osmena-chrome/src/menus.rs`) is rebuilt only when the model, the front
   window or the focus changed, and takes its recent pages without sorting
   the whole history.

### Measurement

`ci/memory/run.sh` in nautilus (macOS, the `test-hooks` bundle, a scratch
`--data-dir`, not in CI): N tabs of local pages, each process's footprint
by kind from `footprint`, a wait past a test-only short timeout, the
footprints again, the difference per slept tab, and the browser process's
CPU time over an idle minute. Judged by its exit status, like the other
scripted runs.

## Existing Patterns

Followed:

- **The shell ticks, the model decides.** Warming works this way:
  the shell keeps `Instant`s (`warm_next`, `Warm` in `app.rs`) and sends
  `Command::WarmTab(id)`, which the model answers with nothing when the tab
  does not qualify. `SleepTab` is the same shape, and its tick runs before
  `sync_strip` as `tick_warms` does.
- **A question the engine answers later** is an action and an event, as
  `AskMediaAccess` and `MediaAccessRequested` are, with a defaulted
  `TabHost` method so an engine without it needs nothing.
- **A setting** is a kebab-case enum on `Settings` (`ChromeColor`,
  `launch::Units`), edited in place by the settings window, with side
  effects in `ProfileApp::settings_changed`.
- **A toolbar chip** follows `zoom_chip` and its popup menu.
- **Closing an engine tab while the model's tab stays** is what `warm_done`
  does; the host's own close reports no `TabClosed`.
- **A view is shown again through `show_view`** (Nautilus's C16), which the
  frame release and the occlusion handling both rely on.
- **Scripts run in a page through DevTools `Runtime.evaluate`** with an id
  of the caller's own, as `extensions.rs` and `bridge/relay.rs` do.
- **Scripted runs** live under `ci/`, take `--data-dir`, and are judged by
  exit status.

New: `Tab::deferred` now has two ways in, restored and slept, told apart
by `Tab::slept`. Nothing recorded when a tab was last shown before; the
shell's hidden-since times are new state.

## Implementation Phases

<!-- START_PHASE_1 -->
### Phase 1: The measurement run
**Goal:** A repeatable footprint and idle-CPU figure before anything changes.

**Components:**
- `ci/memory/run.sh` and its judge in nautilus: launch, tabs of local pages under `ci/memory/pages/`, `footprint` by process kind, idle CPU time
- README entry under Tests in nautilus

**Dependencies:** None

**Done when:** The run exits 0 on the current bundle and prints per-kind footprints for N live tabs and the browser process's idle CPU time; the figures are recorded in the README as the baseline
<!-- END_PHASE_1 -->

<!-- START_PHASE_2 -->
### Phase 2: Redraw cost in the chrome and the surface
**Goal:** No repaint is asked for while nothing changes, and a frame costs one context update.

**Components:**
- Repaint-cause debug line in `osmena-shell/src/window.rs`
- `throbber` and `TabState` in `osmena-chrome/src/chrome.rs`: only the active tab's spinner turns
- `osmena-engine/src/glutin.rs`: make-current only when needed
- Menu bar: `osmena-shell/src/shell.rs` `sync_menu_bar`, `app.rs` `menu_bar_entries`, `osmena-chrome/src/menus.rs` recent pages

**Dependencies:** Phase 1 (the baseline)

**Done when:** Tests hold that a background loading tab asks for no repaint, that the recent pages are the ten latest without a full sort, and that the menu bar is rebuilt only on a change; the cause of the idle redraw seen on the owner's browser is named from the run log
<!-- END_PHASE_2 -->

<!-- START_PHASE_3 -->
### Phase 3: Covered and minimised windows
**Goal:** A window nobody can see draws nothing and its tab is hidden.

**Components:**
- `BrowserWindow` in `osmena-shell/src/window.rs`: the occluded state, `redraw_deadline`, hide and show of the active tab
- A pure function for the state's transitions, with tests

**Dependencies:** Phase 2

**Done when:** Tests hold the transitions (covered, uncovered, minimised, restored, focus gained while covered); the measurement run shows the idle CPU of a minimised window
<!-- END_PHASE_3 -->

<!-- START_PHASE_4 -->
### Phase 4: Frame and texture release
**Goal:** A hidden live tab holds no pixels in the browser process after 30 s.

**Components:**
- `nautilus-engine/src/frame.rs`, `host.rs`, `delegate.rs`: the frame emptied for a view hidden and not painting for 30 s
- `osmena-shell/src/window.rs`: textures of views not shown for 30 s destroyed after the frame

**Dependencies:** Phase 1

**Done when:** Tests hold that a hidden view's frame is emptied after the wait and kept for a debugged or paused view, and that the shell drops and recreates a texture; the measurement run shows the browser process's footprint per hidden tab before and after
<!-- END_PHASE_4 -->

<!-- START_PHASE_5 -->
### Phase 5: Sleeping in the model and the contract
**Goal:** The model can put a tab to sleep on the engine's word.

**Components:**
- `TabSleep` and `Settings::tab_sleep` in `osmena-core/src/settings.rs`
- `Command::SleepTab`, `EngineAction::AskSleep` in `osmena-core/src/command.rs`
- `EngineEvent::SleepAnswer`, `SleepVerdict`, `SleepRefusal` in `osmena-core/src/event.rs`
- `Tab::asking_sleep`, `Tab::slept` in `osmena-core/src/model.rs`
- `TabHost::ask_sleep` in `osmena-engine/src/lib.rs`
- README and CHANGELOG entries in osmena

**Dependencies:** None

**Done when:** Unit tests hold every refusal of `SleepTab`, the sleep on `May`, nothing on `Refused`, the answer ignored after activation or navigation, the wake through `show_tab`, and that `slept` is not in the session
<!-- END_PHASE_5 -->

<!-- START_PHASE_6 -->
### Phase 6: The timers, the setting and the chip
**Goal:** The shell sleeps tabs on the timeout, and the user can set it and see it.

**Components:**
- Hidden-since times and the sleep tick in `osmena-shell/src/app.rs`, and `settings_changed`
- The `AskSleep` action forwarded to `TabHost::ask_sleep`
- The Tab sleep row in `osmena-shell/src/settings_window.rs`
- The "Memory saved" chip and its menu in `osmena-chrome/src/chrome.rs`
- The run log's lines for a sleep and a refusal

**Dependencies:** Phase 5

**Done when:** Tests hold the tick (due, not due, re-armed after a refusal, cleared by Off, re-armed by a change), the chip shown for a woken slept tab and gone after navigation, and the settings row; a sheet shows the chip
<!-- END_PHASE_6 -->

<!-- START_PHASE_7 -->
### Phase 7: Nautilus's answer
**Goal:** Nautilus answers `ask_sleep` with Chrome's exemptions as far as it can know them.

**Components:**
- The verdict function (pure) and `TabHost::ask_sleep` in `nautilus-engine`
- The page script and its DevTools evaluation, with the 2 s bound
- Opener and download tracking on `ViewState` in `delegate.rs`
- `tabs.discard` routed to the sleep request in `bridge/router.rs`
- The osmena pins moved

**Dependencies:** Phases 5 and 6

**Done when:** Unit tests hold each refusal of the verdict function; the page script's behaviour is checked where it runs (playing and paused media, muted media, edited and untouched fields); the measurement run sleeps tabs on the short test timeout and prints the footprint freed per tab
<!-- END_PHASE_7 -->

<!-- START_PHASE_8 -->
### Phase 8: Checks by hand and the documents
**Goal:** The feature is seen working and written down.

**Components:**
- README checklist items in nautilus: a playing video stays awake, a half-filled form stays awake, a tab with DevTools stays awake, a slept tab reloads with the chip, a covered window stops drawing
- CHANGELOG entries in both repositories; conventions in both `CLAUDE.md` files and their `AGENTS.md` mirrors
- The measurement's before and after figures

**Dependencies:** Phases 1 to 7

**Done when:** The scripted runs listed in nautilus's `CLAUDE.md` for an osmena bump pass, the checklist items are performed or listed as not performed, and the documents are current
<!-- END_PHASE_8 -->

## Additional Considerations

**Not covered, by decision.** Sound from Web Audio with no media element;
edits in a rich-text editor that is not a form field and not focused;
Chrome's "audio in the last minute" (here: audio at the moment of asking);
USB and Bluetooth connections; pinned tabs, which the strip does not have;
a per-site list of pages that never sleep; a "sleep this tab" menu entry.

**What a slept tab loses.** Its Back and Forward history, scroll position,
anything typed that the form check missed, and a page reached by a form
post, which reloads as a plain request. The engine has no way to restore
navigation entries (CEF issue 4388).

**A tab that wakes records a visit** in the history, as any load does.

**Downloads.** Whether a download survives its browser's close is not
verified, which is why a tab whose client started one in progress is
refused.

**The white moment.** A tab shown after its pixels were released is white
until the engine's first paint. If the measured time is long, the fallback
is a small downscaled copy kept at release and stretched until the paint;
it is not built unless the measurement asks for it.

**Left for later.** The swap interval and pacing redraws by hand; painting
through shared textures; freezing; sleeping on memory pressure.

**The review's measurements** (the owner's browser, build 111, macOS 15.5,
24 GB, 2026-12-03). 76 tabs, 21 live, 2 shown: 9.4 GB of footprint, of
which page renderers 5.2 GB (192 MB average), the GPU process 1.9 GB and
the browser process 1.7 GB. Per live view at 3024x1564: a GL texture of
18.8 MB and a frame of 18 MB in the browser process, and about 2.5
bitmaps of 18 MB and a surface of 19 MB in the GPU process, which only
closing the browser is expected to free. The browser process averaged
about 10% of a core; a 5 s sample found its main thread redrawing
continuously with no new page pixels, 70% of the time waiting in the
buffer swap and 9% in the context update.
