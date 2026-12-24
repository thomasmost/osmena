//! The winit application: the process's side of the browser. It owns
//! the event loop's handler, the open profiles (`crate::app`), and what
//! they share: the engine's start closure, the menu bar, the updater,
//! the lock that makes this the one browser process.
//!
//! With an engine that runs every profile in one process
//! (`EngineInfo::profiles_in_process`) several profiles are open here at
//! once, each with its own engine, model and windows, and the windows
//! of all of them are this application's. With any other engine exactly
//! one profile is ever open, and another profile is another process.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use osmena_chrome::fatal::report_fatal;
use osmena_chrome::{icon, native_menu};
use osmena_core::profile::DEFAULT_PROFILE_NAME;
use osmena_core::{Brand, Channel, Command, EngineInfo, Profile, UpdateStatus};
use osmena_engine::{Engine, Waker};
use url::Url;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};

use crate::StartEngine;
use crate::app::{AppEvent, ProfileApp, Request, Shared, WinitWaker};
use crate::boundary::{self, Caught, Fault, Faults, Guarded, Opening, Outcome, Settles};
use crate::default_browser;
use crate::diagnostics::{self, PanicNote};
use crate::instance::{Primary, Relaunch};
use crate::load::{self, Opened};
use crate::profiles;
use crate::pump_gate::PumpGate;
use crate::repaint;
use crate::update::{self, Updater};

/// How many rounds of the open profiles' requests one turn carries out:
/// a request may raise another (a profile opened for a deleted one), but
/// never without end.
const REQUEST_ROUNDS: usize = 8;

/// What a start hands the shell beside the first profile.
pub(crate) struct Startup {
    /// The profiles to open beside the first one: those that were open
    /// when the browser last quit.
    pub others: Vec<String>,
    /// `--restore`: every profile opens its last windows.
    pub restore: bool,
    /// `--data-dir`.
    pub data_dir: Option<PathBuf>,
    /// `--exit-after`.
    pub exit_after: Option<Duration>,
    /// `--update-manifest`.
    pub update_manifest: Option<String>,
    /// This process is the one browser (`crate::instance`).
    pub primary: Option<Primary>,
}

/// The addresses to open a profile with.
enum Urls {
    Parsed(Vec<Url>),
    /// As they were typed on a command line: read with the profile's own
    /// search engine.
    Typed(Vec<String>),
}

pub(crate) struct Shell<E: Engine> {
    brand: &'static Brand,
    engine_info: &'static EngineInfo,
    // The profiles are declared before `start_engine` so they drop
    // first: every engine must be gone before what the closure holds for
    // all of them.
    profiles: Vec<Guarded<ProfileApp<E>>>,
    start_engine: Option<StartEngine<E>>,
    shared: Shared,
    waker: Arc<WinitWaker>,
    /// The profile the start named, opened on `resumed`; taken once.
    first: Option<Opened>,
    startup: Startup,
    /// The application's menu bar (macOS), rebuilt from the profile in
    /// front after every event when its entries change, and the profile
    /// its commands are for.
    menu_bar: native_menu::MenuBar,
    menu_profile: Option<String>,
    /// What the menu bar was last built from (see `menu_watch`).
    menu_watch: crate::menu_watch::MenuWatch,
    /// The profile whose window last had the keyboard: where what names
    /// no profile lands (a link from another application, a menu pick).
    active: Option<String>,
    /// Where the browser is with updates: every open profile shows the
    /// same.
    update: UpdateStatus,
    /// The update channel the browser follows (`update.toml`): every
    /// open profile is told the same.
    channel: Channel,
    /// URLs the system handed over before a profile was there to open
    /// them; opened once one is.
    pending_urls: Vec<Url>,
    /// The first profile, to find the brand's directories by.
    home: Profile,
    /// A Quit wrote the list of open profiles this turn.
    quit_listed: bool,
    /// The profiles deleted in this run whose engine was running: an
    /// engine may write a profile's data once more as it lets go of it,
    /// so what is left goes again once every engine is gone.
    deleted: Vec<Profile>,
    exiting: bool,
    failed: bool,
    /// The faults of the open profiles' turns, and who was reopened when.
    faults: Faults,
    /// The faults whose profile's reopening was refused at once (no
    /// fault of its own): tried once more on the next beat, since an
    /// engine may refuse a profile it let go of in the same turn. Each
    /// keeps its own fault, so the restart notice still names its report.
    waiting: Vec<Fault>,
    /// When the snapshot was last published to the recorder.
    published: Option<Instant>,
    /// At most one pump a pass for an engine's wake (`pump_gate.rs`).
    pump_gate: PumpGate,
}

