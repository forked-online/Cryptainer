//! What happens to a job when the window is gone.
//!
//! Desktop: closing the window hides it until the job ends, then the app says how
//! it went and quits. Android: a service with a live notification keeps it running.

use crate::jobs::{State, Status};
use tauri::AppHandle;

fn stopped(kind: &str) -> &'static str {
    match kind {
        "copies" => "Stopped. Copies already finished were kept.",
        "import" => "Stopped. Containers already imported were kept.",
        _ => "Stopped. Nothing was changed.",
    }
}

/// Items in a finished batch: how many, and how many of them went wrong.
fn tally(s: &Status) -> (usize, usize) {
    let list = |name: &str| {
        s.result
            .as_ref()
            .and_then(|r| r[name].as_array())
            .map_or(&[][..], |a| a)
    };
    let copies = list("copies");
    match s.kind {
        "copies" => (copies.len(), copies.iter().filter(|c| !c["error"].is_null()).count()),
        "import" => (list("imported").len() + list("failed").len(), list("failed").len()),
        "check" => (1, list("damaged").len()),
        _ => (1, 0),
    }
}

/// Something the user must see before they delete anything.
#[cfg(any(desktop, test))]
fn needs_attention(s: &Status) -> bool {
    s.state == State::Failed || tally(s).1 > 0
}

/// The one line shown outside the window.
pub fn outcome(s: &Status) -> String {
    let (all, bad) = tally(s);
    let good = all.saturating_sub(bad);
    let reason = s
        .error
        .as_ref()
        .and_then(|e| e["message"].as_str())
        .unwrap_or("Something went wrong.");
    let vague = s
        .error
        .as_ref()
        .is_some_and(|e| e["code"] == "io" || e["code"] == "invalid");
    match (s.state, s.kind) {
        (State::Stopped, kind) => stopped(kind).into(),
        // It can show on a lock screen, and these reasons can quote a file name.
        (State::Failed, "edit" | "copies" | "check") if vague => "It didn't finish. Open Cryptainer to see why.".into(),
        (State::Failed, _) => reason.into(),
        (_, "create") => "Locked and checked.".into(),
        (_, "edit") => "Changes saved and checked.".into(),
        (_, "export") => "Exported.".into(),
        (_, "import") if bad > 0 => format!("{good} of {all} imported. Open Cryptainer to see what failed."),
        (_, "copies") if bad > 0 => format!("{good} of {all} copies saved. Open Cryptainer to see what failed."),
        (_, "check") if bad == 1 => "1 damaged file found.".into(),
        (_, "check") if bad > 0 => format!("{bad} damaged files found."),
        (_, "import") => "Imported.".into(),
        (_, "copies") => "Copies saved.".into(),
        _ => "Checked.".into(),
    }
}

#[cfg(desktop)]
mod imp {
    use super::*;
    use crate::App;
    use std::sync::atomic::Ordering::SeqCst;
    use tauri::Manager;
    use tauri_plugin_notification::NotificationExt;

    pub fn started(_: &AppHandle, _: &Status) {}

    pub fn progress(app: &AppHandle, s: &Status) {
        #[cfg(not(target_os = "linux"))]
        if let Some(tray) = app.tray_by_id("job") {
            let percent = s.progress.done.saturating_mul(100).checked_div(s.progress.total);
            let text = percent.map_or(s.name.clone(), |p| format!("{}: {p}%", s.name));
            if let Err(e) = tray.set_tooltip(Some(text)) {
                eprintln!("could not update the tray icon: {e}");
            }
        }
        #[cfg(target_os = "linux")]
        let _ = (app, s);
    }

