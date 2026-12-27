//! What a browser built on osmena tells the shared layers about itself.
//!
//! Two constants, both owned by the binary crate: the [`Brand`] (the
//! product: its name, where its data lives, its icon) and the
//! [`EngineInfo`] (the engine: its name and version, the directory its
//! state goes in, what it can and cannot do). They are kept apart so a
//! brand can sit on another engine without touching either.

/// The product identity. One `static` per browser, passed by reference to
/// the shared layers that need it; there is no global.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Brand {
    /// Shown to the user: window titles, dialogs. "Paladin".
    pub name: &'static str,
    /// The executable and command-line name, and the prefix of error
    /// messages on stderr. "paladin".
    pub binary: &'static str,
    /// The directory under the per-user config directory that holds every
    /// profile. Usually the same as `name`.
    pub data_dir: &'static str,
    /// The homepage of a fresh profile.
    pub homepage: &'static str,
    /// The chrome colour of a fresh profile (the settings window offers
    /// every [`ChromeColor`]).
    pub chrome_color: ChromeColor,
    /// The application icon as a PNG, straight RGBA8, 256 px square.
    pub icon_png: &'static [u8],
    /// The version of this build: `env!("CARGO_PKG_VERSION")` of the
    /// binary crate.
    pub version: &'static str,
    /// The build number CI stamped into this build, from the
    /// [`crate::update::BUILD_NUMBER_ENV`] environment variable at compile
    /// time (`crate::update::build_number(option_env!(..))`). `None` for
    /// a build made outside CI, which never updates itself.
    pub build: Option<u64>,
    /// The channel this build was made for, stamped at compile time
    /// (`crate::update::build_channel(option_env!("OSMENA_BUILD_CHANNEL"))`).
    /// For display only (the build's description, the log, the settings
    /// window's channel note): no update decision reads it. `None` for a
    /// build made outside the release pipeline and for a brand with one
    /// channel.
    pub channel: Option<Channel>,
    /// Where this brand's builds are announced, so the browser can check
    /// for a newer one; `None` for a browser that never checks.
    pub updates: Option<UpdateSource>,
    /// The OAuth client id of this product's Google Cloud "Desktop app"
    /// client, which the Launch Panel's Drive tile signs in with (an
    /// installed app's id is not a secret: the sign-in is secured by
    /// PKCE, not by it). `None` leaves the Drive tile out of the panel.
    /// Browsers read it at compile time from an environment variable
    /// (`option_env!`) so CI stamps it without committing it.
    pub google_client_id: Option<&'static str>,
}

impl Brand {
    /// The running build, if CI numbered it.
    pub fn build_id(&self) -> Option<BuildId> {
        self.build.map(|build| BuildId::new(self.version, build))
    }

    /// Whether this build can check for and install newer ones: it has
    /// a number and the brand has a source.
    pub fn can_update(&self) -> bool {
        self.build.is_some() && self.updates.is_some()
    }

    /// "Paladin 0.1.0 (build 150)", or "Paladin 0.1.0 (local build)".
    /// A build stamped with its channel names it after the number:
    /// "(build 150, stable)".
    pub fn describe_build(&self) -> String {
        format!("{} {} ({})", self.name, self.version, self.build_note())
    }

    /// What stands in the brackets of [`Brand::describe_build`]:
    /// "build 150, stable", "build 150" or "local build". The system's
    /// About panel shows it after the version, in brackets of its own.
    pub fn build_note(&self) -> String {
        match (self.build, self.channel) {
            (Some(build), Some(channel)) => format!("build {build}, {}", channel.name()),
            (Some(build), None) => format!("build {build}"),
            (None, _) => "local build".to_string(),
        }
    }
}

use url::Url;

use crate::settings::ChromeColor;
use crate::update::{BuildId, Channel, UpdateSource};