impl<E: Engine> Shell<E> {
    pub(crate) fn new(
        brand: &'static Brand,
        engine_info: &'static EngineInfo,
        first: Opened,
        startup: Startup,
        start_engine: StartEngine<E>,
        event_loop: &EventLoop<AppEvent>,
    ) -> Shell<E> {
        let menu_proxy = Mutex::new(event_loop.create_proxy());
        native_menu::install_event_handler(move || {
            let proxy = menu_proxy.lock().unwrap_or_else(PoisonError::into_inner);
            if let Err(e) = proxy.send_event(AppEvent::Menu) {
                log::warn!("failed to report a menu pick to the event loop: {e}");
            }
        });
        let open_proxy = Mutex::new(event_loop.create_proxy());
        default_browser::install_open_handler(move |urls| {
            let proxy = open_proxy.lock().unwrap_or_else(PoisonError::into_inner);
            if let Err(e) = proxy.send_event(AppEvent::OpenUrls(urls)) {
                log::warn!("failed to hand the system's URLs to the event loop: {e}");
            }
        });
        let home = first.browser.profile.clone();
        profiles::sweep_guests(&home);
        profiles::sweep_engine_data(&home);
        let updater = Updater::new(
            brand,
            startup.update_manifest.as_deref(),
            home.updates_dir(),
            event_loop.create_proxy(),
        );
        let channel = update::channel_at_start(
            &profiles::brand_dir(&home),
            updater.as_ref().is_some_and(Updater::has_channels),
        );
        match &updater {
            Some(updater) if updater.has_channels() => log::info!(
                "running {}; following the {} channel",
                brand.describe_build(),
                channel.name()
            ),
            Some(updater) => log::info!("running {}", updater.current()),
            None => log::info!(
                "{}: no build number or no update source; updates are off",
                brand.describe_build()
            ),
        }
        Shell {
            brand,
            engine_info,
            profiles: Vec::new(),
            start_engine: Some(start_engine),
            shared: Shared {
                proxy: event_loop.create_proxy(),
                updater: Rc::new(updater),
                open: Rc::new(RefCell::new(BTreeSet::new())),
                retired: Rc::new(RefCell::new(BTreeSet::new())),
            },
            waker: Arc::new(WinitWaker::new(event_loop.create_proxy())),
            first: Some(first),
            startup,
            menu_bar: native_menu::MenuBar::default(),
            menu_profile: None,
            menu_watch: Default::default(),
            active: None,
            update: UpdateStatus::Idle,
            channel,
            pending_urls: Vec::new(),
            home,
            quit_listed: false,
            deleted: Vec::new(),
            exiting: false,
            failed: false,
            faults: Faults::default(),
            waiting: Vec::new(),
            published: None,
            pump_gate: PumpGate::default(),
        }
    }

    /// False if the engine or the first window could not be started.
    /// Either way the app exits at once, and the process must report
    /// failure.
    pub(crate) fn started_cleanly(&self) -> bool {
        !self.failed
    }

    fn index_of(&self, profile: &str) -> Option<usize> {
        self.profiles.iter().position(|p| p.name() == profile)
    }

    /// The profile what names none is for: the one with the keyboard,
    /// else the one that last had it, else any.
    fn front(&self) -> Option<usize> {
        self.profiles
            .iter()
            .position(|p| p.has_focus() && !p.is_exiting())
            .or_else(|| {
                self.active
                    .as_deref()
                    .and_then(|name| self.index_of(name))
                    .filter(|i| !self.profiles[*i].is_exiting())
            })
            .or_else(|| self.profiles.iter().position(|p| !p.is_exiting()))
    }

    /// One turn of the profile at `index`: the one way from the shell
    /// into a profile. `None` when the turn panicked (the profile is
    /// torn down; `settle_faults` does the rest) or the profile faulted
    /// before.
    fn turn<R>(&mut self, index: usize, f: impl FnOnce(&mut ProfileApp<E>) -> R) -> Option<R> {
        self.profiles[index].turn(&mut self.faults, Instant::now(), f)
    }

    /// The state of every open profile, for the recorder. Each
    /// profile's facts are read in a turn of its own.
    pub(crate) fn snapshot(&mut self) -> osmena_core::diagnostics::Snapshot {
        let now = Instant::now();
        let mut profiles = Vec::new();
        for app in &mut self.profiles {
            if let Some(facts) = app.turn(&mut self.faults, now, |app| app.facts()) {
                profiles.push(facts);
            }
        }
        let fact = |label: &str, value: String| osmena_core::diagnostics::Fact {
            label: label.to_string(),
            value,
            concern: None,
        };
        osmena_core::diagnostics::Snapshot {
            uptime: diagnostics::uptime(),
            process: vec![
                fact("pid", std::process::id().to_string()),
                fact("version", self.brand.version.to_string()),
                fact("open profiles", self.profiles.len().to_string()),
                fact(
                    "profile in front",
                    self.active.clone().unwrap_or_else(|| "none".to_string()),
                ),
            ],
            system: Vec::new(),
            system_windows: Vec::new(),
            profiles,
        }
    }

    /// Start an engine for the profile `opened` holds and put its first
    /// windows on screen.
    fn start_profile(
        &mut self,
        opened: Opened,
        event_loop: &ActiveEventLoop,
    ) -> Result<(), String> {
        let Some(start_engine) = self.start_engine.as_mut() else {
            return Err("the browser is closing".to_string());
        };
        let waker: Arc<dyn Waker> = self.waker.clone();
        let (brand, engine_info, shared) = (self.brand, self.engine_info, self.shared.clone());
        // A panic in the start is the engine's start failing, not a fault
        // of a profile that is open: nothing of it is in the list yet.
        let made = boundary::contain(|| {
            let _phase = diagnostics::enter("engine-start");
            let engine = start_engine(&opened.browser.profile, waker).map_err(|e| e.to_string())?;
            Ok::<_, String>(ProfileApp::new(brand, engine_info, opened, engine, shared))
        });
        let app = match made {
            Ok(Ok(app)) => app,
            Ok(Err(e)) => return Err(e),
            Err(message) => return Err(format!("it panicked while starting: {message}")),
        };
        let name = app.name().to_string();
        self.shared.open.borrow_mut().insert(name.clone());
        self.profiles.push(Guarded::new(app));
        self.active = Some(name.clone());
        let index = self.profiles.len() - 1;
        let (update, channel) = (self.update.clone(), self.channel);
        let started = self.turn(index, |app| {
            app.follow_channel(channel);
            app.update_reported(update);
            app.start(event_loop);
        });
        if started.is_none() {
            return Err("it panicked while opening its windows".to_string());
        }
        diagnostics::journal("shell", format!("profile {name:?} opened"));
        Ok(())
    }

