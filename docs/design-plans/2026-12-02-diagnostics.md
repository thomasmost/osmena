# Diagnostics Design

## Summary

This design gives osmena, the shared browser shell, a way to record what
a browser was doing when it froze, crashed or stopped answering the
pointer, and has Nautilus (the Chromium/CEF browser) supply the engine's
side. Everything is recorded inside the browser process by one recorder
that the main thread, the logger, the panic hook and a watchdog thread
all reach. It keeps a bounded journal of what the shell did and received
(commands, engine events, pointer presses with the side and view that
routing chose, native menus and dialogs), the log lines a tee copies on
their way to the browser's own logger, the run's incidents, and the last
snapshot of state the main thread published. Every line goes to a run
log on disk in one unbuffered write, so a process that dies leaves it
behind. Pure code in `osmena-core` turns a snapshot into ranked
findings, each naming the file that owns the state, and renders one
Markdown report per incident. A chained panic hook writes its report on
the panicking thread. The watchdog posts a beat to the event loop once a
second and judges the answer: 2 s unanswered begins a stall, 15 s is a
hang, which the watchdog writes up itself, on macOS with every thread's
stack from the system's `sample` tool. A second process, the browser's
own executable started as an exit watcher, reads a pipe the browser
holds and composes a post-mortem from the run log when the pipe closes
without the word `clean`; the next start writes it if the watcher could
not.

A Diagnostics panel, opened by a reserved command so that no page can
swallow or stall its chord, is an overlay drawn like the Launch Panel
and worked by keys alone. It shows live input facts, a pointer test and
the incidents, and it saves or copies a report, shows the reports folder
and resets input. Answering a beat is also when the main thread checks
itself. On macOS it reconciles each focused window's pointer capture
with the buttons the system reports down (also as soon as a native menu
or dialog returns) and looks for a pointer that moves over the window
while no event arrives. The chrome drops any hold on the pointer whose
popup is gone or cannot be drawn, and Nautilus drops a view's drag and
pause state when its renderer ends. Stuck input with a known cause is
healed and recorded as an incident; pointer starvation is only recorded,
its cause being unknown. Two boundaries contain panics. The shell makes
every call into an open profile through one boundary that catches a
panic, tears that profile down and reopens its windows from its session;
in Nautilus every CEF handler method runs under a guard that answers the
method's default and reports an engine error instead of aborting the
process. A page whose renderer has not answered for 15 s gets a "not
responding" bar with Wait and Stop. Every new engine trait method is
defaulted, so Paladin needs no change and picks the shared parts up at
its next pin bump. Work runs in eight phases across two repositories:
six in osmena (the vocabulary and report, the recorder and panic hook,
the watchdog and exit watcher, the panel, stuck input, containment),
then Nautilus's adoption with a scripted run of its bundle, then
acceptance by hand on the Mac.

## Definition of Done

**Deliverables**

1. **Recorder and automatic detection**, in osmena (shared), with
   Nautilus wiring its logger and engine facts. A durable run log, and a
   report written automatically for: a panic; a main-thread hang
   (all-thread stacks on macOS); an unclean previous exit; a crashed or
   unresponsive tab; an engine error; a wedged input state (pointer
   events not reaching the window, or a capture or popup hold that
   outlived its cause). A death of the browser process that nothing
   inside it could report (a native crash, a kill) is written up at once
   by a small exit watcher, a child process that waits for the browser
   to end, and at the next start if the watcher could not.
