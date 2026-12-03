//! What the system is asked about this process: its threads' stacks and
//! the reports the system wrote of it. macOS; nothing elsewhere.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use osmena_core::WindowId;
use osmena_core::diagnostics::SystemWindow;
use winit::event::MouseButton;

/// The longest part of a sample a report quotes.
const SAMPLE_LINES: usize = 200;

/// The main thread's stack out of `sample`'s output: from the thread's
/// line under "Call graph:" to the next thread's, without the indent.
pub(crate) fn main_thread_part(sample: &str) -> Option<String> {
    let mut lines = sample
        .lines()
        .skip_while(|line| !line.starts_with("Call graph:"))
        .skip(1);
    let is_thread = |line: &str| {
        line.strip_prefix("    ")
            .and_then(|rest| rest.split_whitespace().nth(1))
            .is_some_and(|word| word.starts_with("Thread_"))
    };
    let first = lines.find(|line| is_thread(line) && line.contains("com.apple.main-thread"))?;
    let mut part = vec![first.trim_start().to_string()];
    for line in lines {
        if line.trim().is_empty() || is_thread(line) {
            break;
        }
        if part.len() == SAMPLE_LINES {
            part.push("…".to_string());
            break;
        }
        part.push(line.strip_prefix("    ").unwrap_or(line).to_string());
    }
    Some(part.join("\n"))
}

/// The reports under `dirs` that the system wrote of the process named
/// `executable` at or after `since_unix`, oldest first.
pub(crate) fn reports_in(dirs: &[PathBuf], executable: &str, since_unix: u64) -> Vec<PathBuf> {
    let since = UNIX_EPOCH + Duration::from_secs(since_unix);
    let mut found: Vec<(SystemTime, PathBuf)> = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let kind = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default();
            if !name.starts_with(executable) || !matches!(kind, "ips" | "hang" | "diag" | "crash") {
                continue;
            }
            let Ok(written) = entry.metadata().and_then(|m| m.modified()) else {
                continue;
            };
            if written >= since {
                found.push((written, path));
            }
        }
    }
    found.sort();
    found.into_iter().map(|(_, path)| path).collect()
}

/// Where the system keeps its reports of this user's processes.
pub(crate) fn report_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if cfg!(target_os = "macos") {
        if let Some(home) = std::env::var_os("HOME") {
            dirs.push(PathBuf::from(home).join("Library/Logs/DiagnosticReports"));
        }
        dirs.push(PathBuf::from("/Library/Logs/DiagnosticReports"));
    }
    dirs
}

/// The system's reports of `executable` since `since_unix`.
pub(crate) fn system_reports(executable: &str, since_unix: u64) -> Vec<PathBuf> {
    reports_in(&report_dirs(), executable, since_unix)
}

/// This process's name as the system's reports begin with it.
pub(crate) fn executable_name() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|path| {
            path.file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
        })
        .unwrap_or_default()
}