    /// Open the profile `name` in this process with `urls`: its last
    /// windows when its settings (or `restore`) say so. A profile that
    /// is open already gets the URLs as tabs and comes to the front.
    fn open_profile(
        &mut self,
        name: &str,
        urls: Urls,
        restore: bool,
        event_loop: &ActiveEventLoop,
    ) -> Result<(), String> {
        if let Some(index) = self.index_of(name) {
            if self.profiles[index].is_exiting() {
                return Err("it is closing; try again in a moment".to_string());
            }
            let opened = self.turn(index, |app| {
                let urls = match urls {
                    Urls::Parsed(urls) => urls,
                    Urls::Typed(typed) => app.typed_urls(&typed),
                };
                if !urls.is_empty() {
                    app.open_urls(urls, event_loop);
                }
                app.bring_to_front();
            });
            return match opened {
                Some(()) => Ok(()),
                None => Err("it faulted".to_string()),
            };
        }
        let profile = load::resolve(
            self.brand,
            self.engine_info,
            self.startup.data_dir.as_deref(),
            name,
        )?;
        if profiles::in_use(&profile.pid_path()) {
            return Err(format!(
                "profile {name:?} is open in another {} process; quit that one first",
                self.brand.name
            ));
        }
        let loaded = load::load(self.brand, profile)?;
        let urls = match urls {
            Urls::Parsed(urls) => urls,
            Urls::Typed(typed) => loaded.urls(&typed)?,
        };
        self.start_profile(loaded.open(urls, restore), event_loop)
    }

    /// Another start of the browser handed over its command line.
    fn relaunched(&mut self, relaunch: Relaunch, event_loop: &ActiveEventLoop) {
        log::info!("another start handed over: {relaunch:?}");
        let name = relaunch
            .profile
            .clone()
            .or_else(|| self.front().map(|i| self.profiles[i].name().to_string()))
            .unwrap_or_else(|| DEFAULT_PROFILE_NAME.to_string());
        // Starting the browser again with nothing to open asks for a
        // window, as it does everywhere.
        if relaunch.urls.is_empty()
            && let Some(index) = self.index_of(&name)
            && !self.profiles[index].is_exiting()
        {
            self.turn(index, |app| {
                app.run_commands(vec![Command::NewWindow], event_loop);
                app.bring_to_front();
            });
            return;
        }
        if let Err(e) = self.open_profile(
            &name,
            Urls::Typed(relaunch.urls),
            relaunch.restore,
            event_loop,
        ) {
            self.report(
                None,
                format!("cannot open profile {name:?}: {e}"),
                event_loop,
            );
        }
    }

    /// Say `message` in the status area of the profile at `index`, or
    /// of the one in front.
    fn report(&mut self, index: Option<usize>, message: String, event_loop: &ActiveEventLoop) {
        match index.or_else(|| self.front()) {
            Some(index) => {
                self.turn(index, |app| app.report_error(message, event_loop));
            }
            None => log::error!("{message}"),
        }
    }

    /// The names of the open profiles that a later start should bring
    /// back: `first` (the profile at that index) ahead of the rest, or
    /// the one in front when none is named. No guests, and no profile
    /// whose turn faulted (it stays closed or is reopened by its settling).
    fn open_names(&self, first: Option<usize>) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        let ordered = first
            .or_else(|| self.front())
            .into_iter()
            .chain(0..self.profiles.len());
        for index in ordered {
            let app = &self.profiles[index];
            let name = app.name().to_string();
            if !app.is_guest() && !app.faulted() && !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }

    /// Write down which profiles are open, for the next start. Only an
    /// engine that runs them together reads it.
    fn remember_open(&self, names: &[String]) {
        if self.engine_info.profiles_in_process && !names.is_empty() {
            profiles::write_open(&self.home, names);
        }
    }

    /// Carry out what the open profiles asked of the process, keep what
    /// they share the same in all of them, and take away the ones that
    /// are over. Called after every turn any of them had.
    fn after_turn(&mut self, event_loop: &ActiveEventLoop) {
        if self.exiting {
            return;
        }
        self.settle_faults(event_loop);
        if self.exiting {
            return;
        }
        for _ in 0..REQUEST_ROUNDS {
            // The indices gathered here are carried out below with no
            // removal in between: profiles are removed only by `settle_faults`
            // and `reap`, and `carry_out` calls neither (it may add profiles
            // at the end, which leaves every index as it is).
            let now = Instant::now();
            let mut requests: Vec<(usize, Request)> = Vec::new();
            for (i, app) in self.profiles.iter_mut().enumerate() {
                if let Some(taken) = app.turn(&mut self.faults, now, ProfileApp::take_requests) {
                    requests.extend(taken.into_iter().map(|r| (i, r)));
                }
            }
            if requests.is_empty() {
                break;
            }
            for (from, request) in requests {
                self.carry_out(from, request, event_loop);
            }
        }
        // Where the browser is with updates is one thing: a profile that
        // moved it (a check asked for, a restart) moves it for all.
        let now = Instant::now();
        let statuses: Vec<UpdateStatus> = self
            .profiles
            .iter_mut()
            .filter_map(|app| app.turn(&mut self.faults, now, |app| app.update_status().clone()))
            .collect();
        if let Some(status) = statuses.into_iter().find(|status| *status != self.update) {
            self.update = status;
            let target = self.update.clone();
            for app in &mut self.profiles {
                app.turn(&mut self.faults, now, |app| {
                    if *app.update_status() != target {
                        app.set_update_status(target.clone());
                    }
                });
            }
        }
        self.settle_faults(event_loop);
        if self.exiting {
            return;
        }
        self.reap(event_loop);
    }

