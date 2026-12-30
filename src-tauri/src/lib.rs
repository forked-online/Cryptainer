//! The app around the core: windows, jobs, media and platform differences.

#[cfg(target_os = "android")]
mod android;
mod background;
#[cfg(test)]
mod contract;
mod files;
mod jobs;
mod media;
mod mime;

use cryptainer_core::vault::{Password, Saved};
use cryptainer_core::{AuditEvent, ContainerMeta, Error, FileEntry, Interrupted, KdfParams, Result, Vault};
use jobs::{Jobs, Spec, Status};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};
use tauri_plugin_dialog::{DialogExt, FilePath};

pub struct App {
    /// The vault, or why it could not be opened.
    vault: std::result::Result<Arc<Vault>, String>,
    media_base: String,
    pub jobs: Jobs,
    /// The window was closed while a job runs.
    pub hidden: AtomicBool,
    idle: Idle,
}

pub fn vault(app: &AppHandle) -> Result<Arc<Vault>> {
    app.state::<App>().vault.clone().map_err(Error::invalid)
}

/// Locks everything after a time without use. Lives here rather than in the
/// page, which the system can freeze.
#[derive(Default)]
struct Idle {
    after_ms: AtomicU64, // 0 = never
    last_ms: AtomicU64,
}

/// The wall clock keeps counting while the computer sleeps.
fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

impl Idle {
    fn touch(&self) {
        self.last_ms.store(now_ms(), SeqCst);
    }

    fn expired(&self, now: u64) -> bool {
        let (after, last) = (self.after_ms.load(SeqCst), self.last_ms.load(SeqCst));
        after > 0 && now.saturating_sub(last) >= after
    }
}

pub async fn lock_everything(app: &AppHandle) {
    if let Ok(vault) = vault(app) {
        vault.lock_all().await;
    }
    if let Err(e) = app.emit("locked", ()) {
        eprintln!("could not report locking: {e}");
    }
}

async fn watch_idle(app: AppHandle) {
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let idle = &app.state::<App>().idle;
        if idle.expired(now_ms()) {
            idle.touch();
            lock_everything(&app).await;
        }
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct About {
    platform: &'static str,
    version: String,
    media_base: String,
    problem: Option<String>,
    interrupted: Vec<Interrupted>,
}

/// Everything the page needs to start.
#[tauri::command]
async fn start(app: AppHandle, state: State<'_, App>) -> Result<About> {
    let interrupted = match &state.vault {
        // A job of this run is not an interrupted one.
        Ok(v) if !state.jobs.active() => v.take_interrupted().await?,
        _ => Vec::new(),
    };
    Ok(About {
        platform: std::env::consts::OS,
        version: app.package_info().version.to_string(),
        media_base: state.media_base.clone(),
        problem: state.vault.as_ref().err().cloned(),
        interrupted,
    })
}

#[tauri::command]
async fn list_containers(app: AppHandle) -> Result<Vec<ContainerMeta>> {
    vault(&app)?.list().await
}

#[tauri::command]
async fn list_audit_events(app: AppHandle, limit: u32) -> Result<Vec<AuditEvent>> {
    vault(&app)?.events(limit).await
}

#[tauri::command]
async fn estimate(app: AppHandle, bytes: u64, kdf: KdfParams) -> Result<f64> {
    vault(&app)?.estimate(bytes, kdf).await
}

#[tauri::command]
async fn unlock_container(app: AppHandle, id: String, password: String) -> Result<Saved> {
    let password: Password = password.into();
    app.state::<App>().idle.touch();
    vault(&app)?.unlock(&id, password, Arc::default()).await
}

#[tauri::command]
async fn list_files(app: AppHandle, id: String) -> Result<Vec<FileEntry>> {
    vault(&app)?.files(&id)
}

#[tauri::command]
async fn lock_container(app: AppHandle, id: String) -> Result<()> {
    vault(&app)?.lock(&id).await;
    Ok(())
}

/// Largest piece the page can ask for at once.
const MAX_READ: usize = 8 * 1024 * 1024;

#[tauri::command]
async fn read_file(app: AppHandle, id: String, file: String, at: u64, len: usize) -> Result<Response> {
    let data = vault(&app)?.read(&id, &file, at, len.min(MAX_READ)).await?;
    Ok(Response::new(data.to_vec()))
}

#[tauri::command]
async fn delete_container(app: AppHandle, id: String) -> Result<()> {
    vault(&app)?.delete(&id).await
}

#[tauri::command]
async fn set_tags(app: AppHandle, id: String, tags: Option<String>) -> Result<()> {
    vault(&app)?.set_tags(&id, tags).await
}

#[derive(serde::Serialize)]
struct Chosen {
    files: Vec<files::Picked>,
    refused: Vec<String>,
}

#[tauri::command]
async fn describe_files(paths: Vec<String>) -> Result<Chosen> {
    let (files, refused) = files::describe(paths)?;
    Ok(Chosen { files, refused })
}

/// Run a system dialog, which calls back when the user is done.
async fn ask<T: Send + 'static>(show: impl FnOnce(std::sync::mpsc::Sender<T>)) -> Result<T> {
    let (done, answer) = std::sync::mpsc::channel();
    show(done);
    tauri::async_runtime::spawn_blocking(move || answer.recv())
        .await
        .ok()
        .and_then(|r| r.ok())
        .ok_or_else(|| Error::invalid("The file dialog closed unexpectedly."))
}

