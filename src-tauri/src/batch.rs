use crate::{
    encode::{encode, output_dir, NeedsTools},
    mp4,
    plan::{plan, Info, Options},
    platform,
    process::Job,
    setup::{self, Tools},
    video::{self, Hardware},
};
use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::{Arc, Mutex, Weak},
    time::Instant,
};
use tauri::{Emitter, Manager, WebviewWindow};

#[derive(Default)]
pub struct State {
    tools: Mutex<Option<Tools>>,
    hardware: Mutex<HashMap<String, Option<Hardware>>>,
    data: Mutex<Data>,
    jobs: Mutex<Vec<Weak<Job>>>,
}
#[derive(Default)]
struct Data {
    videos: HashMap<u64, (Info, Option<PathBuf>)>,
    next: u64,
    running: Option<Batch>,
    pub opened: Vec<PathBuf>,
    pub listening: bool,
    closing: bool,
}
struct Batch {
    queue: VecDeque<u64>,
    total: usize,
    job: Arc<Job>,
}
impl Data {
    fn info(&self, id: u64) -> Result<&Info> {
        Ok(&self
            .videos
            .get(&id)
            .context("This video is no longer in the list.")?
            .0)
    }
    fn files(&self, ids: Vec<u64>) -> Result<Vec<PathBuf>> {
        let files: Vec<_> = ids
            .into_iter()
            .filter_map(|id| self.videos.get(&id)?.1.clone().filter(|f| f.is_file()))
            .collect();
        ensure!(!files.is_empty(), "The file is no longer there.");
        Ok(files)
    }
    fn enqueue(&mut self, id: u64) -> Result<bool> {
        self.info(id)?;
        if let Some(b) = &mut self.running {
            if !b.job.cancelled() {
                b.queue.push_back(id);
                b.total += 1;
                return Ok(true);
            }
        }
        Ok(false)
    }
}
#[derive(Deserialize)]
pub struct Selection {
    ids: Vec<u64>,
    opts: Options,
}
#[derive(Deserialize)]
#[serde(tag = "op", content = "arg", rename_all = "camelCase")]
pub enum Request {
    Ready,
    Setup,
    Pick,
    Add(Vec<PathBuf>),
    Remove(Vec<u64>),
    Thumbnail(u64),
    Plan(Selection),
    Hardware(String),
    Start(Selection),
    Enqueue(u64),
    Cancel,
    Reveal(u64),
    CopyFiles(Vec<u64>),
    DragOut(Vec<u64>),
}
impl State {
    pub fn open(&self, app: &tauri::AppHandle, paths: Vec<PathBuf>) {
        let mut d = self.data.lock().unwrap();
        if d.listening {
            let _ = app.emit("open", paths);
        } else {
            d.opened.extend(paths)
        }
    }
    pub fn close(&self) -> bool {
        let mut d = self.data.lock().unwrap();
        d.closing = true;
        for j in self.jobs.lock().unwrap().iter().filter_map(Weak::upgrade) {
            j.cancel()
        }
        d.running.is_some()
    }
    // Resolution runs both programs with -version. Keep it off the copy path.
    fn resolve(&self, w: &WebviewWindow) -> Option<Tools> {
        let mut tools = self.tools.lock().unwrap();
        if tools.is_none() {
            *tools = setup::resolve(w.app_handle().path().resource_dir().ok().as_deref());
        }
        tools.clone()
    }
    fn hardware(&self, tools: &Tools, codec: &str, job: &Job) -> Option<Hardware> {
        let mut cache = self.hardware.lock().unwrap();
        if let Some(found) = cache.get(codec) {
            return *found;
        }
        let found = video::detect(tools, codec, job);
        if !job.cancelled() {
            cache.insert(codec.into(), found);
        }
        found
    }
    fn start(&self, w: &WebviewWindow, s: Selection, job: Arc<Job>) -> Result<Value> {
        let mut done = 0;
        let mut failed = 0;
        {
            let mut d = self.data.lock().unwrap();
            ensure!(
                !d.closing && d.running.is_none(),
                "Already working on a video."
            );
            for &id in &s.ids {
                d.info(id)?;
            }
            for id in &s.ids {
                d.videos.get_mut(id).unwrap().1 = None
            }
            d.running = Some(Batch {
                total: s.ids.len(),
                queue: s.ids.into(),
                job: job.clone(),
            });
        }
        loop {
            let (id, info, total) = {
                let mut d = self.data.lock().unwrap();
                let b = d.running.as_mut().unwrap();
                let Some(id) = b.queue.pop_front().filter(|_| !job.cancelled()) else {
                    d.running = None;
                    let exit = d.closing;
                    drop(d);
                    if exit {
                        w.app_handle().exit(0)
                    }
                    break;
                };
                let total = b.total;
                let Ok(i) = d.info(id) else { continue };
                (id, i.clone(), total)
            };
            let index = done + failed + 1;
            let _ = w.emit(
                "batch",
                json!({"type":"start","id":id,"index":index,"total":total}),
            );
            let began = Instant::now();
            let p = plan(&info, &s.opts);
            let result = output_dir(&info.file).and_then(|dir| {
                let report = |x: crate::encode::Progress| {
                    let total = self.data.lock().unwrap().running.as_ref().unwrap().total;
                    let _ = w.emit(
                        "batch",
                        json!({"type":"progress","id":id,"index":index,"total":total,
                            "fraction":x.fraction,"speed":x.speed,"attempt":x.attempt,"left":x.left}),
                    );
                };
                let tools = if p.copy {
                    self.tools.lock().unwrap().clone()
                } else {
                    self.resolve(w)
                };
                if tools.is_none() {
                    let result = encode(None, &info, &s.opts, &dir, &job, None, report);
                    if !p.copy || !result.as_ref().is_err_and(|e| e.is::<NeedsTools>()) {
                        return result;
                    }
                }
                let tools = tools.or_else(|| self.resolve(w)).context(NeedsTools)?;
                let source = if p.copy {
                    info.clone()
                } else {
                    tools.probe(&info.file, &job)?
                };
                let hw = if s.opts.gpu && !p.copy && p.codec != "gif" {
                    self.hardware(&tools, p.codec, &job)
                } else {
                    None
                };
                encode(&tools, &source, &s.opts, &dir, &job, hw, report)
            });
            match result {
                Ok(out) => {
                    done += 1;
                    if let Some(v) = self.data.lock().unwrap().videos.get_mut(&id) {
                        v.1 = Some(out.file.clone())
                    }
                    let _ = w.emit("batch", json!({
                         "type":"done", "id":id, "file":out.file, "bytes":out.bytes,
                         "before":info.bytes, "plan":out.plan, "seconds":began.elapsed().as_secs_f64()
                    }));
                }
                Err(e) if !job.cancelled() => {
                    failed += 1;
                    let _ = w.emit(
                        "batch",
                        json!({"type":"error","id":id,"error":e.to_string(),"needsSetup":e.is::<NeedsTools>()}),
                    );
                }
                _ => {}
            }
        }
        Ok(json!({"done":done,"failed":failed,"cancelled":job.cancelled()}))
    }
    pub fn dispatch(&self, w: &WebviewWindow, req: Request) -> Result<Value> {
        use Request::*;
        let job = Arc::new(Job::default());
        {
            let mut jobs = self.jobs.lock().unwrap();
            jobs.retain(|j| j.strong_count() > 0);
            jobs.push(Arc::downgrade(&job));
        }
        if self.data.lock().unwrap().closing {
            bail!("Closing")
        }
        let data = || self.data.lock().unwrap();
        Ok(match req {
            Ready | Setup => {
                let native = cfg!(windows) && matches!(req, Ready);
                let mut ready = native || self.resolve(w).is_some();
                if !ready && matches!(req, Setup) {
                    let installed = setup::install(&setup::cache()?)?;
                    *self.tools.lock().unwrap() = Some(installed);
                    ready = true;
                }
                let mut d = data();
                d.listening = true;
                let mb = if cfg!(windows) {
                    92
                } else if cfg!(target_os = "linux") {
                    65
                } else if cfg!(target_arch = "aarch64") {
                    57
                } else {
                    68
                };
                json!({"ready":ready,"mb":mb,"files":std::mem::take(&mut d.opened)})
            }
            Pick => json!(platform::pick(w)),
            Add(paths) => {
                let mut rows = Vec::new();
                for file in paths {
                    job.check()?;
                    let probe = mp4::probe(&file)
                        .or_else(|_| self.resolve(w).context(NeedsTools)?.probe(&file, &job));
                    match probe {
                        Ok(info) => {
                            let mut d = data();
                            d.next += 1;
                            let id = d.next;
                            rows.push(json!({"id":id,"info":info}));
                            d.videos.insert(id, (info, None));
                        }
                        Err(e) => rows.push(json!({
                            "name":file.file_name().unwrap_or_default().to_string_lossy(),
                            "error":e.to_string(), "needsSetup":e.is::<NeedsTools>()
                        })),
                    }
                }
                Value::Array(rows)
            }
            Remove(ids) => {
                let mut d = data();
                for id in ids {
                    d.videos.remove(&id);
                }
                Value::Null
            }
            Thumbnail(id) => {
                let i = data().info(id)?.clone();
                let tools = self.tools.lock().unwrap().clone();
                match tools {
                    Some(t) => json!(t.thumbnail(&i, &job)?),
                    None => json!("icon.png"),
                }
            }
            Plan(s) => {
                let d = data();
                json!(s
                    .ids
                    .iter()
                    .map(|&id| Ok(plan(d.info(id)?, &s.opts)))
                    .collect::<Result<Vec<_>>>()?)
            }
            Hardware(codec) => match self.resolve(w) {
                Some(t) => json!(self.hardware(&t, &codec, &job)),
                None if cfg!(windows) && codec == "h264" => json!({"kind":"mf"}),
                None => Value::Null,
            },
            Start(s) => self.start(w, s, job)?,
            Enqueue(id) => json!(data().enqueue(id)?),
            Cancel => {
                if let Some(b) = &data().running {
                    b.job.cancel()
                }
                Value::Null
            }
            Reveal(id) => {
                let files = data().files(vec![id])?;
                platform::reveal(&files[0])?;
                Value::Null
            }
            CopyFiles(ids) => {
                let files = data().files(ids)?;
                json!(platform::copy(w, &files)?)
            }
            DragOut(ids) => {
                let files = data().files(ids)?;
                platform::drag_out(w.clone(), files)?;
                Value::Null
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sequential_queue_accepts_additions_until_cancel() {
        let mut d = Data::default();
        for id in 1..=4 {
            d.videos.insert(id, (Info::default(), None));
        }
        assert!(!d.enqueue(1).unwrap());
        let job = Arc::new(Job::default());
        d.running = Some(Batch {
            queue: VecDeque::from([1, 2]),
            total: 2,
            job: job.clone(),
        });
        assert!(d.enqueue(3).unwrap());
        assert_eq!(d.running.as_ref().unwrap().queue, vec![1, 2, 3]);
        job.cancel();
        assert!(!d.enqueue(4).unwrap());
    }
}