/// What an engine offers for browser extensions. `None` in
/// [`EngineInfo::extensions`] means the engine runs none, and the chrome
/// shows nothing about them.
#[derive(Clone, Copy, Debug)]
pub struct ExtensionSupport {
    /// The store extensions come from. "Chrome Web Store".
    pub store_name: &'static str,
    /// The store's front page, for the "visit the store" entry.
    pub store_url: &'static str,
    /// The id of the extension a page of the store describes, when `url`
    /// is such a page, so the chrome can offer to install it.
    pub store_item_id: fn(&Url) -> Option<String>,
    /// Whether the engine shows an extension's side panel: it answers
    /// `EngineAction::CreateView` with a view the window paints beside
    /// the page. The chrome draws no panel otherwise.
    pub side_panels: bool,
}

/// Two supports are the same store with the same abilities; the
/// function is not compared (function pointers compare unreliably).
impl PartialEq for ExtensionSupport {
    fn eq(&self, other: &ExtensionSupport) -> bool {
        self.store_name == other.store_name
            && self.store_url == other.store_url
            && self.side_panels == other.side_panels
    }
}

/// What an engine can do to a page beyond showing it, for the page's
/// context menu: an entry whose tool the engine lacks is left out of the
/// menu. Each maps to a `PageCommand` the engine's tab host receives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageTools {
    /// Save a link's target, an image, a video, or the page to disk,
    /// asking where (`PageCommand::Save`).
    pub save: bool,
    /// Put an image on the clipboard (`PageCommand::CopyImage`).
    pub copy_image: bool,
    /// Paste without formatting (`PageCommand::PasteAsPlainText`).
    pub paste_plain: bool,
    /// Toggle a video's or audio's looping and controls
    /// (`PageCommand::SetMediaLoop`, `SetMediaControls`).
    pub media_controls: bool,
    /// Print the page (`PageCommand::Print`).
    pub print: bool,
    /// Show the page's source (`PageCommand::ViewSource`).
    pub view_source: bool,
    /// Open the developer tools on an element (`PageCommand::Inspect`).
    pub inspect: bool,
}

impl PageTools {
    /// An engine with none of them: the menu keeps what the model can do
    /// alone (open links, copy addresses) and the editing basics.
    pub const NONE: PageTools = PageTools {
        save: false,
        copy_image: false,
        paste_plain: false,
        media_controls: false,
        print: false,
        view_source: false,
        inspect: false,
    };

    pub const ALL: PageTools = PageTools {
        save: true,
        copy_image: true,
        paste_plain: true,
        media_controls: true,
        print: true,
        view_source: true,
        inspect: true,
    };
}