/// Every thread's stack of process `pid`, sampled for `seconds` and
/// written to `into`; the main thread's part is returned. Blocks for the
/// sampling and the symbol lookup after it, so never call it on the main
/// thread or on the watchdog's.
#[cfg(target_os = "macos")]
pub(crate) fn sample(pid: u32, seconds: u32, into: &Path) -> Option<String> {
    use std::process::{Command, Stdio};
    use std::time::Instant;

    let mut child = Command::new("/usr/bin/sample")
        .arg(pid.to_string())
        .arg(seconds.to_string())
        .arg("-file")
        .arg(into)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    // The sampling, then symbols for a large process: a generous limit.
    let limit = Instant::now() + Duration::from_secs(u64::from(seconds) + 30);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < limit => std::thread::sleep(Duration::from_millis(100)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    main_thread_part(&std::fs::read_to_string(into).ok()?)
}

/// Elsewhere no sample is taken, so there is no stack to return.
#[cfg(not(target_os = "macos"))]
pub(crate) fn sample(_pid: u32, _seconds: u32, _into: &Path) -> Option<String> {
    None
}

/// The button of a mouse button number, as winit names it on macOS: 0 the
/// left, 1 the right, 2 the middle, 3 back, 4 forward, and any other number
/// `Other`, which is what its `buttonNumber` says.
fn button_from_number(number: usize) -> MouseButton {
    match number {
        0 => MouseButton::Left,
        1 => MouseButton::Right,
        2 => MouseButton::Middle,
        3 => MouseButton::Back,
        4 => MouseButton::Forward,
        n => MouseButton::Other(n as u16),
    }
}

/// The buttons a mask of `+[NSEvent pressedMouseButtons]` names: bit `n` is
/// the button of number `n` (`buttonNumber`), so each bit is the button
/// winit names for it, `Other` from 5 up.
fn buttons_from_mask(mask: usize) -> Vec<MouseButton> {
    (0..usize::BITS)
        .filter(|&bit| mask & (1usize << bit) != 0)
        .map(|bit| button_from_number(bit as usize))
        .collect()
}

/// The mask `+[NSEvent pressedMouseButtons]` gives: the buttons down
/// whatever the event stream says. Callable from any thread.
#[cfg(target_os = "macos")]
fn pressed_mask() -> Option<usize> {
    use objc2::{class, msg_send};
    // SAFETY: a class method with no arguments returning NSUInteger, which
    // is `usize`.
    let mask: usize = unsafe { msg_send![class!(NSEvent), pressedMouseButtons] };
    Some(mask)
}

/// Elsewhere the system is not asked which buttons are down.
#[cfg(not(target_os = "macos"))]
fn pressed_mask() -> Option<usize> {
    None
}

/// The name a mouse button goes by in a snapshot and in a capture: its
/// `Debug` spelling (`Left`, `Other(7)`), which the findings compare.
pub(crate) fn button_name(button: MouseButton) -> String {
    format!("{button:?}")
}

/// A window of this process as a snapshot holds its title. A browser's own
/// window keeps its title, which is the brand and the profile's name and
/// not page text. Any other window (an engine's, a dialog's, a popup's)
/// may show a page's title or address, so only the title's length is kept:
/// no text of it is held, whatever it says.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn window_title(
    raw: &str,
    browser_window: bool,
) -> osmena_core::diagnostics::WindowTitle {
    use osmena_core::diagnostics::WindowTitle;
    if browser_window {
        WindowTitle::Shown(raw.to_string())
    } else {
        WindowTitle::Length(raw.chars().count())
    }
}

/// The mouse buttons the system reports down right now, whatever the
/// event stream says. `None` where the system is not asked.
pub(crate) fn buttons_down() -> Option<Vec<MouseButton>> {
    pressed_mask().map(buttons_from_mask)
}

/// Where the system says the pointer is, in screen points from the
/// bottom left of the main screen. Callable from any thread.
#[cfg(target_os = "macos")]
pub(crate) fn pointer() -> Option<(f64, f64)> {
    use objc2::{class, msg_send};
    use objc2_foundation::NSPoint;
    // SAFETY: a class method with no arguments returning NSPoint.
    let point: NSPoint = unsafe { msg_send![class!(NSEvent), mouseLocation] };
    Some((point.x, point.y))
}

/// Elsewhere the system is not asked where the pointer is.
#[cfg(not(target_os = "macos"))]
pub(crate) fn pointer() -> Option<(f64, f64)> {
    None
}

/// The number of the topmost window at `point` (screen points), of any
/// application; `None` over the bare desktop or where it is not asked.
/// Callable from any thread.
#[cfg(target_os = "macos")]
pub(crate) fn window_under(point: (f64, f64)) -> Option<isize> {
    use objc2::{class, msg_send};
    use objc2_foundation::NSPoint;
    let point = NSPoint::new(point.0, point.1);
    // SAFETY: a class method taking NSPoint and NSInteger, returning
    // NSInteger; 0 for "below no window" asks for the topmost.
    let number: isize = unsafe {
        msg_send![
            class!(NSWindow),
            windowNumberAtPoint: point,
            belowWindowWithWindowNumber: 0isize
        ]
    };
    (number != 0).then_some(number)
}

