//! Links for another application (`osmena_core::external`): the
//! question put to the user in a dialog of the system's, the name of
//! the application the system would open a link with, and the handing
//! over of the link.

use osmena_core::external;
use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
use url::Url;
use winit::window::Window;

const OPEN: &str = "Open";
const CANCEL: &str = "Cancel";

/// What the system says about `link` before anyone is asked.
// Only macOS names the application or says there is none; elsewhere the
// answer is always `Unknown`, and the other two are never made.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub enum Handler {
    /// It opens such links with the application of this name.
    Named(String),
    /// It does not say which application opens them; it may have one.
    Unknown,
    /// No application opens them.
    None,
}

/// Ask whether `link`, which the page at `page` asked for, may be opened
/// in `app`, over `parent` (a sheet on it where the system has sheets).
/// Blocks until the dialog is answered. Anything but the opening button
/// is a refusal.
pub fn ask(parent: Option<&Window>, page: &Url, link: &Url, app: Option<&str>) -> bool {
    let (message, detail) = external::question(page, link, app);
    let dialog = MessageDialog::new()
        .set_level(MessageLevel::Info)
        .set_title(message)
        .set_description(detail)
        .set_buttons(buttons());
    let dialog = match parent {
        Some(window) => dialog.set_parent(window),
        None => dialog,
    };
    opens(&dialog.show())
}

/// "Open" and "Cancel" where the system's dialog takes button names of
/// ours; elsewhere its own Yes and No, which the question reads well
/// over.
fn buttons() -> MessageButtons {
    if cfg!(target_os = "macos") {
        MessageButtons::OkCancelCustom(OPEN.to_string(), CANCEL.to_string())
    } else {
        MessageButtons::YesNo
    }
}

fn opens(result: &MessageDialogResult) -> bool {
    match result {
        MessageDialogResult::Yes => true,
        MessageDialogResult::Custom(label) => label == OPEN,
        MessageDialogResult::No | MessageDialogResult::Ok | MessageDialogResult::Cancel => false,
    }
}

/// The application the system opens `link` with.
pub fn handler(link: &Url) -> Handler {
    platform::handler(link)
}

/// Hand `link` to the application the system opens it with.
pub fn open(link: &Url) -> Result<(), String> {
    platform::open(link)
}

#[cfg(target_os = "macos")]
mod platform {
    use super::Handler;
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::{NSBundle, NSString, NSURL, ns_string};
    use url::Url;

    fn ns_url(link: &Url) -> Option<objc2::rc::Retained<NSURL>> {
        NSURL::URLWithString(&NSString::from_str(link.as_str()))
    }

    pub(super) fn handler(link: &Url) -> Handler {
        let Some(url) = ns_url(link) else {
            return Handler::None;
        };
        let Some(app) = NSWorkspace::sharedWorkspace().URLForApplicationToOpenURL(&url) else {
            return Handler::None;
        };
        let from_bundle = NSBundle::bundleWithURL(&app).and_then(|bundle| {
            [
                ns_string!("CFBundleDisplayName"),
                ns_string!("CFBundleName"),
            ]
            .into_iter()
            .find_map(|key| {
                bundle
                    .objectForInfoDictionaryKey(key)
                    .and_then(|name| name.downcast::<NSString>().ok())
                    .map(|name| name.to_string())
                    .filter(|name| !name.trim().is_empty())
            })
        });
        let from_path = || {
            app.lastPathComponent()
                .map(|name| name.to_string().trim_end_matches(".app").to_string())
                .filter(|name| !name.is_empty())
        };
        match from_bundle.or_else(from_path) {
            Some(name) => Handler::Named(name),
            None => Handler::Unknown,
        }
    }

    pub(super) fn open(link: &Url) -> Result<(), String> {
        let url = ns_url(link).ok_or("the system cannot read the address")?;
        if NSWorkspace::sharedWorkspace().openURL(&url) {
            Ok(())
        } else {
            Err("the system did not open it".to_string())
        }
    }
}

#[cfg(windows)]
mod platform {
    use super::Handler;
    use url::Url;

    pub(super) fn handler(_link: &Url) -> Handler {
        Handler::Unknown
    }

    pub(super) fn open(link: &Url) -> Result<(), String> {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let verb = wide("open");
        let file = wide(link.as_str());
        // SAFETY: both strings are NUL-terminated and live across the
        // call; the other pointers may be null.
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        // ShellExecuteW reports success as a value above 32.
        if result as isize > 32 {
            Ok(())
        } else {
            Err(format!("ShellExecuteW answered {}", result as isize))
        }
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod platform {
    use super::Handler;
    use url::Url;

    pub(super) fn handler(_link: &Url) -> Handler {
        Handler::Unknown
    }

    pub(super) fn open(link: &Url) -> Result<(), String> {
        std::process::Command::new("xdg-open")
            .arg(link.as_str())
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_opening_button_opens() {
        assert!(opens(&MessageDialogResult::Yes));
        assert!(opens(&MessageDialogResult::Custom(OPEN.to_string())));
        for refusal in [
            MessageDialogResult::No,
            MessageDialogResult::Cancel,
            MessageDialogResult::Ok,
            MessageDialogResult::Custom(CANCEL.to_string()),
            MessageDialogResult::Custom(String::new()),
        ] {
            assert!(!opens(&refusal), "{refusal:?}");
        }
    }
}