/// The engine identity. One `static` per engine crate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EngineInfo {
    /// "Servo", "Chromium".
    pub name: &'static str,
    /// Shown next to the name where a limitation is explained. "0.7.0".
    pub version: &'static str,
    /// The subdirectory of a profile that holds the engine's own state:
    /// cookies, local storage, the HTTP cache.
    pub data_dir: &'static str,
    /// Whether the engine can stop a load in progress. The chrome shows a
    /// disabled Stop button, with the reason, when it cannot.
    pub supports_stop: bool,
    /// Whether the engine searches a page for text (the find bar,
    /// `TabHost::find`). The bar's shortcut and menu entries are disabled
    /// when it cannot.
    pub find: bool,
    /// Whether the engine downloads files and reports them
    /// (`EngineEvent::DownloadUpdated`, `Engine::configure_downloads`).
    /// The downloads button and its entries are left out otherwise.
    pub downloads: bool,
    /// Pixels one wheel notch scrolls, when the platform reports the
    /// wheel in lines. Engines scroll different distances per notch.
    pub wheel_line_px: f32,
    /// Browser extensions, if the engine runs them.
    pub extensions: Option<ExtensionSupport>,
    /// What the page's context menu may offer beyond the model's own
    /// entries.
    pub page_tools: PageTools,
    /// Whether one process can run several profiles at once: the shell
    /// then starts an engine per open profile in the same process (the
    /// start closure is called again for each), and a second launch of
    /// the browser hands its command line to the one already running.
    /// False for an engine whose state is process-global: every profile
    /// is then a process of its own, as before.
    pub profiles_in_process: bool,
    /// Whether the engine says when a page left a key press alone
    /// (`EngineEvent::KeyUnhandled`, for every key-down no handler of the
    /// page cancelled and the engine did not use itself). The shell then
    /// gives a page the keys of the commands that are not reserved
    /// (`CommandKind::reserved`) before it runs them, and runs one only
    /// on that word. An engine that cannot say gets no such key: the
    /// command runs at once and the page never sees it, as before.
    pub unhandled_keys: bool,
    /// Whether the engine can magnify a page about a point
    /// (`EngineInput::Pinch`), as a browser does for a touchpad's pinch.
    /// The shell then sends a pinch gesture there and leaves the model's
    /// zoom alone; for an engine that cannot, the gesture steps the
    /// model's zoom, which knows no point.
    pub pinch_zoom: bool,
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;

    /// A brand for tests.
    pub(crate) static BRAND: Brand = Brand {
        name: "Osmena",
        binary: "osmena",
        data_dir: "Osmena",
        homepage: "https://home.example/",
        chrome_color: ChromeColor::Slate,
        icon_png: &[],
        version: "0.1.0",
        build: Some(7),
        channel: None,
        updates: Some(UpdateSource {
            manifest_url: "https://updates.example/latest.toml",
            developer_manifest_url: Some("https://updates.example/developer/latest.toml"),
        }),
        google_client_id: Some("test-client.apps.googleusercontent.com"),
    };

    /// An engine for tests.
    pub(crate) static ENGINE: EngineInfo = EngineInfo {
        name: "TestEngine",
        version: "0.0",
        data_dir: "engine",
        supports_stop: true,
        find: true,
        downloads: true,
        wheel_line_px: 40.0,
        extensions: None,
        page_tools: PageTools::ALL,
        profiles_in_process: false,
        unhandled_keys: false,
        pinch_zoom: false,
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_item(_: &Url) -> Option<String> {
        None
    }

    fn some_item(_: &Url) -> Option<String> {
        Some("x".to_string())
    }

    #[test]
    fn a_build_describes_itself_with_its_number_and_its_channel() {
        let brand = super::test_support::BRAND;
        let (name, version) = (brand.name, brand.version);
        let stamped = Brand {
            build: Some(131),
            channel: Some(Channel::Stable),
            ..brand
        };
        assert_eq!(
            stamped.describe_build(),
            format!("{name} {version} (build 131, stable)")
        );
        assert_eq!(stamped.build_note(), "build 131, stable");
        // A numbered build with no channel stamp reads as it always did.
        let numbered = Brand {
            build: Some(131),
            channel: None,
            ..brand
        };
        assert_eq!(
            numbered.describe_build(),
            format!("{name} {version} (build 131)")
        );
        assert_eq!(numbered.build_note(), "build 131");
        // A local build has neither, whatever it was stamped with.
        let local = Brand {
            build: None,
            channel: Some(Channel::Developer),
            ..brand
        };
        assert_eq!(
            local.describe_build(),
            format!("{name} {version} (local build)")
        );
        assert_eq!(local.build_note(), "local build");
    }

    #[test]
    fn supports_differ_by_their_side_panels_and_not_by_the_function() {
        let plain = ExtensionSupport {
            store_name: "Test Store",
            store_url: "https://store.example/",
            store_item_id: no_item,
            side_panels: false,
        };
        let other_function = ExtensionSupport {
            store_item_id: some_item,
            ..plain
        };
        let with_panels = ExtensionSupport {
            side_panels: true,
            ..plain
        };
        assert_eq!(plain, other_function);
        assert_ne!(plain, with_panels);
    }
}