    fn carry_out(&mut self, from: usize, request: Request, event_loop: &ActiveEventLoop) {
        match request {
            Request::OpenProfile { profile, urls } => {
                if let Err(e) = self.open_profile(&profile, Urls::Parsed(urls), false, event_loop) {
                    // A guest nothing will run is taken back now.
                    if let Ok(unused) = self.home.sibling(&profile)
                        && unused.guest
                        && let Err(e) = profiles::delete(&unused)
                    {
                        log::warn!("cannot remove the unused guest profile: {e}");
                    }
                    self.report(
                        Some(from),
                        format!("cannot open profile {profile:?}: {e}"),
                        event_loop,
                    );
                }
            }
            Request::HandOver => {
                if self.profiles.iter().all(|p| p.is_exiting())
                    && let Err(e) = self.open_profile(
                        DEFAULT_PROFILE_NAME,
                        Urls::Parsed(Vec::new()),
                        false,
                        event_loop,
                    )
                {
                    log::error!("cannot open the default profile: {e}");
                }
            }
            Request::QuitAll { force } => {
                // What is open now is what the next start brings back,
                // whatever each profile's own guard then does.
                self.remember_open(&self.open_names(Some(from)));
                self.quit_listed = true;
                let now = Instant::now();
                for (index, app) in self.profiles.iter_mut().enumerate() {
                    if index != from {
                        app.turn(&mut self.faults, now, |app| {
                            app.quit_relayed(force, event_loop)
                        });
                    }
                }
            }
            Request::ProfilesChanged => {
                let now = Instant::now();
                for (index, app) in self.profiles.iter_mut().enumerate() {
                    if index != from {
                        app.turn(&mut self.faults, now, |app| app.refresh_profiles());
                    }
                }
            }
            Request::UpdateChannel(requested) => {
                let has_channels = self
                    .shared
                    .updater
                    .as_ref()
                    .as_ref()
                    .is_some_and(Updater::has_channels);
                let channel = update::followed_channel(requested, has_channels);
                let now = Instant::now();
                if has_channels {
                    self.channel = channel;
                    self.update = UpdateStatus::Idle;
                    // Nothing is current until the check below starts (`Checks::retire`).
                    if let Some(updater) = self.shared.updater.as_ref() {
                        updater.retire_checks();
                    }
                    if let Err(e) = update::write_channel(&profiles::brand_dir(&self.home), channel)
                    {
                        log::warn!("cannot keep the update channel: {e}");
                    }
                    log::info!("following the {} channel", channel.name());
                    for (index, app) in self.profiles.iter_mut().enumerate() {
                        if index != from {
                            app.turn(&mut self.faults, now, |app| app.follow_channel(channel));
                        }
                    }
                    // Look for a build on it now, in the profile that asked.
                    self.turn(from, |app| {
                        app.run_commands(vec![Command::CheckForUpdates], event_loop)
                    });
                } else {
                    // One channel: nothing is written and the channel stays. The
                    // asking profile's model let go of its status on the request
                    // (`follow_channel` sets Idle), so it is given the browser's
                    // status back here, before `after_turn`'s sync: that sync then
                    // finds every profile equal to `self.update` and pushes nothing.
                    log::debug!(
                        "this build has one update channel; the {} channel request is set aside, following the {} channel",
                        requested.name(),
                        channel.name()
                    );
                    let status = self.update.clone();
                    for (index, app) in self.profiles.iter_mut().enumerate() {
                        app.turn(&mut self.faults, now, |app| {
                            app.follow_channel(channel);
                            if index == from {
                                app.set_update_status(status.clone());
                            }
                        });
                    }
                }
            }
        }
    }

    /// Take away the profiles whose windows are gone; with the last one
    /// goes the process.
    fn reap(&mut self, event_loop: &ActiveEventLoop) {
        // `after_turn` settles every fault before it reaps, and settling
        // removes a faulted profile from the list: so a faulted profile is
        // never closed here as an ordinary one.
        debug_assert!(self.faults.is_empty(), "a fault is settled before reaping");
        debug_assert!(
            self.profiles.iter().all(|p| !p.faulted()),
            "a faulted profile is settled, not reaped"
        );
        if !self.profiles.iter().any(|p| p.is_exiting()) {
            return;
        }
        let last = self.profiles.iter().all(|p| p.is_exiting());
        if last {
            // Closing the last window quits: the profile it was in is
            // the one to come back to. A Quit wrote the list already,
            // with every profile it found open.
            if !self.quit_listed {
                self.remember_open(&self.open_names(None));
            }
        } else {
            // Some profile outlived a Quit (its guard asked first): the
            // list is written again when the browser does go.
            self.quit_listed = false;
        }
        let mut index = 0;
        while index < self.profiles.len() {
            if self.profiles[index].is_exiting() {
                let app = self.profiles.remove(index);
                if app.window_failed() && self.profiles.is_empty() {
                    self.failed = true;
                }
                log::info!("closing profile {:?}", app.name());
                diagnostics::journal("shell", format!("profile {:?} closed", app.name()));
                {
                    let _phase = diagnostics::enter("engine-drop");
                    self.end_closing(app);
                }
            } else {
                index += 1;
            }
        }
        if self.profiles.is_empty() {
            self.exiting = true;
            // Nothing holds an engine any more: what they shared goes
            // now, inside the event loop, not when the process is torn
            // down around it.
            self.end_engines();
            event_loop.exit();
        }
    }