/// A dropped receiver only means the page went away.
fn answer<T>(done: &std::sync::mpsc::Sender<T>, value: T) {
    let _ = done.send(value);
}

#[tauri::command]
async fn pick_files(app: AppHandle, containers: bool) -> Result<Chosen> {
    let mut dialog = app.dialog().file();
    // Android can't filter by an extension it doesn't know.
    if containers && cfg!(desktop) {
        dialog = dialog.add_filter("Cryptainer container", &["ctnr"]);
    }
    let picked = ask(|done| dialog.pick_files(move |f| answer(&done, f))).await?;
    let paths = picked.unwrap_or_default().iter().map(FilePath::to_string).collect();
    describe_files(paths).await
}

#[tauri::command]
async fn pick_folder(app: AppHandle) -> Result<Option<String>> {
    #[cfg(target_os = "android")]
    return android::pick_folder(&app).await;
    #[cfg(not(target_os = "android"))]
    Ok(ask(|done| app.dialog().file().pick_folder(move |f| answer(&done, f)))
        .await?
        .map(|f| f.to_string()))
}

#[tauri::command]
async fn pick_export(app: AppHandle, name: String) -> Result<Option<String>> {
    let name = format!("{}.ctnr", cryptainer_core::names::file_name(&name));
    let dialog = app
        .dialog()
        .file()
        .set_file_name(name)
        .add_filter("Cryptainer container", &["ctnr"]);
    Ok(ask(|done| dialog.save_file(move |f| answer(&done, f)))
        .await?
        .map(|f| f.to_string()))
}

#[tauri::command]
async fn start_job(app: AppHandle, spec: Spec) -> Result<Status> {
    jobs::start(app, spec).await
}

#[tauri::command]
fn job_status(state: State<App>) -> Option<Status> {
    state.jobs.status()
}

#[tauri::command]
fn stop_job(state: State<App>) {
    state.jobs.stop();
}

#[tauri::command]
fn dismiss_job(state: State<App>) {
    state.jobs.dismiss();
}

#[tauri::command]
fn touch(state: State<App>) {
    state.idle.touch();
}

#[tauri::command]
fn set_auto_lock(state: State<App>, ms: Option<u64>) {
    state.idle.touch();
    state.idle.after_ms.store(ms.unwrap_or(0), SeqCst);
}

/// Returns whether this system can do it.
#[tauri::command]
fn hide_from_screenshots(app: AppHandle, on: bool) -> bool {
    #[cfg(target_os = "android")]
    return android::secure(&app, on);
    #[cfg(target_os = "windows")]
    return app
        .get_webview_window("main")
        .is_some_and(|w| w.set_content_protected(on).is_ok());
    #[cfg(not(any(target_os = "android", target_os = "windows")))]
    {
        let _ = (app, on);
        false
    }
}

/// The colour around the page: behind the keyboard, while resizing, under the status bar.
/// Until the page reports it, that is the splash's.
#[tauri::command]
fn set_background(app: AppHandle, color: tauri::window::Color) -> Result<()> {
    #[cfg(target_os = "android")]
    android::set_background(&app, color);
    #[cfg(desktop)]
    if let Some(window) = app.get_webview_window("main") {
        window
            .set_background_color(Some(color))
            .map_err(|e| Error::invalid(e.to_string()))?;
    }
    Ok(())
}