    pub fn finished(app: &AppHandle, s: &Status) {
        let hidden = app.state::<App>().hidden.load(SeqCst);
        let focused = app
            .get_webview_window("main")
            .and_then(|w| w.is_focused().ok())
            .unwrap_or(false);
        if !focused {
            if let Err(e) = app.notification().builder().title(&s.name).body(outcome(s)).show() {
                eprintln!("could not show a notification: {e}");
            }
        }
        if hidden && needs_attention(s) {
            // A notification is easy to miss, and the details are gone once the app exits.
            show(app);
        } else if hidden {
            // The user already closed the window. Give the notification time to leave.
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                if app.state::<App>().hidden.load(SeqCst) && !app.state::<App>().jobs.active() {
                    app.exit(0);
                }
            });
        }
    }

    /// Hide instead of closing while a job runs. Returns whether it did.
    pub fn hide(app: &AppHandle) -> bool {
        let state = app.state::<App>();
        if !state.jobs.active() {
            return false;
        }
        let hidden = app.get_webview_window("main").is_some_and(|w| w.hide().is_ok());
        state.hidden.store(hidden, SeqCst);
        #[cfg(not(target_os = "linux"))]
        if hidden {
            tray(app);
        }
        true
    }

    pub fn show(app: &AppHandle) {
        app.state::<App>().hidden.store(false, SeqCst);
        #[cfg(not(target_os = "linux"))]
        drop(app.remove_tray_by_id("job"));
        if let Some(w) = app.get_webview_window("main") {
            for result in [w.show(), w.unminimize(), w.set_focus()] {
                if let Err(e) = result {
                    eprintln!("could not show the window: {e}");
                }
            }
        }
    }

    /// Only while hidden. Linux has none: not every desktop shows them.
    #[cfg(not(target_os = "linux"))]
    fn tray(app: &AppHandle) {
        use tauri::menu::{Menu, MenuItem};
        use tauri::tray::{TrayIconBuilder, TrayIconEvent};
        let build = || -> tauri::Result<()> {
            let open = MenuItem::with_id(app, "open", "Open Cryptainer", true, None::<&str>)?;
            let stop = MenuItem::with_id(app, "stop", "Stop", true, None::<&str>)?;
            let mut tray = TrayIconBuilder::with_id("job")
                .menu(&Menu::with_items(app, &[&open, &stop])?)
                .on_menu_event(|app, e| match e.id().as_ref() {
                    "stop" => app.state::<App>().jobs.stop(),
                    _ => show(app),
                })
                .on_tray_icon_event(|tray, e| {
                    if matches!(e, TrayIconEvent::DoubleClick { .. }) {
                        show(tray.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app).map(drop)
        };
        if let Err(e) = build() {
            eprintln!("could not add the tray icon: {e}");
        }
    }
}

#[cfg(target_os = "android")]
mod imp {
    use super::*;

    pub fn started(app: &AppHandle, s: &Status) {
        crate::android::service(app, "start", s, "");
    }

    pub fn progress(app: &AppHandle, s: &Status) {
        crate::android::service(app, "update", s, "");
    }

    pub fn finished(app: &AppHandle, s: &Status) {
        crate::android::service(app, "finish", s, &outcome(s));
    }
}

pub use imp::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_batch_with_failures_is_never_called_a_success() {
        let done = |kind, result| {
            let mut s = Status::sample(kind);
            (s.state, s.result) = (State::Done, Some(result));
            (outcome(&s), needs_attention(&s))
        };
        let copy = |error: Option<&str>| serde_json::json!({ "name": "a", "error": error });
        let (good, bad) = (copy(None), copy(Some("disk")));
        assert_eq!(
            done("copies", serde_json::json!({ "copies": [good] })),
            ("Copies saved.".into(), false)
        );
        assert_eq!(
            done("copies", serde_json::json!({ "copies": [good, bad, bad] })),
            ("1 of 3 copies saved. Open Cryptainer to see what failed.".into(), true)
        );
        assert_eq!(
            done(
                "import",
                serde_json::json!({ "imported": [], "failed": [{ "name": "a" }] })
            ),
            ("0 of 1 imported. Open Cryptainer to see what failed.".into(), true)
        );
        assert_eq!(
            done("check", serde_json::json!({ "damaged": ["a", "b"] })),
            ("2 damaged files found.".into(), true)
        );
        assert!(!done("check", serde_json::json!({ "damaged": [] })).1);
        let mut failed = Status::sample("create");
        failed.state = State::Failed;
        assert!(needs_attention(&failed));
    }

    #[test]
    fn a_notification_never_quotes_a_file_inside_a_container() {
        let failed = |kind, e: cryptainer_core::Error| {
            let mut s = Status::sample(kind);
            (s.state, s.error) = (State::Failed, Some(serde_json::json!(e)));
            outcome(&s)
        };
        let named = || cryptainer_core::Error::invalid("No access to secret.jpg");
        assert_eq!(failed("edit", named()), "It didn't finish. Open Cryptainer to see why.");
        assert_eq!(failed("export", named()), "No access to secret.jpg");
        assert_eq!(
            failed("edit", cryptainer_core::Error::DiskFull),
            "There isn't enough free space."
        );
    }

    #[test]
    fn stopping_part_way_says_what_was_kept() {
        assert_eq!(stopped("create"), "Stopped. Nothing was changed.");
        assert_eq!(stopped("copies"), "Stopped. Copies already finished were kept.");
        assert_eq!(stopped("import"), "Stopped. Containers already imported were kept.");
    }
}
