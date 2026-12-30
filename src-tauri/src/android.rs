//! The Rust side of `Background.kt` and `BridgePlugin.kt`.

use crate::files::Picked;
use crate::jobs::Status;
use crate::{lock_everything, App};
use cryptainer_core::{Error, Result};
use jni::objects::{GlobalRef, JObject, JString};
use jni::{JNIEnv, JavaVM};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::json;
use std::fs::File;
use std::os::fd::FromRawFd;
use std::sync::OnceLock;
use tauri::plugin::{PluginHandle, TauriPlugin};
use tauri::window::Color;
use tauri::{AppHandle, Manager, Wry};

/// `BridgePlugin.kt`: what needs the window.
struct Bridge(PluginHandle<Wry>);

/// `Background.kt`: what a job needs, with or without a window.
static BACKGROUND: OnceLock<(JavaVM, GlobalRef)> = OnceLock::new();
static APP: OnceLock<AppHandle> = OnceLock::new();

pub fn plugin() -> TauriPlugin<Wry> {
    tauri::plugin::Builder::<Wry>::new("bridge")
        .setup(|app, api| {
            APP.get_or_init(|| app.clone());
            app.manage(Bridge(
                api.register_android_plugin("com.cryptainer.app", "BridgePlugin")?,
            ));
            Ok(())
        })
        .build()
}

#[no_mangle]
extern "system" fn Java_com_cryptainer_app_Background_attach(env: JNIEnv, this: JObject) {
    match (env.get_java_vm(), env.new_global_ref(this)) {
        (Ok(vm), Ok(this)) => {
            BACKGROUND.get_or_init(|| (vm, this));
        }
        (Err(e), _) | (_, Err(e)) => eprintln!("could not connect to Android: {e}"),
    }
}

#[no_mangle]
extern "system" fn Java_com_cryptainer_app_Background_tell(mut env: JNIEnv, _: JObject, event: JString) {
    let (Some(app), Ok(event)) = (APP.get(), env.get_string(&event)) else {
        return;
    };
    match String::from(event).as_str() {
        "screenOff" => {
            tauri::async_runtime::spawn(lock_everything(app));
        }
        "stop" => app.state::<App>().jobs.stop(),
        other => eprintln!("unknown event from Android: {other}"),
    }
}

/// Ask `Background.kt`. Works without a window.
fn call<T: DeserializeOwned>(name: &str, args: serde_json::Value) -> Result<T> {
    let failed = |e: jni::errors::Error| Error::invalid(format!("Android didn't answer: {e}"));
    let (vm, this) = BACKGROUND
        .get()
        .ok_or_else(|| Error::invalid("Android isn't ready yet."))?;
    let mut env = vm.attach_current_thread().map_err(failed)?;
    let answer: String = (|| {
        let (name, args) = (env.new_string(name)?, env.new_string(args.to_string())?);
        let signature = "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;";
        let answer = env.call_method(this, "call", signature, &[(&name).into(), (&args).into()]);
        if answer.is_err() && env.exception_check()? {
            env.exception_clear()?;
        }
        let answer = JString::from(answer?.l()?);
        let text = env.get_string(&answer)?.into();
        Ok(text)
    })()
    .map_err(failed)?;
    #[derive(Deserialize)]
    struct Refusal {
        error: String,
    }
    if let Ok(Refusal { error }) = serde_json::from_str(&answer) {
        return Err(Error::invalid(error));
    }
    serde_json::from_str(&answer).map_err(|e| Error::invalid(format!("Android gave an unexpected answer: {e}")))
}

/// Ask `BridgePlugin.kt`. Blocks until Android answers, so never call it on the main thread.
fn call_window<T: DeserializeOwned>(app: &AppHandle, name: &str, args: serde_json::Value) -> Result<T> {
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

pub fn describe(uris: Vec<String>) -> Result<(Vec<Picked>, Vec<String>)> {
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
    let infos: Infos = call("describe", json!({ "uris": uris }))?;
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

pub fn open(uri: &str, mode: &str) -> Result<File> {
    let opened: Opened = call("open", json!({ "uri": uri, "mode": mode }))?;
    owned(opened.fd)
}

pub fn create_in(tree: &str, name: &str, mime: &str) -> Result<(File, String)> {
    let opened: Opened = call("createInFolder", json!({ "tree": tree, "name": name, "mime": mime }))?;
    Ok((owned(opened.fd)?, opened.uri.unwrap_or_default()))
}

pub fn remove(uri: &str) {
    if let Err(e) = call::<serde_json::Value>("remove", json!({ "uri": uri })) {
        eprintln!("could not remove a partial file: {e}");
    }
}

pub async fn pick_folder(app: &AppHandle) -> Result<Option<String>> {
    #[derive(Deserialize)]
    struct Folder {
        uri: Option<String>,
    }
    let app = app.clone();
    let folder: Folder = tauri::async_runtime::spawn_blocking(move || call_window(&app, "pickFolder", json!({})))
        .await
        .map_err(|_| Error::invalid("The folder dialog closed unexpectedly."))??;
    Ok(folder.uri)
}

pub fn secure(app: &AppHandle, on: bool) -> bool {
    let app = app.clone();
    std::thread::spawn(move || {
        if let Err(e) = call_window::<serde_json::Value>(&app, "secure", json!({ "on": on })) {
            eprintln!("could not change screenshot protection: {e}");
        }
    });
    true
}

pub fn set_background(app: &AppHandle, Color(r, g, b, _): Color) {
    let app = app.clone();
    std::thread::spawn(move || {
        let color = format!("#{r:02x}{g:02x}{b:02x}");
        if let Err(e) = call_window::<serde_json::Value>(&app, "background", json!({ "color": color })) {
            eprintln!("could not change the background: {e}");
        }
    });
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

/// Start, update or finish the notification.
pub fn service(app: &AppHandle, action: &str, s: &Status, text: &str) {
    if action == "start" {
        let app = app.clone();
        std::thread::spawn(move || {
            if let Err(e) = call_window::<serde_json::Value>(&app, "askToNotify", json!({})) {
                eprintln!("could not ask to show notifications: {e}");
            }
        });
    }
    let percent = s
        .progress
        .done
        .saturating_mul(100)
        .checked_div(s.progress.total)
        .map_or(-1, |p| p.min(100) as i64);
    let text = if text.is_empty() { left(s) } else { text.to_owned() };
    let args = json!({ "action": action, "title": s.name, "text": text, "percent": percent });
    // Without it the job still runs while the app is open.
    if let Err(e) = call::<serde_json::Value>("service", args) {
        eprintln!("could not update the notification: {e}");
    }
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