fn open_app(app: &AppHandle) -> App {
    let opened = app.path().app_data_dir().map_err(|e| e.to_string()).and_then(|dir| {
        tauri::async_runtime::block_on(Vault::open(&dir))
            .map(Arc::new)
            .map_err(|e| e.to_string())
    });
    #[cfg(target_os = "linux")]
    let media_base = match opened.clone().map(media::server::start) {
        Ok(Ok(port)) => format!("http://127.0.0.1:{port}/"),
        // Previews of photos and videos will say they can't be shown.
        Ok(Err(e)) => {
            eprintln!("could not start media playback: {e}");
            String::new()
        }
        Err(_) => String::new(),
    };
    #[cfg(any(target_os = "windows", target_os = "android"))]
    let media_base = "http://media.localhost/".into();
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    let media_base = "media://localhost/".into();
    App {
        vault: opened,
        media_base,
        jobs: Jobs::default(),
        hidden: AtomicBool::new(false),
        idle: Idle::default(),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut builder = tauri::Builder::default();
    #[cfg(desktop)]
    {
        // Must be first: a second copy hands over to this one and quits.
        builder = builder
            .plugin(tauri_plugin_single_instance::init(|app, _, _| background::show(app)))
            .plugin(tauri_plugin_notification::init());
    }
    #[cfg(target_os = "android")]
    {
        builder = builder.plugin(android::plugin());
    }
    #[cfg(not(target_os = "linux"))]
    {
        builder = builder.register_asynchronous_uri_scheme_protocol("media", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            tauri::async_runtime::spawn_blocking(move || {
                let range = request.headers().get("range").and_then(|r| r.to_str().ok());
                match vault(&app) {
                    Ok(v) => responder.respond(media::respond(&v, request.uri().path(), range)),
                    Err(_) => responder.respond(tauri::http::Response::new(Vec::<u8>::new())),
                }
            });
        });
    }
    let app = builder
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            app.manage(open_app(app.handle()));
            tauri::async_runtime::spawn(watch_idle(app.handle().clone()));
            Ok(())
        })
        .on_window_event(|_window, _event| {
            #[cfg(desktop)]
            if let tauri::WindowEvent::CloseRequested { api, .. } = _event {
                if background::hide(_window.app_handle()) {
                    api.prevent_close();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            start,
            list_containers,
            list_audit_events,
            estimate,
            unlock_container,
            list_files,
            lock_container,
            read_file,
            delete_container,
            set_tags,
            describe_files,
            pick_files,
            pick_folder,
            pick_export,
            start_job,
            job_status,
            stop_job,
            dismiss_job,
            touch,
            set_auto_lock,
            hide_from_screenshots,
            set_background,
        ])
        .build(tauri::generate_context!());
    match app {
        Ok(app) => app.run(on_event),
        Err(e) => {
            eprintln!("Cryptainer could not start: {e}");
            std::process::exit(1);
        }
    }
}

fn on_event(app: &AppHandle, event: RunEvent) {
    match event {
        // Android ends processes itself. Lock, and let a job finish.
        #[cfg(target_os = "android")]
        RunEvent::ExitRequested { api, code: None, .. } => {
            api.prevent_exit();
            let app = app.clone();
            tauri::async_runtime::spawn(async move { lock_everything(&app).await });
        }
        // Without a window the app would end and take the job with it.
        #[cfg(not(target_os = "android"))]
        RunEvent::ExitRequested { api, code: None, .. } if app.state::<App>().jobs.active() => api.prevent_exit(),
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => background::show(app),
        #[cfg(target_os = "android")]
        RunEvent::ActivityRequested { activity_id, .. } => android::reopen(app, activity_id),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_counts_time_asleep_and_can_be_off() {
        let idle = Idle::default();
        assert!(!idle.expired(u64::MAX), "off by default");
        idle.after_ms.store(60_000, SeqCst);
        idle.last_ms.store(1_000_000, SeqCst);
        assert!(!idle.expired(1_059_999));
        assert!(idle.expired(1_060_000));
        assert!(!idle.expired(0), "a clock set back must not lock at random");
    }
}