    /// Every profile is closed: drop what their engines shared, and take
    /// away what a deleted profile's engine wrote after the deletion.
    fn end_engines(&mut self) {
        let _phase = diagnostics::enter("engine-drop");
        self.start_engine = None;
        for profile in self.deleted.drain(..) {
            if let Err(e) = profiles::delete(&profile) {
                log::warn!(
                    "cannot remove what was left of profile {:?}: {e}",
                    profile.name
                );
            }
        }
    }

    /// Settle the faults of the profiles' turns (`boundary::settle`, to a
    /// fixed point: nothing is pending when it returns), then end the
    /// browser when nothing is left.
    fn settle_faults(&mut self, event_loop: &ActiveEventLoop) {
        if self.faults.is_empty() {
            return;
        }
        boundary::settle(self, event_loop, false);
        self.end_if_nothing_is_left(event_loop);
    }

    fn end_if_nothing_is_left(&mut self, event_loop: &ActiveEventLoop) {
        if self.exiting {
            return;
        }
        if boundary::outcome(self.profiles.len(), self.waiting.len()) == Outcome::Fail {
            // As when the first window cannot be opened: the browser
            // ends and says it failed.
            self.failed = true;
            self.exiting = true;
            self.end_engines();
            event_loop.exit();
        }
    }

    /// The watchdog's beat: say the main thread is here, then let every
    /// open profile look at itself, the one in front first (a scripted
    /// run's faults go to the first profile that asks).
    fn beat(&mut self, n: u64, event_loop: &ActiveEventLoop) {
        crate::diagnostics::watchdog::answered(n);
        self.menu_watch.expire();
        boundary::settle(self, event_loop, true);
        self.end_if_nothing_is_left(event_loop);
        if self.exiting {
            return;
        }
        let front = self.front();
        let mut order: Vec<usize> = front.into_iter().collect();
        order.extend((0..self.profiles.len()).filter(|i| Some(*i) != front));
        for index in order {
            if !self.profiles[index].is_exiting() {
                self.turn(index, |app| app.beat(event_loop));
            }
        }
        self.after_turn(event_loop);
    }

    /// Spin every engine and fold its events into its profile's model.
    fn pump(&mut self, event_loop: &ActiveEventLoop) {
        self.pump_gate.pumped();
        let now = Instant::now();
        for app in &mut self.profiles {
            if !app.is_exiting() {
                app.turn(&mut self.faults, now, |app| app.pump(event_loop));
            }
        }
        self.after_turn(event_loop);
    }

    /// Rebuild the menu bar if the profile in front changed, or its model
    /// said it moved since the bar was last built (or a beat passed).
    fn sync_menu_bar(&mut self) {
        let Some(index) = self.front() else {
            return;
        };
        let Some(revision) = self.turn(index, |app| app.menu_revision()) else {
            return;
        };
        if !self.menu_watch.due(self.profiles[index].name(), revision) {
            return;
        }
        let Some(entries) = self.turn(index, |app| app.menu_bar_entries()) else {
            return;
        };
        self.menu_bar.sync(entries);
        self.menu_profile = Some(self.profiles[index].name().to_string());
    }

    /// Run the commands of the menu bar items picked since the last
    /// time, in the profile the bar was showing.
    fn menu_picks(&mut self, event_loop: &ActiveEventLoop) {
        for id in native_menu::take_menu_ids() {
            let Some(command) = self.menu_bar.command(&id) else {
                continue;
            };
            let index = self
                .menu_profile
                .as_deref()
                .and_then(|name| self.index_of(name))
                .or_else(|| self.front());
            let Some(index) = index else {
                continue;
            };
            self.turn(index, |app| app.menu_pick(command, event_loop));
            self.after_turn(event_loop);
            if self.exiting {
                return;
            }
        }
    }
}

