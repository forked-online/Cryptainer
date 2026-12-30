//! Long work: one job at a time, visible from anywhere, and able to outlive the window.

use crate::files::{self, Picked};
use crate::{vault, App};
use cryptainer_core::ctl::Snapshot;
use cryptainer_core::vault::Password;
use cryptainer_core::{CreateRequest, Ctl, Error, KdfParams, Result, Vault};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", rename_all_fields = "camelCase")]
pub enum Spec {
    Create {
        name: String,
        password: String,
        kdf: KdfParams,
        hint: Option<String>,
        tags: Option<String>,
        files: Vec<Picked>,
    },
    Edit {
        id: String,
        password: String,
        remove: Vec<String>,
        add: Vec<Picked>,
    },
    Export {
        id: String,
        to: String,
    },
    Import {
        files: Vec<Picked>,
    },
    Copies {
        id: String,
        files: Vec<String>,
        folder: String,
    },
    Check {
        id: String,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Running,
    Stopping,
    Done,
    Stopped,
    Failed,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub id: u64,
    pub kind: &'static str,
    pub name: String,
    pub container_id: Option<String>,
    pub state: State,
    #[serde(flatten)]
    pub progress: Snapshot,
    pub elapsed: f64,
    /// Seconds, once there is enough history to say.
    pub remaining: Option<f64>,
    pub result: Option<Value>,
    pub error: Option<Value>,
}

impl Status {
    #[cfg(test)]
    pub fn sample(kind: &'static str) -> Self {
        let jobs = Jobs::default();
        jobs.claim(kind, "Trip".into(), None).unwrap();
        jobs.status().unwrap()
    }

    /// What the page may see. A locked container keeps the names of its files to itself;
    /// counts and reasons stay, and the names come back once it's open again.
    pub fn visible(mut self, is_open: impl Fn(&str) -> bool) -> Self {
        let inside = matches!(self.kind, "edit" | "copies" | "check");
        if !inside || self.container_id.as_deref().is_none_or(is_open) {
            return self;
        }
        self.progress.file_name.clear();
        if let Some(result) = self.result.as_mut().and_then(Value::as_object_mut) {
            if let Some(files) = result.get_mut("files") {
                *files = json!([]);
            }
            for name in result
                .get_mut("damaged")
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
            {
                *name = json!("");
            }
            for copy in result
                .get_mut("copies")
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
            {
                copy["name"] = json!("");
                copy["written_path"] = Value::Null;
            }
        }
        self
    }

    pub fn active(&self) -> bool {
        matches!(self.state, State::Running | State::Stopping)
    }
}

#[derive(Default)]
pub struct Jobs {
    current: Mutex<Option<(Status, Arc<Ctl>)>>,
}

impl Jobs {
    fn lock(&self) -> MutexGuard<'_, Option<(Status, Arc<Ctl>)>> {
        self.current.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn status(&self) -> Option<Status> {
        self.lock().as_ref().map(|(s, _)| s.clone())
    }

    pub fn active(&self) -> bool {
        self.status().is_some_and(|s| s.active())
    }

    pub fn stop(&self) {
        if let Some((s, ctl)) = self.lock().as_mut().filter(|(s, _)| s.active()) {
            s.state = State::Stopping;
            ctl.stop();
        }
    }

    /// Forget a finished job once the user has seen it.
    pub fn dismiss(&self) {
        let mut job = self.lock();
        if job.as_ref().is_some_and(|(s, _)| !s.active()) {
            *job = None;
        }
    }

    /// Claim the only slot.
    fn claim(&self, kind: &'static str, name: String, container_id: Option<String>) -> Result<(u64, Arc<Ctl>)> {
        let mut job = self.lock();
        if job.as_ref().is_some_and(|(s, _)| s.active()) {
            return Err(Error::Busy);
        }
        let id = job.as_ref().map_or(1, |(s, _)| s.id + 1);
        let ctl = Arc::new(Ctl::default());
        let status = Status {
            id,
            kind,
            name,
            container_id,
            state: State::Running,
            progress: ctl.snapshot(),
            elapsed: 0.0,
            remaining: None,
            result: None,
            error: None,
        };
        *job = Some((status, ctl.clone()));
        Ok((id, ctl))
    }