/// Elsewhere the system is not asked which window is under a point.
#[cfg(not(target_os = "macos"))]
pub(crate) fn window_under(_point: (f64, f64)) -> Option<isize> {
    None
}

/// The system's number for `window`. Main thread only.
#[cfg(target_os = "macos")]
pub(crate) fn window_number(window: &winit::window::Window) -> Option<isize> {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = window.window_handle().ok()?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return None;
    };
    // SAFETY: plain getters on the window's live content view and its
    // window, on the main thread; the window is nil-checked.
    unsafe {
        let view: &AnyObject = handle.ns_view.cast::<AnyObject>().as_ref();
        let ns_window: *mut AnyObject = msg_send![view, window];
        let ns_window = ns_window.as_ref()?;
        let number: isize = msg_send![ns_window, windowNumber];
        Some(number)
    }
}

/// Elsewhere the system's window numbers are not asked for.
#[cfg(not(target_os = "macos"))]
pub(crate) fn window_number(_window: &winit::window::Window) -> Option<isize> {
    None
}

/// Every window of this process as the system lists it, with the one
/// that is topmost under `under` (screen points) marked, and the browser
/// windows among them named: `browser`
/// pairs a system window number ([`window_number`]) with the window's
/// id in its profile's model. Main thread only: it reads `NSApp` and its
/// windows. Empty where the system is not asked.
#[cfg(target_os = "macos")]
pub(crate) fn listed(
    under: Option<(f64, f64)>,
    browser: &[(isize, WindowId)],
) -> Vec<SystemWindow> {
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    use objc2_foundation::NSRect;

    /// The text of an `NSString`; empty for nil.
    ///
    /// SAFETY: `string` is nil or a live `NSString`.
    unsafe fn text(string: *mut AnyObject) -> String {
        let Some(string) = (unsafe { string.as_ref() }) else {
            return String::new();
        };
        let utf8: *const std::ffi::c_char = unsafe { msg_send![string, UTF8String] };
        if utf8.is_null() {
            return String::new();
        }
        unsafe { std::ffi::CStr::from_ptr(utf8) }
            .to_string_lossy()
            .into_owned()
    }

    let topmost = under.and_then(window_under);
    let mut list = Vec::new();
    // SAFETY: getters on the shared application and its windows, on the
    // main thread; every object is nil-checked before it is used.
    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let Some(app) = app.as_ref() else {
            return list;
        };
        let modal: *mut AnyObject = msg_send![app, modalWindow];
        let all: *mut AnyObject = msg_send![app, windows];
        let Some(all) = all.as_ref() else {
            return list;
        };
        let count: usize = msg_send![all, count];
        for index in 0..count {
            let window: *mut AnyObject = msg_send![all, objectAtIndex: index];
            let Some(window_ref) = window.as_ref() else {
                continue;
            };
            let class_name: *mut AnyObject = msg_send![window_ref, className];
            let title: *mut AnyObject = msg_send![window_ref, title];
            let frame: NSRect = msg_send![window_ref, frame];
            let visible: bool = msg_send![window_ref, isVisible];
            let alpha: f64 = msg_send![window_ref, alphaValue];
            let level: isize = msg_send![window_ref, level];
            let ignores_pointer: bool = msg_send![window_ref, ignoresMouseEvents];
            let key: bool = msg_send![window_ref, isKeyWindow];
            let sheet: *mut AnyObject = msg_send![window_ref, attachedSheet];
            let number: isize = msg_send![window_ref, windowNumber];
            let browser_window = browser
                .iter()
                .find(|(n, _)| *n == number)
                .map(|(_, id)| *id);
            list.push(SystemWindow {
                class: text(class_name),
                title: window_title(&text(title), browser_window.is_some()),
                frame: [
                    frame.origin.x,
                    frame.origin.y,
                    frame.size.width,
                    frame.size.height,
                ],
                visible,
                alpha,
                level: level as i64,
                ignores_pointer,
                key,
                has_sheet: !sheet.is_null(),
                modal: !modal.is_null() && std::ptr::eq(modal, window),
                under_pointer: topmost == Some(number),
                browser_window,
            });
        }
    }
    list
}