impl<E: Engine> ApplicationHandler<AppEvent> for Shell<E> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let _turn = diagnostics::turn("resumed");
        let Some(first) = self.first.take() else {
            return;
        };
        let (name, dir) = (
            first.browser.profile.name.clone(),
            first.browser.profile.dir.clone(),
        );
        if let Err(e) = self.start_profile(first, event_loop) {
            diagnostics::journal("shell", "dialog open (fatal: no engine)");
            let fatal = diagnostics::enter_modal("dialog");
            report_fatal(
                self.brand,
                &format!(
                    "{}: the browser engine failed to start for profile {name:?} \
                     (directory {}): {e}",
                    self.brand.binary,
                    dir.display()
                ),
            );
            drop(fatal);
            diagnostics::journal("shell", "dialog closed (fatal: no engine)");
            self.failed = true;
            self.exiting = true;
            self.end_engines();
            event_loop.exit();
            return;
        }
        // Again, over whatever hook the engine put there at its start.
        diagnostics::install_panic_hook();
        crate::process::bind_children_to_this_process();
        icon::set_dock_icon(self.brand);
        crate::diagnostics::watchdog::start(self.shared.proxy.clone());
        #[cfg(feature = "test-hooks")]
        crate::diagnostics::faults::announce();
        #[cfg(not(feature = "test-hooks"))]
        crate::diagnostics::warn_of_faults_asked();
        #[cfg(not(feature = "test-hooks"))]
        crate::sleep::warn_of_hook_asked();
        if let Some(delay) = self.startup.exit_after {
            let proxy = self.shared.proxy.clone();
            let _ = std::thread::Builder::new()
                .name("ExitAfter".to_string())
                .spawn(move || {
                    std::thread::sleep(delay);
                    if let Err(e) = proxy.send_event(AppEvent::ExitAfter(delay)) {
                        log::warn!("cannot ask the event loop to exit: {e}");
                    }
                });
        }
        if let Some(primary) = self.startup.primary.take() {
            let proxy = Mutex::new(self.shared.proxy.clone());
            primary.serve(move |relaunch| {
                let proxy = proxy.lock().unwrap_or_else(PoisonError::into_inner);
                if let Err(e) = proxy.send_event(AppEvent::Relaunch(relaunch)) {
                    log::warn!("failed to hand another start to the event loop: {e}");
                }
            });
        }
        // The other profiles that were open at the last quit, behind the
        // first: each with its own last windows, so only those that
        // bring them back (or all, with `--restore`).
        let restore = self.startup.restore;
        for other in std::mem::take(&mut self.startup.others) {
            let restores = restore
                || load::resolve(
                    self.brand,
                    self.engine_info,
                    self.startup.data_dir.as_deref(),
                    &other,
                )
                .ok()
                .and_then(|profile| {
                    osmena_core::Settings::load(&profile.settings_path(), self.brand).ok()
                })
                .is_some_and(|settings| settings.restore_windows_on_launch);
            if !restores {
                continue;
            }
            if let Err(e) = self.open_profile(&other, Urls::Parsed(Vec::new()), restore, event_loop)
            {
                log::error!("cannot open profile {other:?} again: {e}");
            }
        }
        // The first profile stays in front of the ones opened after it.
        if let Some(index) = self.index_of(&name) {
            self.active = Some(name);
            if self.profiles.len() > 1 {
                self.turn(index, |app| app.bring_to_front());
            }
        }
        let urls = std::mem::take(&mut self.pending_urls);
        if !urls.is_empty()
            && let Some(index) = self.front()
        {
            self.turn(index, |app| app.open_urls(urls, event_loop));
        }
        self.after_turn(event_loop);
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: winit::window::WindowId,
        event: WindowEvent,
    ) {
        let _turn = diagnostics::turn("window-event");
        if self.exiting {
            return;
        }
        if let Some(index) = self.profiles.iter().position(|p| p.owns_window(window_id)) {
            if matches!(event, WindowEvent::Focused(true)) {
                self.active = Some(self.profiles[index].name().to_string());
            }
            self.turn(index, |app| app.window_event(event_loop, window_id, event));
        }
        self.pump(event_loop);
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: AppEvent) {
        let _turn = diagnostics::turn("user-event");
        if self.exiting {
            return;
        }
        match event {
            AppEvent::Wake => {
                self.waker.taken();
                if self.pump_gate.wake() {
                    self.pump(event_loop);
                }
            }
            AppEvent::Menu => {
                self.menu_picks(event_loop);
                self.pump(event_loop);
            }
            AppEvent::Update {
                channel,
                check,
                status,
            } => {
                let newest = self
                    .shared
                    .updater
                    .as_ref()
                    .as_ref()
                    .map_or(0, Updater::newest_check);
                let Some(status) =
                    update::current_report(self.channel, newest, channel, check, status)
                else {
                    log::debug!(
                        "a report of the {} channel's check {check} came late and is dropped",
                        channel.name()
                    );
                    return;
                };
                let now = Instant::now();
                for app in &mut self.profiles {
                    app.turn(&mut self.faults, now, |app| {
                        app.update_reported(status.clone())
                    });
                }
                if !self.profiles.is_empty()
                    && let Some(update) = self.turn(0, |app| app.update_status().clone())
                {
                    self.update = update;
                }
            }
            AppEvent::Launch(profile, update) => {
                if let Some(index) = self.index_of(&profile) {
                    self.turn(index, |app| app.launch_reported(update));
                }
            }
            AppEvent::Relaunch(relaunch) => {
                self.relaunched(relaunch, event_loop);
                self.pump(event_loop);
            }
            AppEvent::OpenUrls(urls) => {
                match self.front() {
                    Some(index) => {
                        self.turn(index, |app| app.open_urls(urls, event_loop));
                    }
                    None => self.pending_urls.extend(urls),
                }
                self.pump(event_loop);
            }
            AppEvent::DefaultBrowserAnswered => {
                let now = Instant::now();
                for app in &mut self.profiles {
                    app.turn(&mut self.faults, now, |app| {
                        app.refresh_default_browser();
                        // An answer that left things as they were still
                        // needs the bar back in the settings window's terms.
                        app.redraw_all();
                    });
                }
            }
            AppEvent::Typed(text) => {
                if let Some(index) = self.profiles.iter().position(|p| p.has_focus()) {
                    self.turn(index, |app| app.typed(text));
                }
                self.pump(event_loop);
            }
            AppEvent::Beat(n) => self.beat(n, event_loop),
            AppEvent::ExitAfter(delay) => {
                // What a smoke test reads: did the pages load.
                let now = Instant::now();
                let mut tabs = Vec::new();
                for app in &mut self.profiles {
                    if let Some(described) =
                        app.turn(&mut self.faults, now, |app| app.describe_tabs())
                    {
                        tabs.extend(described);
                    }
                }
                // The recorded line names each tab by its id, its address
                // and its title's length; the titles go on their own line
                // under the page-text target, which is not recorded.
                for osmena_core::diagnostics::QuitLine { target, text } in
                    osmena_core::diagnostics::quit_lines(delay, &tabs)
                {
                    match target {
                        Some(target) => log::info!(target: target, "{text}"),
                        None => log::info!("{text}"),
                    }
                }
                if let Some(index) = self.front() {
                    self.turn(index, |app| {
                        app.run_commands(vec![Command::Quit], event_loop)
                    });
                }
                self.after_turn(event_loop);
            }
        }
    }

    /// Everything pending is handled: give every profile its timers, and
    /// sleep until the earliest of what they wait for (a delayed
    /// repaint, a file to write) or the next event, whichever comes
    /// first.
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let _turn = diagnostics::turn("about-to-wait");
        if self.exiting {
            return;
        }
        // One profile runs the automatic update checks: the first open.
        let now = Instant::now();
        for (index, app) in self.profiles.iter_mut().enumerate() {
            app.turn(&mut self.faults, now, |app| app.set_update_lead(index == 0));
        }
        if cfg!(target_os = "macos") {
            self.sync_menu_bar();
        }
        let mut next = None;
        for app in &mut self.profiles {
            let wake = app.turn(&mut self.faults, now, |app| app.about_to_wait(event_loop));
            next = repaint::earliest(next, wake.flatten());
        }
        // A timer may have run a command (an update check, a warm).
        self.after_turn(event_loop);
        if self.exiting {
            return;
        }
        // A recent snapshot for whoever writes a report from another
        // thread (a panic, a hang): at most one a second, and only
        // here, after a turn ran.
        if self
            .published
            .is_none_or(|at| at.elapsed() >= Duration::from_secs(1))
        {
            self.published = Some(Instant::now());
            diagnostics::publish(self.snapshot());
        }
        event_loop.set_control_flow(match next {
            Some(at) => ControlFlow::WaitUntil(at),
            None => ControlFlow::Wait,
        });
        // A wake the engines were owed in this pass is served in the
        // next, after the system has delivered what it holds.
        if self.pump_gate.pass_ended() {
            self.waker.wake();
        }
    }

    /// Runs on every exit path, including macOS `terminate:` from the
    /// Dock menu, which otherwise ends the process without dropping the
    /// shell. Tear down in dependency order: each profile's windows
    /// before its engine, every engine before what they share.
    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        let _turn = diagnostics::turn("exiting");
        if !self.profiles.is_empty() {
            // Still open: the system ended the application around them.
            self.remember_open(&self.open_names(None));
        }
        self.exiting = true;
        {
            let _phase = diagnostics::enter("engine-drop");
            let closing: Vec<Guarded<ProfileApp<E>>> = self.profiles.drain(..).collect();
            for app in closing {
                self.end_closing(app);
            }
        }
        self.end_engines();
        // After every engine is gone: a run that dies in its teardown
        // is not a clean exit.
        diagnostics::clean_exit();
    }
}