    fn update(&self, change: impl FnOnce(&mut Status, &Ctl)) -> Option<Status> {
        self.lock().as_mut().map(|(s, ctl)| {
            change(s, ctl);
            s.clone()
        })
    }
}

/// Time left from the speed of the last few seconds.
#[derive(Default)]
struct Pace {
    samples: VecDeque<(f64, u64)>,
}

impl Pace {
    fn remaining(&mut self, now: f64, p: &Snapshot) -> Option<f64> {
        if self.samples.back().is_some_and(|(_, d)| *d > p.done) {
            self.samples.clear();
        }
        self.samples.push_back((now, p.done));
        while self.samples.len() > 2 && now - self.samples[0].0 > 10.0 {
            self.samples.pop_front();
        }
        let (t, done) = *self.samples.front()?;
        let (time, bytes) = (now - t, p.done - done);
        if p.total == 0 || time < 1.0 || bytes == 0 {
            return None;
        }
        Some(p.total.saturating_sub(p.done) as f64 * time / bytes as f64)
    }
}

pub async fn start(app: AppHandle, spec: Spec) -> Result<Status> {
    let vault = vault(&app)?;
    let find = |id: String| {
        let vault = vault.clone();
        async move {
            vault
                .list()
                .await?
                .into_iter()
                .find(|m| m.id == id)
                .map(|m| m.name)
                .ok_or(Error::NotFound)
        }
    };
    let (kind, name, id) = match &spec {
        Spec::Create {
            name,
            password,
            kdf,
            files,
            ..
        } => {
            vault.validate(name, password, kdf, files.len()).await?;
            ("create", name.trim().to_owned(), None)
        }
        Spec::Edit { id, .. } => ("edit", find(id.clone()).await?, Some(id.clone())),
        Spec::Export { id, .. } => ("export", find(id.clone()).await?, Some(id.clone())),
        Spec::Copies { id, .. } => ("copies", find(id.clone()).await?, Some(id.clone())),
        Spec::Check { id } => ("check", find(id.clone()).await?, Some(id.clone())),
        Spec::Import { files } => {
            let first = files
                .first()
                .ok_or_else(|| Error::invalid("Choose a file to import."))?;
            (
                "import",
                if files.len() == 1 {
                    first.name.clone()
                } else {
                    format!("{} containers", files.len())
                },
                None,
            )
        }
    };
    let state = app.state::<App>();
    let (job, ctl) = state.jobs.claim(kind, name.clone(), id)?;
    let Some(status) = state.jobs.status() else {
        return Err(Error::Busy);
    };
    crate::background::started(&app, &status);
    tauri::async_runtime::spawn(watch(app.clone(), job));
    tauri::async_runtime::spawn(async move {
        let writes = kind != "check";
        // Remembered on disk, so the next start can say it was interrupted.
        let marker = if writes {
            vault.job_started(kind, &name).await.map(Some)
        } else {
            Ok(None)
        };
        let result = match &marker {
            // A panic must still end the job, or nothing else could ever start.
            Ok(_) => match tauri::async_runtime::spawn(run(vault.clone(), spec, ctl)).await {
                Ok(result) => result,
                Err(_) => Err(Error::invalid(
                    "Something went wrong inside Cryptainer. Nothing was changed.",
                )),
            },
            Err(e) => Err(Error::invalid(e.to_string())),
        };
        if let Ok(Some(marker)) = marker {
            if let Err(e) = vault.job_ended(&marker).await {
                eprintln!("could not clear the job marker: {e}");
            }
        }
        let status = app.state::<App>().jobs.update(|s, ctl| {
            s.progress = ctl.snapshot();
            s.remaining = None;
            match result {
                Ok(value) => (s.state, s.result) = (State::Done, Some(value)),
                Err(Error::Stopped) => s.state = State::Stopped,
                Err(e) => (s.state, s.error) = (State::Failed, Some(json!(e))),
            }
        });
        if let Some(status) = status {
            emit(&app, &status);
            crate::background::finished(&app, &status);
        }
    });
    Ok(status)
}

/// The current job, as far as the page may see it.
pub fn shown(app: &AppHandle) -> Option<Status> {
    app.state::<App>().jobs.status().map(|s| visible(app, s))
}

fn visible(app: &AppHandle, status: Status) -> Status {
    let vault = vault(app);
    status.visible(|id| vault.as_ref().is_ok_and(|v| v.is_open(id)))
}

fn emit(app: &AppHandle, status: &Status) {
    if let Err(e) = app.emit("job", visible(app, status.clone())) {
        eprintln!("could not report progress: {e}");
    }
}

/// Report progress a few times a second until the job ends.
async fn watch(app: AppHandle, job: u64) {
    let start = Instant::now();
    let mut pace = Pace::default();
    let mut shown = 0;
    loop {
        tokio::time::sleep(Duration::from_millis(200)).await;
        let status = app.state::<App>().jobs.update(|s, ctl| {
            if s.id == job && s.active() {
                s.progress = ctl.snapshot();
                s.elapsed = start.elapsed().as_secs_f64();
                s.remaining = pace.remaining(s.elapsed, &s.progress);
            }
        });
        match status {
            Some(s) if s.id == job && s.active() => {
                emit(&app, &s);
                if start.elapsed().as_secs() > shown {
                    shown = start.elapsed().as_secs();
                    crate::background::progress(&app, &s);
                }
            }
            _ => return,
        }
    }
}

fn sources(files: Vec<Picked>) -> Result<Vec<cryptainer_core::Source>> {
    files.into_iter().map(files::source).collect()
}

async fn run(vault: Arc<Vault>, spec: Spec, ctl: Arc<Ctl>) -> Result<Value> {
    match spec {
        Spec::Create {
            name,
            password,
            kdf,
            hint,
            tags,
            files,
        } => {
            let password: Password = password.into();
            let files = sources(files)?;
            let made = vault
                .create(
                    CreateRequest {
                        name,
                        password,
                        kdf,
                        hint,
                        tags,
                        files,
                    },
                    ctl,
                )
                .await?;
            Ok(json!({ "container": made }))
        }
        Spec::Edit {
            id,
            password,
            remove,
            add,
        } => {
            let password: Password = password.into();
            Ok(json!(vault.edit(&id, password, remove, sources(add)?, ctl).await?))
        }
        Spec::Export { id, to } => {
            let out = files::create(&to)?;
            let result = match out.file.try_clone() {
                Ok(file) => vault.export(&id, file, ctl).await,
                Err(e) => Err(e.into()),
            };
            match result {
                Ok(()) => Ok(json!({ "path": out.finish()? })),
                Err(e) => {
                    out.discard();
                    Err(e)
                }
            }
        }
        Spec::Import { files } => {
            ctl.batch(files.iter().filter_map(|f| f.size).sum(), files.len());
            let (mut imported, mut failed) = (Vec::new(), Vec::new());
            for (i, f) in files.into_iter().enumerate() {
                ctl.batch_item(i);
                let result = match files::open(&f.path) {
                    Ok(file) => {
                        vault
                            .import(Box::new(std::io::BufReader::new(file)), f.size, ctl.clone())
                            .await
                    }
                    Err(e) => Err(e),
                };
                match result {
                    Ok(m) => imported.push(m.name),
                    Err(Error::Stopped) => return Err(Error::Stopped),
                    Err(e) => failed.push(json!({ "name": f.name, "message": e.to_string() })),
                }
            }
            Ok(json!({ "imported": imported, "failed": failed }))
        }
        Spec::Copies { id, files, folder } => {
            #[cfg(target_os = "android")]
            let copies = {
                let tree = folder.clone();
                vault
                    .copy_out(&id, files, ctl, move |name| files::create_in(&tree, name))
                    .await?
            };
            #[cfg(not(target_os = "android"))]
            let copies = vault.save_copies(&id, files, folder.clone().into(), ctl).await?;
            Ok(json!({ "copies": copies, "folder": folder }))
        }
        Spec::Check { id } => Ok(json!(vault.check(&id, ctl).await?)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_left_follows_recent_speed() {
        let ctl = Ctl::default();
        let at = |done, total| Snapshot {
            done,
            total,
            ..ctl.snapshot()
        };
        let mut p = Pace::default();
        assert_eq!(p.remaining(0.0, &at(0, 1000)), None);
        assert_eq!(p.remaining(0.5, &at(50, 1000)), None, "too early to say");
        assert_eq!(p.remaining(2.0, &at(200, 1000)), Some(8.0));
        for t in 3..30 {
            p.remaining(f64::from(t), &at(200 + (t as u64 - 2) * 10, 1000));
        }
        let slow = p.remaining(30.0, &at(480, 1000)).unwrap();
        assert!((slow - 52.0).abs() < 1.0, "slowed down to 10/s: {slow}");
        assert_eq!(Pace::default().remaining(5.0, &at(10, 0)), None, "unknown size");
    }

    #[test]
    fn a_locked_container_does_not_show_its_file_names() {
        let mut s = Status::sample("copies");
        s.container_id = Some("id".into());
        s.progress.file_name = "secret.jpg".into();
        s.result = Some(json!({
            "files": [{ "name": "secret.jpg" }],
            "damaged": ["secret.jpg", "secret.pdf"],
            "copies": [{ "name": "secret.jpg", "written_path": "/out/secret.jpg", "error": "disk" }],
        }));
        assert!(json!(s.clone().visible(|_| true)).to_string().contains("secret"));
        let locked = json!(s.clone().visible(|_| false));
        assert!(!locked.to_string().contains("secret"), "{locked}");
        // How many, and why, still shows.
        assert_eq!(locked["result"]["damaged"].as_array().unwrap().len(), 2);
        assert_eq!(locked["result"]["copies"][0]["error"], "disk");
        // An export works on a locked container and shows only its name.
        s.kind = "export";
        assert_eq!(s.visible(|_| false).progress.file_name, "secret.jpg");
    }

    #[test]
    fn one_job_at_a_time() {
        let jobs = Jobs::default();
        let (id, ctl) = jobs.claim("create", "a".into(), None).unwrap();
        assert!(jobs.claim("edit", "b".into(), None).is_err());
        jobs.dismiss();
        assert!(jobs.active(), "a running job can't be dismissed");
        jobs.stop();
        assert!(ctl.check().is_err() && jobs.active());
        jobs.update(|s, _| s.state = State::Stopped);
        assert_eq!(jobs.claim("edit", "b".into(), None).unwrap().0, id + 1);
    }
}