/// Elsewhere the system lists no windows.
#[cfg(not(target_os = "macos"))]
pub(crate) fn listed(
    _under: Option<(f64, f64)>,
    _browser: &[(isize, WindowId)],
) -> Vec<SystemWindow> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "Analysis of sampling browser (pid 64021) every 1 millisecond
Process:         browser [64021]
Report Version:  7

Call graph:
    879 Thread_1   DispatchQueue_1: com.apple.main-thread  (serial)
      879 start  (in dyld) + 6076  [0x187526b98]
        879 run_app  (in browser) + 96  [0x100002000]
    879 Thread_2: worker
      879 worker_loop  (in browser) + 12  [0x100003000]

Total number in stack (recursive counted multiple, when >=5):
";

    #[test]
    fn the_main_threads_stack_is_cut_out_of_a_sample() {
        let part = main_thread_part(SAMPLE).expect("the main thread's stack");
        assert!(
            part.starts_with("879 Thread_1   DispatchQueue_1: com.apple.main-thread  (serial)"),
            "{part}"
        );
        assert!(
            part.contains("  879 run_app  (in browser) + 96  [0x100002000]"),
            "{part}"
        );
        assert!(!part.contains("Thread_2"), "{part}");
        assert!(!part.contains("worker_loop"), "{part}");
        assert!(!part.contains("Total number"), "{part}");
    }

    #[test]
    fn a_sample_with_no_call_graph_gives_nothing() {
        assert_eq!(main_thread_part("sample: no such process"), None);
    }

    #[test]
    fn a_long_stack_is_cut_at_the_limit() {
        let mut sample = String::from(
            "Call graph:\n    879 Thread_1   DispatchQueue_1: com.apple.main-thread  (serial)\n",
        );
        for i in 0..500 {
            sample.push_str(&format!("      1 frame_{i}  (in browser) + 1\n"));
        }
        sample.push('\n');
        let part = main_thread_part(&sample).expect("the main thread's stack");
        let lines: Vec<&str> = part.lines().collect();
        assert_eq!(lines.len(), SAMPLE_LINES + 1);
        assert_eq!(lines.last(), Some(&"…"));
    }

    #[test]
    fn the_systems_reports_are_listed_by_name_kind_and_time() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str| std::fs::write(dir.path().join(name), "x").unwrap();
        write("Browser-2026-12-02-154011.ips");
        write("Browser_2026-12-02-154000_host.hang");
        write("Other-2026-12-02-154011.ips");
        write("Browser-notes.txt");
        let missing = dir.path().join("no-such-directory");
        let dirs = [dir.path().to_path_buf(), missing];

        let mut found: Vec<String> = reports_in(&dirs, "Browser", 0)
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        found.sort();
        assert_eq!(
            found,
            [
                "Browser-2026-12-02-154011.ips",
                "Browser_2026-12-02-154000_host.hang"
            ]
        );

        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        assert!(reports_in(&dirs, "Browser", now + 3600).is_empty());
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "runs the system's sample tool on this process: macOS, by hand"]
    fn this_process_can_be_sampled() {
        let dir = tempfile::tempdir().unwrap();
        let into = dir.path().join("sample.txt");
        let main = sample(std::process::id(), 1, &into);
        assert!(into.exists(), "sample wrote its file");
        // The test harness's main thread is waiting for this test.
        let main = main.expect("the main thread's part");
        assert!(main.contains("com.apple.main-thread"), "{main}");
    }

    /// The system's buttons and a capture's are one spelling: both are
    /// named by `button_name`, and the mask's five are its first five.
    #[test]
    fn the_system_and_the_capture_spell_a_button_alike() {
        let buttons = [
            MouseButton::Left,
            MouseButton::Right,
            MouseButton::Middle,
            MouseButton::Back,
            MouseButton::Forward,
            MouseButton::Other(7),
        ];
        for button in buttons {
            assert_eq!(button_name(button), format!("{button:?}"));
        }
        let from_mask: Vec<String> = buttons_from_mask(0b11111)
            .into_iter()
            .map(button_name)
            .collect();
        assert_eq!(from_mask, ["Left", "Right", "Middle", "Back", "Forward"]);
    }

    #[test]
    fn a_button_mask_names_its_buttons() {
        assert!(buttons_from_mask(0).is_empty());
        assert_eq!(buttons_from_mask(0b1), vec![MouseButton::Left]);
        assert_eq!(
            buttons_from_mask(0b110),
            vec![MouseButton::Right, MouseButton::Middle]
        );
        assert_eq!(
            buttons_from_mask(0b11000),
            vec![MouseButton::Back, MouseButton::Forward]
        );
        // A bit past the fifth is the button of that number, as the
        // capture names it.
        assert_eq!(buttons_from_mask(1 << 7), vec![MouseButton::Other(7)]);
        assert_eq!(
            buttons_from_mask(0b1 | (1 << 5)),
            vec![MouseButton::Left, MouseButton::Other(5)]
        );
    }

    /// The name winit gives each button number on macOS (its
    /// `mouse_button` in `platform_impl/macos/view.rs`, winit 0.30.13):
    /// 0 Left, 1 Right, 2 Middle, 3 Back, 4 Forward, and `Other(n)` for
    /// every other number. Each bit of the system's mask is one number.
    #[test]
    fn every_bit_of_the_mask_names_its_button_as_winit_does() {
        let winit_name = |number: usize| match number {
            0 => MouseButton::Left,
            1 => MouseButton::Right,
            2 => MouseButton::Middle,
            3 => MouseButton::Back,
            4 => MouseButton::Forward,
            n => MouseButton::Other(n as u16),
        };
        for number in 0..32 {
            let from_mask = buttons_from_mask(1 << number);
            assert_eq!(from_mask, vec![winit_name(number)], "button {number}");
            assert_eq!(
                button_name(from_mask[0]),
                format!("{:?}", winit_name(number))
            );
        }
    }

    /// A browser window's title is shown; any other window's title is held
    /// by its length alone, and no text of it reaches the snapshot.
    #[test]
    fn a_browser_windows_title_is_shown_and_any_other_windows_title_is_only_counted() {
        use osmena_core::diagnostics::WindowTitle;
        assert_eq!(
            window_title("Brand - Work", true),
            WindowTitle::Shown("Brand - Work".to_string())
        );
        let raw = "Results for https://example.com/search?token=abc123#top";
        let other = window_title(raw, false);
        assert_eq!(other, WindowTitle::Length(raw.chars().count()));
        let text = other.describe();
        assert_eq!(text, format!("title: {} characters", raw.chars().count()));
        assert!(!text.contains("token"), "{text}");
        assert!(!text.contains("example"), "{text}");
    }

    /// The two class-method probes answer on a Mac with nobody at the
    /// keyboard (they ask no permission and need no window).
    #[cfg(target_os = "macos")]
    #[test]
    fn the_system_says_which_buttons_are_down_and_where_the_pointer_is() {
        assert!(buttons_down().is_some());
        assert!(pointer().is_some());
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn nothing_is_asked_of_other_systems() {
        assert_eq!(buttons_down(), None);
        assert_eq!(pointer(), None);
        assert_eq!(window_under((0.0, 0.0)), None);
        assert!(listed(None, &[]).is_empty());
    }
}