impl<E: Engine> Settles for Shell<E> {
    type Ctx = ActiveEventLoop;

    fn faults(&mut self) -> &mut Faults {
        &mut self.faults
    }

    fn waiting(&mut self) -> &mut Vec<Fault> {
        &mut self.waiting
    }

    fn end(&mut self, fault: &Fault) {
        crate::diagnostics::journal(
            "shell",
            format!("profile {:?} faulted: {}", fault.name, fault.message),
        );
        if let Some(index) = self.index_of(&fault.name) {
            // Torn down already: only the drop is left.
            let gone = self.profiles.remove(index);
            let _phase = crate::diagnostics::enter("engine-drop");
            let ended = gone.end(|_| ());
            if let Some(caught) = ended.panic {
                self.panicked_ending(&fault.name, caught);
            }
        }
    }

    fn stays_closed(&mut self, fault: &Fault, _event_loop: &ActiveEventLoop) {
        log::error!(
            "profile {:?} faulted again within a minute of being reopened: it stays closed",
            fault.name
        );
        crate::diagnostics::journal("shell", format!("profile {:?} stays closed", fault.name));
        self.tell_not_reopened(&fault.name, Unopened::Refault);
    }

    fn ended_closing(&mut self, fault: &Fault) {
        log::error!(
            "profile {:?} faulted while it was closing: it is not reopened",
            fault.name
        );
        crate::diagnostics::journal(
            "shell",
            format!(
                "profile {:?} closed after a fault while it was closing",
                fault.name
            ),
        );
        // A fault is a fault: the process ends with a failure, whether
        // the profile's fault came during a Quit or after its last window
        // closed. `failed` is only ever set, so `reap`'s ordinary exit
        // does not clear it.
        self.failed = true;
    }

