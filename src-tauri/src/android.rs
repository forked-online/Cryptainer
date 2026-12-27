//! The Rust side of `BridgePlugin.kt`.

use crate::files::Picked;
use crate::jobs::Status;
use crate::{lock_everything, App};
use cryptainer_core::{Error, Result};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::json;
use std::fs::File;
use std::os::fd::FromRawFd;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::plugin::{PluginHandle, TauriPlugin};
use tauri::{AppHandle, Manager, Wry};

struct Bridge(PluginHandle<Wry>);

pub fn plugin() -> TauriPlugin<Wry> {
    tauri::plugin::Builder::<Wry>::new("bridge")
        .setup(|app, api| {
            app.manage(Bridge(
                api.register_android_plugin("com.cryptainer.app", "BridgePlugin")?,
            ));
            let handle = app.clone();
            let channel = Channel::<serde_json::Value>::new(move |body| {
                if let InvokeResponseBody::Json(text) = body {
                    on_event(&handle, &text);
                }
                Ok(())
            });
            let app = app.clone();
            std::thread::spawn(move || {
                if let Err(e) = call::<serde_json::Value>(&app, "watch", json!({ "channel": channel })) {
                    eprintln!("could not watch the screen: {e}");
                }
            });
            Ok(())
        })
        .build()
}

fn on_event(app: &AppHandle, text: &str) {
    if text.contains("screenOff") {
        let app = app.clone();
        tauri::async_runtime::spawn(async move { lock_everything(&app).await });
    } else if text.contains("stop") {
        app.state::<App>().jobs.stop();
    }
}

/// Blocks until Android answers, so never call it on the main thread.
fn call<T: DeserializeOwned>(app: &AppHandle, name: &str, args: serde_json::Value) -> Result<T> {
    app.state::<Bridge>()
        .0
        .run_mobile_plugin(name, args)
        .map_err(|e| Error::invalid(e.to_string()))
}

/// Android has already handed this descriptor over; closing it is now our job.
fn owned(fd: i32) -> Result<File> {
    if fd < 0 {
        return Err(Error::invalid("The file can't be opened."));
    }
    // SAFETY: `detachFd` gave up ownership of a valid, open descriptor.
    Ok(unsafe { File::from_raw_fd(fd) })
}

pub fn describe(app: &AppHandle, uris: Vec<String>) -> Result<(Vec<Picked>, Vec<String>)> {
    #[derive(Deserialize)]
    struct Info {
        uri: String,
        name: Option<String>,
        size: Option<u64>,
        error: Option<String>,
    }
    #[derive(Deserialize)]
    struct Infos {
        files: Vec<Info>,
    }
    let infos: Infos = call(app, "describe", json!({ "uris": uris }))?;
    let (mut files, mut refused) = (Vec::new(), Vec::new());
    for i in infos.files {
        let name = i.name.unwrap_or_else(|| "file".into());
        if i.error.is_some() {
            refused.push(name);
        } else {
            // Some providers report 0 when they mean "unknown".
            files.push(Picked {
                path: i.uri,
                name,
                size: i.size.filter(|s| *s > 0),
            });
        }
    }
    Ok((files, refused))
}

#[derive(Deserialize)]
struct Opened {
    fd: i32,
    uri: Option<String>,
}

pub fn open(app: &AppHandle, uri: &str, mode: &str) -> Result<File> {
    let opened: Opened = call(app, "open", json!({ "uri": uri, "mode": mode }))?;
    owned(opened.fd)
}

pub fn create_in(app: &AppHandle, tree: &str, name: &str, mime: &str) -> Result<(File, String)> {
    let opened: Opened = call(
        app,
        "createInFolder",
        json!({ "tree": tree, "name": name, "mime": mime }),
    )?;
    Ok((owned(opened.fd)?, opened.uri.unwrap_or_default()))
}

pub fn remove(app: &AppHandle, uri: &str) {
    if let Err(e) = call::<serde_json::Value>(app, "remove", json!({ "uri": uri })) {
        eprintln!("could not remove a partial file: {e}");
    }
}

pub async fn pick_folder(app: &AppHandle) -> Result<Option<String>> {
    #[derive(Deserialize)]
    struct Folder {
        uri: Option<String>,
    }
    let app = app.clone();
    let folder: Folder = tauri::async_runtime::spawn_blocking(move || call(&app, "pickFolder", json!({})))
        .await
        .map_err(|_| Error::invalid("The folder dialog closed unexpectedly."))??;
    Ok(folder.uri)
}

pub fn secure(app: &AppHandle, on: bool) -> bool {
    let app = app.clone();
    std::thread::spawn(move || {
        if let Err(e) = call::<serde_json::Value>(&app, "secure", json!({ "on": on })) {
            eprintln!("could not change screenshot protection: {e}");
        }
    });
    true
}

fn left(s: &Status) -> String {
    let Some(seconds) = s.remaining else {
        return "Working…".into();
    };
    let minutes = (seconds / 60.0).ceil();
    if seconds < 60.0 {
        "Less than a minute left".into()
    } else {
        format!("About {minutes} min left")
    }
}

/// Start, update or finish the notification. Off this thread: it waits for Android.
pub fn service(app: &AppHandle, action: &'static str, s: &Status, text: &str) {
    let percent = s
        .progress
        .done
        .saturating_mul(100)
        .checked_div(s.progress.total)
        .map_or(-1, |p| p.min(100) as i64);
    let text = if text.is_empty() { left(s) } else { text.to_owned() };
    let args = json!({ "action": action, "title": s.name, "text": text, "percent": percent });
    let app = app.clone();
    std::thread::spawn(move || {
        if let Err(e) = call::<serde_json::Value>(&app, "service", args) {
            eprintln!("could not update the notification: {e}");
        }
    });
}

/// The user came back after closing the app while a job was running.
pub fn reopen(app: &AppHandle, activity: i32) {
    let Some(config) = app.config().app.windows.first().cloned() else {
        return;
    };
    let result = tauri::WebviewWindowBuilder::from_config(app, &config).and_then(|b| b.activity_id(activity).build());
    if let Err(e) = result {
        eprintln!("could not reopen the window: {e}");
    }
}