2. **A report is one Markdown file per incident** under
   `<data dir>/diagnostics/`, written for an agent: what happened,
   ranked findings naming the code that owns the state, a snapshot
   (windows, tabs, pointer and key routing, the OS's own view: this
   process's windows, sheets, pointer, buttons; engine facts per view),
   journal and log tails, stacks, and the paths of the system's own
   reports. URLs without query; never typed text.
3. **Shift+Opt+Cmd+D (Ctrl+Shift+Alt+D on Windows) opens a Diagnostics
   panel** over the window: keyboard-driven throughout, a reserved
   command so no page can swallow or stall it. Live input facts with a
   pointer test, the incidents, and actions: save report, copy, reveal
   folder, reset input.
4. **Tier 2: stuck input is healed where the cause is known** and
   recorded as an incident (capture reconciled with the OS's buttons
   after native menus and dialogs and on a periodic check; chrome holds
   whose popup is gone or cannot be drawn; engine drag and pause state
   dropped when its renderer dies).
5. **Tier 3: failures are contained.** A panic in one profile's turn
   restarts that profile's windows in place from its session; a panic in
   a Nautilus engine callback is contained instead of aborting; a page
   hung 15 s shows "not responding" with Wait and Stop.
6. **The error-boundary analysis**, written into this document.

**Success**

- A scripted wedge: the panel opens by keyboard and the saved report
  names the wedge.
- An induced panic and an induced 20 s main-thread block each leave a
  report; the panic does not end the browser.
- A browser killed outright leaves a post-mortem without being started
  again.
- osmena CI green on macOS and Windows; Nautilus CI green.

**Out of scope**

- Sending reports anywhere.
- A monitor process that the journal is streamed to, and minidumps for
  native crashes (the post-mortem embeds the system's `.ips` file
  instead; the exit watcher only waits for the end and reads the run
  log).
- On Windows: hang stacks and the OS-level pointer probes (macOS first;
  Windows gets the recorder, panel and reports).
- Ending a hung browser automatically.
- Paladin: no changes and no build now; it gets the shared parts at its
  next pin bump.
- Root-causing today's mouse bug before the tooling exists; the wedges
  already found in the code are fixed in tier 2.

## Acceptance Criteria

### diagnostics.AC1: The recording

- **diagnostics.AC1.1 Success:** A run leaves
  `<data dir>/diagnostics/run-<start>-<pid>.log` whose header names the
  brand, build, engine, system and pid, followed by a line for every
  command (by name), every engine event (by name and tab), every pointer
  press and release (button, point, the side and view routing sent it
  to), and every native menu or dialog opening and closing.
- **diagnostics.AC1.2 Success:** With the browser's logger handed to the
  tee, the shell's and the engine's `log` lines at debug level are in
  the run log whatever `RUST_LOG` shows on stderr, and stderr is
  unchanged.
- **diagnostics.AC1.3 Success:** A line reaches the file before the call
  that recorded it returns to the event loop: a process killed right
  after a press has that press in its run log.
- **diagnostics.AC1.4 Failure:** Nothing recorded holds typed text, the
  key name of an unmodified key press, or the query or fragment of a
  page address. Pointer moves and plain keys appear only as counts.
- **diagnostics.AC1.5 Edge:** At start, run logs beyond the newest five
  and reports beyond the newest fifty are removed; a run log that
  reaches its size cap continues in a second part and never grows past
  two parts.
- **diagnostics.AC1.6 Failure:** A diagnostics directory that cannot be
  made or written leaves the browser running as before, with one warning
  in the log; the panel says reports cannot be saved.
- **diagnostics.AC1.7 Edge:** A browser whose `main` hands over no
  logger records the journal without the log.

### diagnostics.AC2: The report

- **diagnostics.AC2.1 Success:** A report is one Markdown file with, in
  order: what happened, the findings, the run's earlier incidents, the
  snapshot, the journal's tail,
  the log's tail, stacks when there are any, and the paths of the
  system's reports written during the run.
- **diagnostics.AC2.2 Success:** Each finding names the state it is
  about, how long it has stood, and the file that owns it; findings are
  ordered worst first.
- **diagnostics.AC2.3 Success:** The snapshot gives, for every window,
  where a press would go and why (the capture with its buttons, view and
  age; every hold the chrome has on the pointer; whether the chrome
  draws the page area), how many pointer and key events arrived and how
  long ago the last did, every tab, and what the engine says of each
  view.
- **diagnostics.AC2.4 Edge:** A report composed before any snapshot was
  taken says so and still carries the journal and the log.
- **diagnostics.AC2.5 Success:** The diagnostics directory holds a
  `README.md` that says what each kind of file is and where to start
  reading.

### diagnostics.AC3: Detection

- **diagnostics.AC3.1 Success:** A panic on any thread writes a report
  with its message, place, backtrace and the phase the main thread was
  in, before the process unwinds or aborts.
- **diagnostics.AC3.2 Edge:** The same panic site panicking again in one
  run adds a counted journal line and no second report.
- **diagnostics.AC3.3 Success:** A main thread that answers no beat for
  2 s and then returns is recorded as a stall with its length and
  phase, and on macOS with a sample of the process's threads.
- **diagnostics.AC3.4 Success:** A main thread that answers no beat for
  15 s has a hang report on disk at that moment, with the phase
  everywhere and on macOS the sample taken at 2 s; a second sample, two
  seconds long, is added to the report when it finishes.
- **diagnostics.AC3.5 Failure:** A native menu, a system dialog or a
  system window drag held open for a minute is neither a stall nor a
  hang.
- **diagnostics.AC3.6 Edge:** A process suspended for a minute (system
  sleep, a debugger) is neither a stall nor a hang when it resumes.
- **diagnostics.AC3.7 Success:** A browser process that ends without a
  clean exit has `<run>-post-mortem.md` written by the exit watcher,
  with the run log's tail and that run's incidents, and on macOS the
  crashed thread from the system's `.ips` file for that pid when one
  appears.
- **diagnostics.AC3.8 Edge:** When the watcher wrote nothing (it was
  killed too, or the browser's `main` starts none), the next start
  writes the same post-mortem; when the watcher did, the next start
  writes no second one.
- **diagnostics.AC3.9 Failure:** A clean exit leaves no post-mortem and
  the watcher exits with the browser.
- **diagnostics.AC3.10 Success:** A crashed tab, an engine error and a
  page that stops responding are each an incident with a report, at
  most one report per kind per minute.

### diagnostics.AC4: The panel

- **diagnostics.AC4.1 Success:** Shift+Opt+Cmd+D on macOS and
  Ctrl+Shift+Alt+D elsewhere open the panel over the focused browser
  window, and close it when it is open. The chord is in the keymap
  editor and can be changed.
- **diagnostics.AC4.2 Success:** The command runs at once with a page
  holding the keyboard, on an engine that offers pages their keys first:
  the page is not sent the key.
- **diagnostics.AC4.3 Success:** With no pointer event at all, Up, Down,
  Home, End, Page Up, Page Down, Enter and Escape move through, open
  and close everything in the panel, and S, C, O and R run its four
  actions.
- **diagnostics.AC4.4 Success:** "Save report" writes a report of kind
  `requested`, puts its path on the clipboard and shows the path in the
  panel; "Copy report" puts the report's text on the clipboard; "Show
  reports folder" opens the directory in the system's file manager.
- **diagnostics.AC4.5 Success:** The pointer test counts the moves,
  presses and wheel steps the window received since the panel opened
  and says what the system reports of the pointer, and a saved report
  carries both.
- **diagnostics.AC4.6 Edge:** The panel opens and is drawn in full
  screen.
- **diagnostics.AC4.7 Success:** The panel is reachable from the macOS
  View menu and from the window menu, with its chord shown.
- **diagnostics.AC4.8 Edge:** While the panel is open no key reaches
  the page.

### diagnostics.AC5: Input that is stuck

- **diagnostics.AC5.1 Success:** On macOS, a capture that holds a button
  the system reports as up is ended within a second: the button is
  released in the view that got its press, or in the chrome, and an
  incident says which button, which side, which view and for how long.
- **diagnostics.AC5.2 Success:** The same reconciliation runs as soon as
  a native menu or a system dialog returns.
- **diagnostics.AC5.3 Success:** A folder list whose folder has left the
  window is closed in the next frame and recorded.
- **diagnostics.AC5.4 Success:** A prompt and the Launch Panel opened in
  full screen are drawn there and answer their keys; the folder list
  and the address suggestions close when the window enters full screen.
- **diagnostics.AC5.5 Success:** On macOS, with the pointer inside the
  focused browser window, moving, no button down, no other window above
  it, and no pointer event received for 3 s, a `pointer-starved`
  incident is recorded once, with a report that lists every window of
  the process (class, frame, alpha, level, whether it has a sheet or is
  modal) and names the one under the pointer. The first pointer event
  afterwards is journaled with how long none had arrived.
- **diagnostics.AC5.6 Failure:** No `pointer-starved` incident is
  recorded while files are dragged in from another application, while a
  button is down, while a native menu is open, or while another window
  covers the pointer.
- **diagnostics.AC5.7 Success:** "Reset input" releases every key and
  button the window holds, ends a drag of tabs, closes the Launch
  Panel, the folder list, the suggestions, the downloads popover and
  the engine's extension popups, and asks the engine to let go of what
  it holds for each view; an `input-wedge` report written first, outside the
  one-a-minute limit, shows what was held.
- **diagnostics.AC5.8 Success:** In Nautilus, a view whose renderer
  ended has no drag, no hovering files, no menu point and no pause of
  other views left over.

### diagnostics.AC6: Containment

- **diagnostics.AC6.1 Success:** A panic inside one profile's turn of
  the event loop leaves the process running: that profile's windows
  close and open again with the tabs of its session, a status line says
  a report was saved, and every other open profile keeps its windows
  untouched.
- **diagnostics.AC6.2 Failure:** A profile that panics again within a
  minute of being reopened stays closed; when it was the last one open
  the browser exits with a failure code, as it does today.
- **diagnostics.AC6.3 Success:** In Nautilus, a panic inside a CEF
  handler leaves the process running, with a report and an engine error
  in the status area.
- **diagnostics.AC6.4 Success:** In Nautilus, every method of every
  `wrap_*!` handler runs under the guard, and a test fails when one
  does not.
- **diagnostics.AC6.5 Success:** After a contained panic inside
  `Engine::spin`, later spins still pump.
- **diagnostics.AC6.6 Success:** A page whose renderer has not answered
  for 15 s shows a bar over its tab with Wait and Stop; Stop ends the
  renderer and the crash panel follows; Wait leaves it; a renderer that
  answers again takes the bar away.
- **diagnostics.AC6.7 Edge:** An engine that implements none of the new
  trait methods builds and behaves as before.

### diagnostics.AC7: On the Mac, end to end

- **diagnostics.AC7.1 Success:** A scripted run of the Nautilus bundle
  on a scratch data directory, with a wedge induced by the test-only
  fault, opens the panel by its command and saves a report; the report
  lists the incident that healed the wedge, with its button, side and
  view.
- **diagnostics.AC7.2 Success:** The same kind of run with an induced
  panic leaves a panic report and exits cleanly at `--exit-after`.
- **diagnostics.AC7.3 Success:** With an induced 20 s block of the main
  thread, a hang report is on disk before the block ends and holds both
  samples by the time the browser exits.
- **diagnostics.AC7.4 Success:** A run ended with `kill -9` has its
  post-mortem within 30 s, without the browser being started again.

## Glossary

- **osmena**: The shared browser shell library (model, engine contract,
  egui chrome, winit application) that Nautilus and Paladin depend on by
  git revision. Phases 1 to 6 are made here.
- **Nautilus**: The browser built on Chromium through CEF. In Phase 7 it
  hands over its logger, starts the exit watcher, reports engine facts
  and puts its CEF handlers under a guard.
- **Paladin**: The browser built on Servo. Neither changed nor built for
  this work; at its next pin bump it gets the shared parts, without the
  log, the watcher or engine facts.
- **CEF (Chromium Embedded Framework)**: The embedding layer Nautilus
  uses to run Chromium. It calls back into Nautilus through handlers.
- **`Engine` / `TabHost`**: The traits in `osmena-engine` a browser's
  engine implements. The design adds four defaulted methods.
- **The shell**: `osmena-shell`, the crate that owns the process: the
  winit application, the open profiles and their windows.
- **The chrome**: `osmena-chrome`, everything drawn over and around the
  page with egui. It returns `Command`s and never calls an engine.
- **`Command`, `EngineAction`, `EngineEvent`**: The model's vocabulary
  in `osmena-core`. A `Command` is a user action the pure `dispatch`
  applies; an `EngineAction` is what the shell must then carry out; an
  `EngineEvent` is the engine's report, which the pure `apply` folds
  into the model.
- **egui / winit**: The GUI library the chrome is drawn with, and the
  windowing and event-loop library the shell is built on. An event lost
  "ahead of winit" never reached the application's code.
- **Profile**: One user identity with its own data, windows and engine
  instance (`ProfileApp`). Nautilus runs every open profile in one
  process.
- **Session**: A profile's saved windows and tabs.
- **View**: Something the engine renders and the shell addresses by a
  `TabId`: a tab's page, or the extension side panel's page.
- **Renderer**: Chromium's process that runs a page.
- **Recorder**: The one process-wide object in the shell that keeps the
  journal, the log, the run's incidents and the last published
  snapshot, owns the run log and writes reports.
- **Journal**: The bounded list of lines the shell writes about what it
  did and received, each with the time since start and a source.
- **Tee**: The logger `install_logger` puts in front of the browser's
  own: every record passes on unchanged, and the shell's and engine's
  records also go to the recorder.
- **Run log**: The durable file of one run: a header, each recorded line
  written at once, snapshot copies, and `# clean exit` as the end mark.
- **Snapshot**: Facts about now: the process, every open profile, each
  window's input routing, each tab, what the engine says of each view,
  and on macOS the system's view of the process's windows and pointer.
- **Fact**: One labelled value the shell, an engine or the system
  reports about itself. A fact carrying a `concern` becomes a finding.
- **Finding**: What a rule concludes from a snapshot: a severity, the
  state it is about, and the file that owns that state.
- **Incident**: Something that went wrong during a run, with a kind, a
  time, a summary and whether the browser healed it. Every incident is
  a journal line; not every one gets a report.
- **Report**: One Markdown file per incident under
  `<data dir>/diagnostics/`, written for an agent to read.
- **Post-mortem**: The report of a run that ended without a clean exit,
  composed from that run's log and, on macOS, the system's `.ips` file.
- **Exit watcher**: The browser's own executable started as a child
  with `--diagnostics-watcher`, which waits on a pipe for the browser
  to end and writes the post-mortem if it did not end cleanly.
- **Watchdog, beat**: A thread in the shell that posts `AppEvent::Beat`
  to the event loop once a second and judges how far the main thread
  has answered.
- **Turn**: One call of the event loop into the shell; a profile's turn
  is the part spent inside that profile's `ProfileApp`.
- **Phase (of the main thread)**: A label for what the main thread is
  doing within a turn, which reports quote. A modal phase (a native
  menu, a system dialog, a system window drag) is not judged. Not an
  implementation phase.
- **Stall / hang**: A beat unanswered for 2 s by a main thread that then
  went on (an incident), or unanswered for 15 s (a report). Said of the
  browser's main thread; a hung page is an unresponsive tab.
- **`sample`**: macOS's `/usr/bin/sample`, which gives every thread's
  stack of a process without any privilege.
- **`.ips` file**: The crash report macOS writes for a crashed process.
  `.hang` and `.diag` are its reports of hangs and of resource use.
- **Panic hook**: The function Rust runs on a panicking thread before it
  unwinds.
- **Pointer capture**: The shell's record (`PointerCapture`) of the side
  and view that got a button's press, so that later pointer events and
  the release go there.
- **Side**: Where routing sends a pointer event: the chrome, the page,
  or the extension side panel.
- **Hold**: A state by which the chrome keeps the pointer from the page
  while something of its own is open (`PointerHold`).
- **Wedge**: Input stuck in a state that has outlived its cause.
- **Reconciliation**: Checking a capture's buttons against those the
  system reports down and releasing the ones that are up.
- **Pointer starvation**: The pointer is inside the focused browser
  window and moving, yet no pointer event arrives.
- **Menu point / popup pause** (Nautilus): where a page's context menu
  was opened, which the engine remembers until the menu closes; and the
  hiding of every other view while one view's `<select>` list is open.
- **Reserved command**: A command of the keymap that runs at once and is
  never offered to the page first.
- **Launch Panel**: The chrome's existing overlay for a new tab's
  address, which the Diagnostics panel is modelled on.
- **Handler, handler guard**: A callback object CEF calls into, defined
  with the `wrap_*!` macros; and the wrapper each of its methods runs
  under so that a panic does not abort the process.
- **`Engine::spin`, `spinning`**: The shell's call that lets an engine do
  its pending work ("pumping"), and Nautilus's process-wide flag that
  keeps that call from nesting: left set, no profile would pump again.
- **Rig**: The chrome's test harness: the real `chrome::draw` and
  `dispatch` run frame by frame with scripted input.
- **Sheet**: In tests, a picture of the chrome rendered for the eye. In
  AppKit, a dialog attached to a window.
- **`test-hooks`**: A Cargo feature, in no packaged build, under which
  `OSMENA_TEST_FAULT` induces a fault.
- **Scripted run**: A launch of the Nautilus bundle on a scratch
  `--data-dir`, ended by `--exit-after` and judged by the files it
  leaves and its exit status.
- **Job object**: A Windows object that ends its member processes
  together; the exit watcher is started outside it.
- **Pin**: The osmena git revision a browser's `Cargo.toml` names.

## Architecture

Everything is recorded inside the browser process by one recorder, and
everything a reader needs is in files under one directory. A second
process exists only to notice that the first one ended.

The work has three tiers, which the Definition of Done refers to: tier 1
records, detects and shows (deliverables 1 to 3), tier 2 heals input
that is stuck (deliverable 4), tier 3 contains failures (deliverable 5).

Two words are used throughout. A **turn** is one call of the event loop
into the shell (a window event, a user event, the moment before it
waits); a profile's turn is the part of it spent inside that profile's
`ProfileApp`. The main thread's **phase** is a label for what it is
doing within a turn (`pump/engine.spin`, a frame, a native menu), which
the reports quote; it has nothing to do with the implementation phases
below.

### The parts

**The vocabulary and the report (`osmena-core`, pure).** A `diagnostics`
module holds what is recorded and how it is read: `Fact`, `Snapshot`,
`Incident`, `Finding`, the rules that turn a snapshot into findings
(`findings`), and the renderer that turns all of it into a report
(`render`). None of it touches a file, a thread or a window, so every
rule and every line of a report has a unit test.

**The recorder (`osmena-shell`, one per process).** A process-wide
object the panic hook, the logger, the watchdog thread and the main
thread all reach. It keeps the journal and the log in bounded buffers (a
report's tails are read from these), the incidents of the run,
and the last snapshot the main thread published, and it owns the run
log. A line recorded is written to the run log with one `write` before
the recording call returns, with no buffer in between: what the kernel
has, a dead process cannot take back.

**The journal.** Lines the shell writes about its own actions, each with
the time since start and a source: commands by variant name, engine
events by variant name and tab, engine actions by variant name, every
pointer press, release and wheel gesture with the side and view that
`route_pointer` chose, the keyboard's focus changes, native menus and
dialogs opening and closing, and any turn of the event loop that took
longer than 250 ms with the phase it spent the time in. Pointer moves
and plain key presses are folded into the line before them as counts.

**The log.** A browser's `main` builds its logger and hands it to
`diagnostics::install_logger`, which installs a tee: every record goes
to the browser's logger as before, and records of the shell's and the
engine's crates at debug level and above go to the recorder too. An
engine that installs the process logger itself (Paladin's Servo) keeps
it; that browser records the journal alone.

**The snapshot.** Facts about now: the process, every open profile, each
window's input routing, each tab, what the engine says of itself and of
each view (`Engine::diagnose`, `TabHost::diagnose`), and on macOS the
system's own view. The main thread publishes one to the recorder about
once a second while it is taking turns, so that a report written by
another thread (a hang, a panic) has a recent one. A copy goes into the
run log at most once a minute, and only when it differs from the last
copy.

**The watchdog (`osmena-shell`, one thread).** Once a second it posts
`AppEvent::Beat` to the event loop and reads back how far the main
thread has answered. A pure judge decides: a beat unanswered for 2 s begins a
stall, and one unanswered for 15 s is a hang. A stall that ends before
15 s is an incident and no more; one that does not becomes the hang. The main thread marks the phases
in which it is blocked on purpose (a native menu, a system dialog, a
system window drag) and the judge does not count those; a tick of the
watchdog that itself arrives seconds late means the whole process was
suspended, and the count starts again. On macOS the watchdog runs
`/usr/bin/sample` on its own process for two seconds when a stall
begins (at most once a minute, kept as `stall-<time>-sample.txt`) and
again at the hang, which gives every thread's stack without any privilege (checked
on the development Mac, 2026-12-02); elsewhere the report has the phase
only.

**The beat on the main thread.** Answering a beat is also when the main
thread looks at itself: it reconciles each focused window's pointer
capture with the system's buttons, runs the starvation check, publishes the snapshot, and refreshes
an open panel.

**The panic hook.** Installed by `run` and again after the first engine
has started, each time over whatever hook is there, with a per-thread
flag so one panic is handled once. It writes the report itself, on the
panicking thread, and then calls the hook beneath it.

**The exit watcher.** The browser's own executable started with
`--diagnostics-watcher <run log>`, which `diagnostics::watch_if_asked`
recognises as the first thing `main` does, before the engine's
subprocess dispatch and before any library of the engine is loaded. It
reads its standard input, a pipe the browser holds, until the pipe
closes. The browser writes `clean` to it when `run` returns, on
whatever path. A pipe that
closes without that word is a death: the watcher composes the
post-mortem from the run log and exits. On Windows it is started
outside the job object, as the updater's helper is, since the job
ends its members with the browser.

**The panel (`osmena-chrome`).** An overlay over the window drawn like
the Launch Panel, opened by `Command::ShowDiagnostics`. It draws a
`DiagnosticsView` the shell hands it through `ChromeContext` and
returns `Command`s.

### Where the files are

`<brand data dir>/diagnostics/`, beside `profiles/` and `updates/`
(`Profile::diagnostics_dir`), so it follows `--data-dir`:

| File | What it is |
| ---- | ---------- |
| `README.md` | What the files are and where to start; written when missing. |
| `run-<YYYYMMDD-HHMMSS>-<pid>.log` | The run log. A second part `…-2.log` after 16 MB. Five runs kept. |
| `<YYYYMMDD-HHMMSS>-<kind>.md` | A report. Kinds: `panic`, `hang`, `tab-crashed`, `tab-unresponsive`, `engine-error`, `pointer-starved`, `input-wedge`, `requested`. Fifty kept. |
| `<report name>-sample-<n>.txt`, `stall-<time>-sample.txt` | A sample a report or a stall incident quotes from (macOS). Kept and removed with the reports. |
| `run-<…>-post-mortem.md` | The post-mortem of that run. Named after the run so the watcher and the next start cannot both write one. Counted among the reports; the start that finds or writes it lists it as an incident of kind `PostMortem`. |

### Contracts

The run log is read by the exit watcher and by the next start, so its
shape is fixed:

```text
# run 20261202-153127-64021
# brand Nautilus | build 97 | engine Chromium 156 | system macOS 15.5 | pid 64021
0000123 shell     profile "default" opened
0004567 window:1  press Left (412, 388) -> page tab 7
0004570 log       DEBUG nautilus_engine::host tab 7: focus = true
0004571 window:1  moves x37, last (455, 402) -> page tab 7
0031002 incident  stall 2.4 s in pump/engine.spin
# snapshot 0060000
#   ...the snapshot as a report prints it...
# clean exit
```

A line is `<milliseconds since start, seven digits or more> <source>
<text>`; lines that start with `#` are the header, snapshot copies and
the end mark. A run log without `# clean exit` whose header names a
pid that is no longer running belongs to a run that died (the test
`profiles::in_use` applies to `running.pid`).

The watcher's side of the pipe: the bytes `clean\n` and then the end of
the stream mean a clean exit; the end of the stream alone means a death.

In `osmena-core` (`diagnostics`):

```rust
/// One thing the shell, an engine or the system says about itself.
pub struct Fact {
    pub label: String,
    pub value: String,
    /// Why this looks wrong, when it does: such a fact is a finding.
    pub concern: Option<String>,
}

/// `Panel` is the extension side panel's view, not the Diagnostics panel.
pub enum PointerSide { Chrome, Page, Panel }

/// Why the chrome keeps the pointer from the page.
pub enum PointerHold {
    Prompt, Launcher, Diagnostics, FolderList(FolderId), Suggestions, ChromePopup,
}

pub struct CaptureFacts {
    pub side: PointerSide,
    pub view: Option<TabId>,
    pub buttons: Vec<String>,
    pub held_for: Duration,
}

pub struct EventCount { pub count: u64, pub since_last: Option<Duration> }

pub struct InputFacts {
    pub cursor: Option<(f32, f32)>,
    /// Where a press would go now.
    pub side: PointerSide,
    pub capture: Option<CaptureFacts>,
    pub holds: Vec<PointerHold>,
    /// The buttons the system reports down; `None` where it is not asked.
    pub system_buttons: Option<Vec<String>>,
    pub pointer_events: EventCount,
    pub key_events: EventCount,
    pub chrome_draws_page: bool,
    pub keyboard_view: Option<TabId>,
    /// egui's own: the layer under the pointer, what is dragged, the focus.
    pub chrome: Vec<Fact>,
}

pub struct TabFacts {
    pub id: TabId,
    pub title: String,
    /// The address without query and fragment.
    pub address: String,
    pub state: Vec<Fact>,
}

pub struct WindowFacts {
    pub id: WindowId,
    pub focused: bool,
    pub fullscreen: bool,
    pub active: TabId,
    pub input: InputFacts,
    pub tabs: Vec<TabFacts>,
    /// What `TabHost::diagnose` said, view by view.
    pub views: Vec<(TabId, Vec<Fact>)>,
}

pub struct ProfileFacts { pub name: String, pub engine: Vec<Fact>, pub windows: Vec<WindowFacts> }

/// A window of this process as the system lists it.
pub struct SystemWindow {
    pub class: String,
    pub title: String,
    pub frame: [f64; 4],
    pub visible: bool,
    pub alpha: f64,
    pub level: i64,
    pub ignores_pointer: bool,
    pub key: bool,
    pub has_sheet: bool,
    pub modal: bool,
    pub under_pointer: bool,
    /// The browser window it is, when it is one.
    pub browser_window: Option<WindowId>,
}

pub struct Snapshot {
    pub uptime: Duration,
    pub process: Vec<Fact>,
    pub system: Vec<Fact>,
    pub system_windows: Vec<SystemWindow>,
    pub profiles: Vec<ProfileFacts>,
}

pub enum Severity { Note, Warning, Error }

pub struct Finding {
    pub severity: Severity,
    pub title: String,
    pub detail: String,
    /// The file that owns the state, for the reader to open.
    pub owner: &'static str,
}

pub enum IncidentKind {
    Panic, Hang, Stall, PostMortem, TabCrashed, TabUnresponsive,
    EngineError, PointerStarved, InputWedge, Requested,
}

pub struct Incident {
    pub kind: IncidentKind,
    pub at_unix: u64,
    pub uptime: Duration,
    pub summary: String,
    /// The browser put it right itself.
    pub healed: bool,
    pub report: Option<PathBuf>,
}

pub fn findings(snapshot: &Snapshot) -> Vec<Finding>;
pub fn render(report: &Report<'_>) -> String;
pub fn page_address(url: &Url) -> String;
pub fn variant_name(value: &impl fmt::Debug) -> String;
```

`Report` borrows the incident, an optional snapshot, the journal and log
tails, stacks, and the system's report paths. `DiagnosticsView`, what
the panel draws, is built from the same parts plus the pointer test's
counts and the last saved path.

In `osmena-core`, the model and the commands:

```rust
// keymap.rs: reserved, so it never waits for a page.
CommandKind::Diagnostics   // name "diagnostics", label "Diagnostics"

// command.rs
Command::ShowDiagnostics(WindowId)
Command::SaveDiagnosticReport(WindowId)
Command::CopyDiagnosticReport(WindowId)
Command::RevealDiagnostics(Option<PathBuf>)   // the folder, or one report in it
Command::ResetInput(WindowId)
Command::EndUnresponsive { tab: TabId, stop: bool }
// and an EngineAction of the same name for each

// event.rs
EngineEvent::TabUnresponsive { tab: TabId, unresponsive: bool }
```

In `osmena-engine`, all defaulted:

```rust
pub trait TabHost {
    /// What the engine holds for `view` that bears on its input and
    /// its painting. Called when a snapshot is taken, never per frame.
    fn diagnose(&self, _view: TabId) -> Vec<Fact> { Vec::new() }
    /// Let go of every hold the engine keeps on `view`'s pointer and
    /// keys: buttons it believes down, a drag, files hovering, a menu
    /// point, a pause of other views.
    fn reset_input(&self, _view: TabId) {}
    /// Answer `EngineEvent::TabUnresponsive`: go on waiting for
    /// `view`'s page, or end its process (the engine then reports
    /// `TabCrashed`).
    fn end_unresponsive(&self, _view: TabId, _stop: bool) {}
}

pub trait Engine {
    /// What the engine says of itself as a whole.
    fn diagnose(&self) -> Vec<Fact> { Vec::new() }
}
```

In `osmena-shell`, for a browser's `main`:

```rust
pub mod diagnostics {
    /// The first line of `main`. `Some(code)` when this process was
    /// started as the exit watcher and has finished: exit with it.
    /// Calling it is also what lets `run` start a watcher.
    pub fn watch_if_asked() -> Option<i32>;
    /// Install `inner` as the process logger behind the recorder's tee.
    /// `shown` is the level `inner` itself wants.
    pub fn install_logger(inner: Box<dyn log::Log>, shown: log::LevelFilter);
}
```

A browser that calls neither gets the journal, the reports, the panel
and the next-start post-mortem, with no log and no watcher.

### How a report comes to be written

| Cause | Who writes | When | What it has beyond the common parts |
| ----- | ---------- | ---- | ----------------------------------- |
| Panic | The hook, on the panicking thread | Before unwinding | Message, place, backtrace, phase; the last published snapshot |
| Hang | The watchdog thread | At 15 s unanswered | Two samples (macOS), the phase; the last published snapshot |
| Stall | Main thread, at the next beat | On recovery | Incident only: length, phase, one sample |
| Death of the process | The exit watcher, else the next start | When the pipe closes, or at start | The run log's tail and incidents; the `.ips` crashed thread (macOS) |
| Crashed tab, engine error, unresponsive page | Main thread | When the event is applied | A fresh snapshot |
| Pointer starved, input wedge | Main thread: on a beat, or after the frame in which the chrome dropped a hold | When detected | A fresh snapshot with the system's windows |
| Requested | Main thread | "Save report" | A fresh snapshot, the pointer test |

An automatic report is written at most once a minute per kind, and a
panic once per panic site per run; what is held back is still an
incident and a journal line.

### The pointer, from the system to the page

The snapshot and the findings follow a pointer event through three
stages, because "the mouse is dead" can be any of them:

1. **Did the event reach the window?** `InputFacts::pointer_events`
   against `key_events`, and on macOS the starvation check: the system
   says where the pointer is (`NSEvent.mouseLocation`), which buttons
   are down (`NSEvent.pressedMouseButtons`) and which window is topmost
   under it (`NSWindow.windowNumberAtPoint`). When the pointer is over
   the focused browser window and moving and nothing arrives, the report
   lists `NSApp.windows` with each one's class, frame, alpha, level,
   sheet and modal state, which is what tells a sheet that never ended
   from an invisible window from an event monitor inside the process.
2. **Where did routing send it?** The capture (`PointerCapture`), the
   chrome's holds (`ChromeState::pointer_holds`, which
   `ChromeState::popup_open` becomes a question about), and whether the
   chrome draws the page area.
3. **What did the engine do with it?** The facts of
   `TabHost::diagnose`: for Nautilus the view's drag session, hovering
   files, menu point, hidden and paused flags, focus, the buttons the
   host believes down, whether the renderer answers.

The rule for the second and third stages, which tier 2 enforces: every
state that can take the pointer from the page is in the snapshot with
its age, is checked against what should justify it, and is cleared by
"Reset input".

### Error boundaries, before and after

| Failure | Today | After this work |
| ------- | ----- | --------------- |
| A page's renderer crashes | `TabCrashed`, crash panel with Reload; the view's drag, file hover, menu point and popup pause stay as they were | The same, plus an incident and a report; the view's input state is dropped |
| A page's renderer hangs | Waited on silently; the tab ignores input | "Not responding" on that tab with Wait and Stop, after Chromium's 15 s |
| A Rust panic in a CEF handler (Nautilus) | The process aborts with every profile; the message goes to stderr, which a Dock launch discards | Contained by the handler's guard; a report; an engine error shown |
| A Rust panic elsewhere in a profile's turn | The process ends (winit stops the application, or the panic aborts at a foreign frame) with no record | That profile is torn down and reopened from its session; a report |
| A Rust panic in the shell's own bookkeeping, or on another thread | The same exit, no record | A report; the process still ends |
| A panic inside `Engine::spin` outside any handler (Nautilus) | Process exits | Contained by the profile's boundary; the process-wide `spinning` flag is reset by a guard, so the other profiles still pump |
| The main thread deadlocks or blocks | Frozen until force quit; the system's `.hang` file, when it writes one, is the only trace | A hang report with all threads' stacks at 15 s; still frozen |
| Opening a profile (`Shared::context_at`, up to 15 s) or closing one (`Engine::drop`, up to 14 s) blocks every window (Nautilus) | Unrecorded freeze | Recorded as a stall with its phase; still blocks |
| A native crash in the browser process | Gone; the session is offered at the next start | The same, plus a post-mortem with the run log's tail and the system's crashed thread |
| The process is killed (force quit, memory) | The same | The same, plus a post-mortem saying no crash file exists and whether a hang was in progress |
| A native menu or dialog swallows a button's release | The capture keeps the button; every pointer event goes to the side that held it, a closed or hidden view included | Reconciled when the menu returns and on the next beat; an incident |
| A hold of the chrome's outlives its popup (a folder that left; anything opened in full screen) | The page gets no pointer events until something else clears it | Dropped in the next frame; overlays are drawn in full screen |
| A `<select>` popup's pause of every other view outlives it (Nautilus, not seen, possible after a crash) | Every other tab stays hidden | Ended when the owner's renderer ends; shown in the facts; cleared by "Reset input" |
| Pointer events stop reaching the window | Nothing | An incident and a report naming the window under the pointer; not healed, the cause being unknown |

What a single tab can still do to the whole browser after this: crash
the browser process natively, or make a handler block. What the browser
can still do to itself: deadlock, or panic outside a profile's turn.

### Module map

| Crate | File | What it gains |
| ----- | ---- | ------------- |
| `osmena-core` | `src/diagnostics.rs` (new; a directory if it outgrows one file) | The types above, `findings`, `render`, `page_address`, `variant_name`, the bounded journal |
| `osmena-core` | `src/profile.rs` | `Profile::diagnostics_dir` |
| `osmena-core` | `src/keymap.rs`, `src/command.rs` | `CommandKind::Diagnostics`, the six commands and their actions |
| `osmena-core` | `src/event.rs`, `src/model.rs` | `TabUnresponsive`, `Tab::unresponsive` |
| `osmena-engine` | `src/lib.rs` | The four defaulted methods |
| `osmena-chrome` | `src/diagnostics.rs` (new) | The panel and its state |
| `osmena-chrome` | `src/chrome.rs` | `ChromeState::pointer_holds`, stale holds dropped, overlays in full screen, the "not responding" bar |
| `osmena-chrome` | `src/menus.rs` | The entry in the View menu and the window menu |
| `osmena-chrome` | `src/chrome/diagnostics_tests.rs` (new) | The panel and the holds, driven through the rig |
| `osmena-shell` | `src/diagnostics/` (new): `mod.rs`, `run_log.rs`, `logger.rs`, `panic.rs`, `watchdog.rs`, `post_mortem.rs`, `system.rs`, `faults.rs` | The recorder and its public two functions; the run log; the tee; the hook; the judge and its thread; the previous-run check, the watcher's role and the `.ips` reader; what the system is asked (macOS, with stubs elsewhere); the test-only faults |
| `osmena-shell` | `src/shell.rs` | Beats, turn phases, the profile boundary, the watcher's start and its clean word |
| `osmena-shell` | `src/app.rs` | Journal lines, incidents for engine events, the new actions, `ProfileApp::facts`, the teardown after a panic |
| `osmena-shell` | `src/window.rs` | `BrowserWindow::input_facts`, reconciliation, the starvation check, reset, modal phases around menus |
| `nautilus` | `crates/nautilus/src/main.rs` | The two calls |
| `nautilus-engine` | `src/guard.rs` (new) and every handler file | The handler guard |
| `nautilus-engine` | `src/engine.rs`, `src/host.rs`, `src/delegate.rs`, `src/popup_pause.rs` | `diagnose`, `reset_input`, `end_unresponsive`, state dropped at a renderer's end, the `spinning` guard |

## Existing Patterns

Followed:

- **Every user action is a `Command`** (osmena `CLAUDE.md`). The panel's
  four actions and the bar's two buttons are commands through
  `dispatch`; what only the shell can do is an `EngineAction`.
- **A new `CommandKind` has a name, a label, a place in `ALL` and a
  chord on both platforms**, held by the tests in `keymap.rs`.
  `Diagnostics` joins `CommandKind::reserved`, which until now was
  Chromium's list; the test
  `only_the_tab_window_and_quit_commands_are_kept_from_the_page` is
  changed with it, and the convention gains its second reason for
  reserving a command: one that must work when a page does not.
- **The Launch Panel** (`osmena-chrome/src/launch.rs`): an overlay the
  window owns in `ChromeState`, its backdrop painted into a foreground
  layer, a member of `popup_open` and `takes_every_key`, drawn from
  `chrome::draw`, answering with commands. The panel is built the same
  way and shares its entrance.
- **Pure rules in the lower crate, fed by the shell.** `routing.rs`
  (pointer and key routing), `tab_drop.rs` and `file_drop::FileDrag` are
  state machines the window feeds; the hang judge, the starvation check
  and `findings` are the same shape.
- **Asking AppKit directly** as `file_drop::pointer_in`,
  `titlebar.rs` and `key_equivalents.rs` do, with a stub on other
  systems.
- **Defaulted trait methods** for everything an engine may not offer, so
  Paladin builds on a bumped pin with no change.
- **A process preamble in `main`.** Nautilus already dispatches
  Chromium's helper processes before anything else
  (`nautilus_engine::run_subprocess`); the watcher's dispatch goes
  ahead of it.
- **A helper outside the job object** (`update.rs`,
  `profiles::delete_at_exit`: `CREATE_BREAKAWAY_FROM_JOB`).
- **Scripted runs judge a launch by its files and its exit status**, on
  a scratch `--data-dir` with `--exit-after`, with hooks that exist only
  under the `test-hooks` feature and in no packaged build
  (Nautilus `CLAUDE.md`).
- **The chrome's rig** (`chrome/drag_tests.rs`, `bookmark_tests.rs`):
  the real `chrome::draw` and `dispatch`, frame by frame, with
  `within_limit` so a hang fails a test.
- **A test that reads the source** to hold a file to a rule
  (`bridge/hidden_page.rs`'s handlers lending nothing of their own):
  the handler guard is enforced the same way.

New:

- **A process-wide recorder.** `Brand` and `EngineInfo` are passed by
  reference on purpose. The recorder cannot be: a panic hook and a
  logger have no arguments. It holds nothing of the model, only lines,
  incidents and published snapshots, and the shell is the only crate
  that knows it; the chrome and the engines see plain data.
- **A thread that watches the main thread.** Until now every thread the
  shell starts does a job and reports back (`ExitAfter`, the fetchers,
  the updater).
- **`catch_unwind`.** There is none in the three repositories. The two
  places are chosen so that what is left behind a caught panic is
  thrown away (a profile, torn down whole) or was not being changed (a
  handler that panicked on a doubled borrow).
- **The browser's executable in a second role**, beside the engine's
  own helper processes.
- **Files the browser writes that are not the user's data**, in a
  directory of their own with retention.

## Implementation Phases

<!-- START_PHASE_1 -->
### Phase 1: The vocabulary, the findings and the report

**Goal:** osmena's core can describe a browser's state, say what looks
wrong in it, and print a report, with no window and no file.

**Components:**
- `osmena/crates/osmena-core/src/diagnostics.rs` (new) — `Fact`,
  `PointerSide`, `PointerHold`, `CaptureFacts`, `EventCount`,
  `InputFacts`, `TabFacts`, `WindowFacts`, `ProfileFacts`,
  `SystemWindow`, `Snapshot`, `Severity`, `Finding`, `IncidentKind`,
  `Incident`, `Report`, `DiagnosticsView`; the bounded journal with its
  folding of repeated lines into counts; `findings`; `render`;
  `page_address`; `variant_name`; the text of the directory's
  `README.md`.
- The findings rules, one per way input is known to wedge: a capture
  holding a button the system reports up; a capture whose view is not
  the window's active tab or shown panel, or is in no window; a hold
  with nothing to justify it; pointer events absent while key events
  arrive; a window of the process other than the browser window under
  the pointer; a browser window with a sheet or a modal window in the
  process; any fact that carries a concern.
- `osmena/crates/osmena-core/src/profile.rs` —
  `Profile::diagnostics_dir`, beside `updates_dir`.
- `osmena/crates/osmena-core/src/lib.rs` — the exports.

**Dependencies:** None.

**Done when:** `cargo test -p osmena-core` passes with tests for each
rule (the finding, its order, its owner), for the renderer (section
order, a report with no snapshot, a report with stacks), for the
journal's bound and folding, for `page_address` (query and fragment
gone, an address without a host), and for `variant_name` on a unit, a
tuple and a struct variant. Covers diagnostics.AC1.4 (the address),
AC2.1, AC2.2, AC2.3, AC2.4, AC2.5 (the text).
<!-- END_PHASE_1 -->

<!-- START_PHASE_2 -->
### Phase 2: The recorder, the run log, the log and the panic hook

**Goal:** A run of either browser leaves a run log, and a panic leaves a
report.

**Components:**
- `osmena/crates/osmena-shell/src/diagnostics/mod.rs` (new) — the
  recorder: the journal, the incidents, the published snapshot, the
  directory with its retention and `README.md`; composing and writing a
  report with the per-kind limit; `install_logger`.
- `osmena/crates/osmena-shell/src/diagnostics/run_log.rs` (new) — the
  file: header, one write per line, the second part at the cap, the
  end mark.
- `osmena/crates/osmena-shell/src/diagnostics/logger.rs` (new) — the
  tee, and which targets it records at which level.
- `osmena/crates/osmena-shell/src/diagnostics/panic.rs` (new) — the
  hook, chained, once per panic, one report per site.
- `osmena/crates/osmena-engine/src/lib.rs` — `Engine::diagnose`,
  `TabHost::diagnose`.
- `osmena/crates/osmena-shell/src/lib.rs` — `pub mod diagnostics`; the
  recorder started in `run` once this process is the browser (after the
  single-instance claim, so a start that hands over records nothing).
- `osmena/crates/osmena-shell/src/shell.rs` — the phase the main thread
  is in, set at each handler's entry and at the few long calls inside
  (`Engine::spin`, a frame, an engine's start and drop, a native menu,
  a dialog); slow turns journaled; the snapshot published at most once
  a second from `about_to_wait`; the hook installed again after the
  first engine starts; the end mark in `exiting`.
- `osmena/crates/osmena-shell/src/app.rs` — journal lines for commands,
  engine actions and engine events; `ProfileApp::facts`; incidents and
  reports for `TabCrashed` and `EngineError`.
- `osmena/crates/osmena-shell/src/window.rs` — journal lines for
  presses, releases, wheel gestures and focus, with the routed side and
  view; counts for moves and keys; `BrowserWindow::input_facts`.

**Dependencies:** Phase 1.

**Done when:** `cargo test --workspace --features osmena-engine/glutin`
and clippy pass, with tests for: a line on disk before the recording
call returns; retention of run logs and reports; the cap and the second
part; an unwritable directory (a warning, no failure); the tee passing
every record on unchanged and recording by target and level; the hook
writing one report for a panic on a spawned thread and none for a
second panic at the same site; the journal never holding a key name for
an unmodified press. Covers diagnostics.AC1.1, AC1.2 (the tee), AC1.3,
AC1.4, AC1.5, AC1.6, AC1.7, AC3.1, AC3.2, AC3.10 (crashed tab, engine
error).
<!-- END_PHASE_2 -->

<!-- START_PHASE_3 -->
### Phase 3: The watchdog, the post-mortem and the exit watcher

**Goal:** A frozen main thread and a dead process each leave a report.

**Components:**
- `osmena/crates/osmena-shell/src/diagnostics/watchdog.rs` (new) — the
  judge (pure: beats sent and answered, the modal mark, its own
  lateness in, stall, hang and recovery out) and the thread that feeds
  it, takes the samples and writes the hang report.
- `osmena/crates/osmena-shell/src/app.rs`, `shell.rs` —
  `AppEvent::Beat`, answered in `user_event`; the stall incident on
  recovery; the modal mark around `NativeMenu::show`, the `rfd`
  dialogs, `media_prompt::ask` and `start_system_drag`.
- `osmena/crates/osmena-shell/src/diagnostics/system.rs` (new) — on
  macOS, running `sample` with a time limit and picking the main
  thread's part out of its output, and listing the system's reports for
  this executable since the run began; nothing elsewhere.
- `osmena/crates/osmena-shell/src/diagnostics/post_mortem.rs` (new) —
  reading a run log back (header, incidents, tail, end mark); reading
  an `.ips` file for a pid (exception, crashed thread's frames);
  composing the post-mortem; the previous-run check at start; the
  watcher's role behind `watch_if_asked`; starting the watcher with its
  pipe, outside the job object on Windows, only when `watch_if_asked`
  was called.
- `osmena/crates/osmena-shell/src/diagnostics/faults.rs` (new) and
  `osmena/crates/osmena-shell/Cargo.toml` — a `test-hooks` feature and
  `OSMENA_TEST_FAULT`, read only under it: `panic`, `block:<seconds>`,
  each after a delay, in the front profile's turn.

**Dependencies:** Phase 2.

**Done when:** Tests pass for the judge (stall, hang, recovery, a modal
phase of a minute, a late tick, a hang that began before a modal phase
ended), for the run-log reader (clean, dead, cut off in the middle of a
line), for the `.ips` reader against a recorded file, for the
post-mortem being written once by whichever of the watcher and the next
start comes first, and for the watcher's two endings of the pipe (run
as a child process of the test). On the Mac, a test-hooks build blocked
for 20 s has a hang report with two samples. Covers diagnostics.AC3.3
to AC3.9.
<!-- END_PHASE_3 -->

<!-- START_PHASE_4 -->
### Phase 4: The command and the panel

**Goal:** The chord opens a panel that can be read and worked by keys
alone and saves a report.

**Components:**
- `osmena/crates/osmena-core/src/keymap.rs` — `CommandKind::Diagnostics`
  in `ALL`, `name`, `label`, `reserved`, `into_command`; its chords in
  `Keymap::defaults`.
- `osmena/crates/osmena-core/src/command.rs` — `ShowDiagnostics`,
  `SaveDiagnosticReport`, `CopyDiagnosticReport`, `RevealDiagnostics`
  and their actions.
- `osmena/crates/osmena-chrome/src/diagnostics.rs` (new) — the panel:
  its state in `ChromeState` (the row in focus, which sections are
  open, the scroll), the rows built from a `DiagnosticsView`, the keys,
  the commands.
- `osmena/crates/osmena-chrome/src/chrome.rs` — the panel in
  `popup_open` and `takes_every_key`; prompts, the Launch Panel and the
  panel drawn in full screen too; `ChromeContext::diagnostics`.
- `osmena/crates/osmena-chrome/src/menus.rs` — "Diagnostics" in the
  View menu of `menu_bar` and in `window_menu`.
- `osmena/crates/osmena-shell/src/app.rs`, `window.rs`, `shell.rs` —
  the actions carried out (a report of kind `requested`, the clipboard,
  the file manager); the view built for a window whose panel is open
  and refreshed on a beat; the pointer test's counts.
- `osmena/crates/osmena-chrome/src/chrome/diagnostics_tests.rs` (new)
  and a sheet of the panel for the eye.

**Dependencies:** Phases 1 and 2 (Phase 3 only for the beat that
refreshes an open panel).

**Done when:** Tests pass for the keymap's completeness and the reserved
list, for `page_first` never holding the command back, for the menus'
entries, and in the rig for: the panel opened by the command and closed
by it and by Escape; every row reached and every action run by keys
with no pointer event sent; the letters; `takes_every_key`; the panel,
a prompt and the Launch Panel drawn and answering in full screen. A
sheet shows the panel. Covers diagnostics.AC4.1 to AC4.8 and AC5.4 (the
overlays).
<!-- END_PHASE_4 -->

<!-- START_PHASE_5 -->
### Phase 5: Input that is stuck

**Goal:** The known ways the pointer is lost are seen, put right and
recorded; the unknown way is seen and recorded.

**Components:**
- `osmena/crates/osmena-chrome/src/chrome.rs` —
  `ChromeState::pointer_holds` as the one account of why the chrome
  keeps the pointer (`popup_open` asks it); holds dropped when their
  cause is gone (a folder that left the window; the folder list and the
  suggestions on entering full screen), each drop reported to the
  caller.
- `osmena/crates/osmena-chrome/src/routing.rs` — the capture's age and
  buttons readable; a reconciliation of the capture with the buttons
  the system reports, as a pure function with tests beside the
  capture's.
- `osmena/crates/osmena-shell/src/diagnostics/system.rs` — on macOS,
  the buttons down, where the pointer is, the window topmost under it,
  and the list of the process's windows.
- `osmena/crates/osmena-shell/src/window.rs` — reconciliation after a
  native menu or dialog and on each beat; the starvation check (pure,
  fed the system's answers) with its exclusions; `reset_input`.
- `osmena/crates/osmena-core/src/command.rs`,
  `osmena/crates/osmena-engine/src/lib.rs` — `ResetInput`;
  `TabHost::reset_input`.
- `osmena/crates/osmena-shell/src/diagnostics/faults.rs` — `wedge`: a
  press recorded with no release, and `show` and `save` to run the
  panel's command and its first action.

**Dependencies:** Phases 1 to 4.

**Done when:** Tests pass for the reconciliation (a stale button
released on its own side; a button truly down left alone; nothing
without the system's answer), for each hold's drop in the rig (a folder
closed by key while its list is open; full screen entered with
suggestions showing), for the starvation check (the incident once; each
exclusion; the line when events return), and for `ResetInput` in the
rig. On the Mac, a test-hooks build with `wedge` heals within a second
and has the incident. Covers diagnostics.AC5.1 to AC5.7.
<!-- END_PHASE_5 -->

<!-- START_PHASE_6 -->
### Phase 6: Containment in the shell and the model

**Goal:** A panic in one profile costs that profile a restart, and a
hung page says so.

**Components:**
- `osmena/crates/osmena-shell/src/shell.rs` — every call into a
  `ProfileApp` made through one boundary that catches a panic; the
  faulted profile taken out, torn down, and opened again from its
  session unless it faulted within the last minute; the status line in
  the reopened profile.
- `osmena/crates/osmena-shell/src/app.rs` — the teardown of a profile
  after a panic: each step (the session refreshed if the model can
  still be read, the windows, the engine, the profile's
  `running.pid` claim) under its own catch, in the order `shutdown`
  uses.
- `osmena/crates/osmena-core/src/event.rs`, `model.rs`, `command.rs` —
  `TabUnresponsive` folded into `Tab::unresponsive` (cleared by a
  crash, a reload, a navigation and the engine's word); `EndUnresponsive`.
- `osmena/crates/osmena-engine/src/lib.rs` — `TabHost::end_unresponsive`.
- `osmena/crates/osmena-chrome/src/chrome.rs` — the bar over an
  unresponsive tab, with Wait and Stop.
- `osmena/README.md`, `CHANGELOG.md`, `CLAUDE.md`, `AGENTS.md` — the
  crates' new parts, the two calls a browser makes, the conventions
  ("the recorder is the shell's", "a hold on the pointer is listed,
  checked and reset", "a profile's turn is a boundary").

**Dependencies:** Phases 2 and 3.

**Done when:** Tests pass for `apply` and `dispatch` on the new event
and command, for the bar in the rig, and for the boundary with a
stand-in profile whose turn panics (the others take their turns; the
second fault within a minute closes it). The workspace's tests, clippy
and formatting are clean, the branch is merged and pushed, and osmena's
CI is green on macOS and Windows. Covers diagnostics.AC6.1, AC6.2 (the
shell's part), AC6.6 (the model and the chrome), AC6.7.
<!-- END_PHASE_6 -->

<!-- START_PHASE_7 -->
### Phase 7: Nautilus

**Goal:** Nautilus records its log, starts the watcher, says what it
holds for each view, lets go of it when asked, and no longer aborts on
a panic in a handler.

**Components:**
- `nautilus/Cargo.toml`, `Cargo.lock` — the osmena `rev`s.
- `nautilus/crates/nautilus/src/main.rs` —
  `diagnostics::watch_if_asked` first, then `run_subprocess`, then the
  logger built and handed to `diagnostics::install_logger`.
- `nautilus/crates/nautilus/Cargo.toml` — `test-hooks` also turns on
  `osmena-shell/test-hooks`.
- `nautilus/crates/nautilus-engine/src/host.rs` — `TabHost::diagnose`
  (the entry, the browser's host, the view's size, focus, hidden,
  paused, drag session and its age, hovering files, menu point, pending
  media requests, the buttons the host believes down, whether the
  renderer answers), `reset_input`, `end_unresponsive`.
- `nautilus/crates/nautilus-engine/src/engine.rs` — `Engine::diagnose`
  (live browsers, the pump's last spin and pending request, the views
  paused by a popup and its owner); the `spinning` flag reset by a
  guard.
- `nautilus/crates/nautilus-engine/src/delegate.rs`,
  `popup_pause.rs` — a view's drag, hovering files, menu point and its
  pause of other views dropped when its renderer ends;
  `on_render_process_unresponsive` keeping Chromium's callback and
  reporting `TabUnresponsive`, `on_render_process_responsive` taking it
  back.
- `nautilus/crates/nautilus-engine/src/guard.rs` (new) and the nine
  files with `wrap_*!` handlers (`delegate.rs`, `engine.rs`,
  `extensions.rs`, `popup.rs`, `store.rs`, `devtools.rs`,
  `bridge/hidden_page.rs`, `bridge/hub.rs`, `bridge/relay.rs`) — every
  handler method's body under the guard, which answers the method's
  default and reports an engine error; a test that reads the sources
  and fails on a method outside it.
- `nautilus/ci/diagnostics/` (new) — the scripted run: the bundle with
  `test-hooks` on a scratch data directory, one launch per fault,
  judged by the files in `diagnostics/` and the exit status.
- `nautilus/README.md`, `CHANGELOG.md`, `CLAUDE.md`, `AGENTS.md`.

**Dependencies:** Phase 6, pushed.

**Done when:** `cargo test --workspace` and clippy pass with and
without `--all-features`, with tests for the guard (a panicking body
answers the default and the next call runs), the source rule, the
`spinning` guard, the state dropped at a renderer's end, and the facts
of a view. The bundle builds, and the scripted run passes its four
launches. The existing scripted runs that touch the same files
(`ci/side-panel/run.sh pump`, `panel.sh panel`, `ci/edit-keys/check.py`)
still pass. Covers diagnostics.AC1.2, AC5.8, AC6.3, AC6.4, AC6.5, AC6.6
(the engine), AC7.1 to AC7.4.
<!-- END_PHASE_7 -->

<!-- START_PHASE_8 -->
### Phase 8: Acceptance and the record

**Goal:** The feature is seen working in the real application and the
next reader knows where to look.

**Components:**
- The bundle run by hand on the Mac: the chord with a page focused on a
  site that takes every key; the panel worked without the mouse; a
  right-click menu on a page followed by a tab switch, with the
  journal's lines for the release read afterwards; a profile reopened
  after an induced panic with its tabs; a page stopped from "not
  responding" (`while(true){}` in a page's console).
- `nautilus/README.md` — the manual checklist's new lines.
- `osmena/docs/test-plans/2026-12-02-diagnostics.md` (new) — what was
  run, by script and by hand, against the acceptance criteria.
- `osmena/CLAUDE.md` and `nautilus/CLAUDE.md` (with their `AGENTS.md`)
  — the dated handoff: what was verified and what was not, and "when
  the owner reports a freeze or a dead mouse, read the newest file in
  `<data dir>/diagnostics/` first".
- The release: Nautilus's `main` pushed, once the owner says so.

**Dependencies:** Phase 7.

**Done when:** Every criterion is marked as checked by a test, by the
scripted run or by hand in the test plan, with what could not be
checked said plainly (Windows by CI only). Covers diagnostics.AC7 and
whatever of AC4 and AC6 needs a person.
<!-- END_PHASE_8 -->

## Additional Considerations

**Reading the first report of the dead mouse.** The owner's account
(2026-12-02): nothing in the window answers the pointer, tabs and
toolbar included, keys still work, and only a relaunch brings it back.
No state found in the code explains all of that. What the report will
separate:

- *Pointer events did not arrive* (a `pointer-starved` incident). Then
  the cause is ahead of winit. Read the system's windows: a window of
  the process under the pointer that is not the browser window (an
  overlay; note its class and alpha); a browser window with a sheet, or
  a modal window (a dialog of the system's or of Chromium's that never
  ended; the journal's last modal line and the engine's facts say whose);
  neither (something in the process consuming events, such as a
  Chromium Views window holding the mouse capture: look for an
  extension popup or a DevTools window in the list).
- *They arrived and went to the wrong place* (an `input-wedge`
  incident, or a finding about the capture or a hold). The fix is where
  the finding's owner says; tier 2 should already have healed it, and
  the incident says what it found.
- *They reached the view and the page ignored them.* The engine's facts
  for that view say why: a drag session, a pause, a renderer that does
  not answer.

Two wedges were found by reading alone and are fixed in Phase 5 whether
or not they are the owner's bug: a pointer capture that keeps a button
after a native menu took its release (`window.rs`, `show_page_menu` and
`show_menu`; on macOS the page's menu opens on the press), and
`ChromeState::popup_open` staying true for a folder that left the
window or for anything opened while full screen draws no chrome.

**Cost while nothing is wrong.** A journal line is a formatted string,
a short lock and one `write`; the paths that record are user actions
and engine events, never a frame or a pointer move. The beat wakes an
idle event loop once a second, which Nautilus's pump already does
thirty times over. A snapshot is built at most once a second and only
after a turn ran; the system's window list is asked only for a report,
an open panel, or the copy once a minute. The run log is capped at two
parts of 16 MB; the system has flagged Nautilus for disk writes before
(`.diag` files of 2026-11-30), so the run log's size is watched in
Phase 8: a day's ordinary use should stay under a few megabytes.

**What a caught panic leaves behind.** A profile's boundary throws the
profile away, so nothing half-changed is used again; the one thing
shared with the others is the engine's process-wide state, hence the
`spinning` guard. A handler's guard keeps the view, whose state may be
part-way through a change; the known panics there are doubled `RefCell`
borrows, which fail before anything is written. The engine error says a
report was saved, and Reload rebuilds the view's state from Chromium.

**Reopening a profile in the process that just closed it** is what the
Profiles menu already does when a closed profile is opened again, but
never within the same turn of the event loop. If Chromium refuses the
profile's request context so soon after letting go of it, the reopening
waits for the next beat; Phase 6's test with a stand-in engine cannot
show this, so Phase 7's scripted panic is where it is settled.

**Windows.** The recorder, the panel, the reports, the panic hook, the
watchdog's verdicts, the exit watcher and both containment boundaries
are the same code. Missing there: stacks for a hang (no `sample`; a
minidump written by the watchdog is the likely way), the system's
buttons and windows (so no reconciliation on a beat and no starvation
check; the page's menu opens on the release there, so the capture is
not left holding), and a system crash file for the post-mortem. Nothing
on the development Mac builds Windows: osmena's CI is the check, and
the job-object breakaway of the watcher is verified only by its unit
test there.

**Paladin** takes the shared parts when its osmena pin next moves: the
journal, reports, panel, watchdog and the profile boundary. It has no
log in the run log until Servo's logger can be wrapped, no watcher
until its `main` makes the call, and none of the engine's facts. It was
not built for this work; its pin is three osmena revisions behind.

**Shipping.** The work is done in worktrees at
`.worktrees/diagnostics/osmena` and `.worktrees/diagnostics/nautilus`
with a patch table beside them. osmena is pushed at the end of Phase 6
and its CI awaited on both systems before Nautilus's pin moves. A green
push of Nautilus's `main` is a release that the owner's installed
browser updates to, so that push is the owner's to call.

**Not done here, and why it may come next.** Opening and closing a
profile without blocking the event loop (the two bounded pumps in
`engine.rs`), since the watchdog will now show how often they stall;
ending and restarting a browser that has been hung for minutes; a
boundary per window inside a profile; Chromium's own crash reporter for
minidumps of native crashes.