    fn open(&mut self, fault: &Fault, again: bool, event_loop: &ActiveEventLoop) -> Opening {
        let name = fault.name.clone();
        match boundary::contain_noted(|| {
            self.open_profile(&name, Urls::Parsed(Vec::new()), true, event_loop)
        }) {
            Ok(Ok(())) => {
                crate::diagnostics::journal("shell", format!("profile {name:?} reopened"));
                let notice = restart_notice(&fault.note);
                if let Some(index) = self.index_of(&name) {
                    self.turn(index, |app| app.notify(notice));
                }
                Opening::Opened
            }
            // Its opening panicked: the fault is pending, and settled next
            // (a fault that stays closed is told so by `stays_closed`).
            Ok(Err(_)) if self.faults.pending_for(&name) => Opening::Refused,
            Ok(Err(e)) if again => {
                log::warn!("cannot reopen profile {name:?} yet ({e}); trying once more");
                Opening::Refused
            }
            Ok(Err(e)) => {
                log::error!("cannot reopen profile {name:?}: {e}");
                self.tell_not_reopened(&name, Unopened::Failed);
                Opening::Refused
            }
            Err(caught) => {
                log::error!("reopening profile {name:?} panicked: {}", caught.message);
                self.tell_not_reopened(&name, Unopened::Failed);
                Opening::Failed
            }
        }
    }
}

/// Why a faulted profile is not open again, as the user is told.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Unopened {
    /// It faulted again within a minute of its last reopening.
    Refault,
    /// Its reopening was refused for the last time, or panicked.
    Failed,
}

impl<E: Engine> Shell<E> {
    /// A profile that is not open again after a fault is said so as a
    /// notice in the front profile's status area, and journaled (no
    /// incident and no report: it is not an engine error). With no
    /// profile open it is only logged.
    fn tell_not_reopened(&mut self, name: &str, why: Unopened) {
        let message = reopen_refused_text(name, why);
        crate::diagnostics::journal("shell", message.clone());
        match self.front() {
            Some(index) => {
                self.turn(index, |app| app.notify(message));
            }
            None => log::error!("{message}"),
        }
    }

    /// A profile whose last turn or drop panicked as it ended: the
    /// browser's exit code is a failure. This opens nothing: a closing
    /// profile stays closed, and a faulted one whose old instance panicked
    /// as it was dropped is still reopened by `settle` if its fault says so.
    fn panicked_ending(&mut self, name: &str, caught: Caught) {
        log::error!(
            "profile {name:?} panicked while it was ending: {}",
            caught.message
        );
        crate::diagnostics::journal("shell", ending_panic_line(name, &caught.message));
        self.failed = true;
    }

    /// Take away a profile that is over: its shutdown (`ProfileApp::shutdown`)
    /// and its drop, its deleted directory kept for `end_engines`, and a
    /// panic in either is a failure of the browser.
    fn end_closing(&mut self, app: Guarded<ProfileApp<E>>) {
        let name = app.name().to_string();
        let ended = app.end(ProfileApp::shutdown);
        self.deleted.extend(ended.value.flatten());
        if let Some(caught) = ended.panic {
            self.panicked_ending(&name, caught);
        }
    }
}

/// What the user is told when a profile is not open again after a
/// fault: one sentence, naming the profile, and why.
fn reopen_refused_text(name: &str, why: Unopened) -> String {
    match why {
        Unopened::Refault => {
            format!("Profile {name:?} was not reopened, having faulted again within a minute.")
        }
        Unopened::Failed => format!("Profile {name:?} could not be reopened after a fault."),
    }
}

/// The journal's line for a profile whose shutdown or drop panicked as it
/// ended.
fn ending_panic_line(name: &str, message: &str) -> String {
    format!("profile {name:?} panicked while it was ending: {message}")
}

/// What the restart notice of a reopened profile says: the report of the
/// fault that closed it, as the panic hook left it.
fn restart_notice(note: &PanicNote) -> String {
    match note {
        PanicNote::Written(path) => format!(
            "This profile was restarted after a fault. A report was saved: {}",
            path.display()
        ),
        PanicNote::Earlier(path) => format!(
            "This profile was restarted after a fault. A fault at the same place was reported earlier: {}",
            path.display()
        ),
        PanicNote::Nothing => {
            "This profile was restarted after a fault. No report could be saved.".to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_restart_notice_names_the_fault_report_or_says_there_is_none() {
        assert_eq!(
            restart_notice(&PanicNote::Written(PathBuf::from(
                "/d/20261202-153127-panic.md"
            ))),
            "This profile was restarted after a fault. A report was saved: /d/20261202-153127-panic.md"
        );
        assert_eq!(
            restart_notice(&PanicNote::Earlier(PathBuf::from(
                "/d/20261202-153127-panic.md"
            ))),
            "This profile was restarted after a fault. A fault at the same place was reported earlier: /d/20261202-153127-panic.md"
        );
        assert_eq!(
            restart_notice(&PanicNote::Nothing),
            "This profile was restarted after a fault. No report could be saved."
        );
    }

    #[test]
    fn a_profile_that_stays_closed_is_told_by_name_and_why_in_one_sentence() {
        assert_eq!(
            reopen_refused_text("work", Unopened::Refault),
            "Profile \"work\" was not reopened, having faulted again within a minute."
        );
        assert_eq!(
            reopen_refused_text("work", Unopened::Failed),
            "Profile \"work\" could not be reopened after a fault."
        );
    }

    #[test]
    fn a_panic_as_a_profile_ends_is_journaled_with_its_profile_and_message() {
        assert_eq!(
            ending_panic_line("work", "boom in the drop"),
            "profile \"work\" panicked while it was ending: boom in the drop"
        );
    }
}
