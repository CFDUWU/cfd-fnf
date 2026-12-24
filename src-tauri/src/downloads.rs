//! Загрузки с паузой/продолжением (Range) и отменой.
use crate::state::lock;
use futures_util::StreamExt;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;
use tokio::sync::watch;

#[derive(Clone, Copy, PartialEq)]
enum Cmd {
    Run,
    Pause,
    Cancel,
}

#[derive(Clone, Serialize)]
pub struct TaskInfo {
    pub id: u64,
    pub title: String,
    pub state: String, // active | paused | done | error
    pub received: u64,
    pub total: u64,
    pub error: Option<String>,
}

struct Task {
    info: Mutex<TaskInfo>,
    ctl: watch::Sender<Cmd>,
}

pub struct Downloads {
    tasks: Mutex<BTreeMap<u64, Arc<Task>>>,
    seq: AtomicU64,
    app: AppHandle,
}

impl Downloads {
    pub fn new(app: AppHandle) -> Arc<Self> {
        Arc::new(Downloads { tasks: Mutex::new(BTreeMap::new()), seq: AtomicU64::new(0), app })
    }

    /// Текстовый этап установки для окна установки («Распаковываем движок…»)
    pub fn stage(&self, text: &str) {
        let _ = self.app.emit("install:stage", text);
    }

    pub fn snap(&self) -> Vec<TaskInfo> {
        lock(&self.tasks).values().map(|t| lock(&t.info).clone()).collect()
    }
    fn push(&self) {
        let _ = self.app.emit("dl:update", self.snap());
    }
    fn drop_later(self: &Arc<Self>, id: u64, secs: u64) {
        let me = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(secs)).await;
            lock(&me.tasks).remove(&id);
            me.push();
        });
    }

    pub fn act(&self, id: u64, act: &str) {
        let Some(t) = lock(&self.tasks).get(&id).cloned() else { return };
        let state = lock(&t.info).state.clone();
        match act {
            "pause" if state == "active" => {
                let _ = t.ctl.send(Cmd::Pause);
            }
            "resume" if state == "paused" => {
                let _ = t.ctl.send(Cmd::Run);
            }
            "cancel" if state != "done" => {
                let _ = t.ctl.send(Cmd::Cancel);
            }
            _ => {}
        }
    }

    /// Скачивает url в file (через file.part). Возвращается, когда файл готов (или ошибка/отмена).
    pub async fn download(self: &Arc<Self>, url: &str, file: &Path, title: &str, headers: &[(&str, &str)]) -> Result<PathBuf, String> {
        if let Some(d) = file.parent() {
            tokio::fs::create_dir_all(d).await.map_err(|e| e.to_string())?;
        }
        let part = PathBuf::from(format!("{}.part", file.display()));
        let _ = tokio::fs::remove_file(&part).await;

        let id = self.seq.fetch_add(1, Ordering::SeqCst) + 1;
        let (tx, mut rx) = watch::channel(Cmd::Run);
        let task = Arc::new(Task {
            info: Mutex::new(TaskInfo { id, title: title.into(), state: "active".into(), received: 0, total: 0, error: None }),
            ctl: tx,
        });
        lock(&self.tasks).insert(id, task.clone());
        self.push();

        let res = self.run(&task, &mut rx, url, &part, headers).await;
        match res {
            Ok(()) => match tokio::fs::rename(&part, file).await {
                Ok(()) => {
                    lock(&task.info).state = "done".into();
                    self.push();
                    self.drop_later(id, 3);
                    Ok(file.to_path_buf())
                }
                Err(e) => Err(self.fail(&task, id, e.to_string())),
            },
            Err(Stop::Canceled) => {
                let _ = tokio::fs::remove_file(&part).await;
                lock(&self.tasks).remove(&id);
                self.push();
                Err("Загрузка отменена".into())
            }
            Err(Stop::Error(e)) => Err(self.fail(&task, id, e)),
        }
    }

    fn fail(self: &Arc<Self>, task: &Task, id: u64, e: String) -> String {
        {
            let mut i = lock(&task.info);
            i.state = "error".into();
            i.error = Some(e.clone());
        }
        self.push();
        self.drop_later(id, 8);
        e
    }

    fn set_state(&self, t: &Task, st: &str) {
        lock(&t.info).state = st.into();
        self.push();
    }

    async fn run(&self, t: &Task, rx: &mut watch::Receiver<Cmd>, url: &str, part: &Path, headers: &[(&str, &str)]) -> Result<(), Stop> {
        'outer: loop {
            self.set_state(t, "active");
            let have = tokio::fs::metadata(part).await.map(|m| m.len()).unwrap_or(0);
            let mut req = crate::http::client().get(url);
            for (k, v) in headers {
                req = req.header(*k, *v);
            }
            if have > 0 {
                req = req.header("Range", format!("bytes={have}-"));
            }
            // сам запрос тоже можно прервать
            let resp = tokio::select! {
                r = req.send() => r.map_err(|e| Stop::Error(e.to_string()))?,
                _ = rx.changed() => {
                    match self.on_cmd(t, rx).await { Next::Cancel => return Err(Stop::Canceled), Next::Go => continue 'outer }
                }
            };
            if !resp.status().is_success() {
                return Err(Stop::Error(format!("Сервер ответил {}", resp.status().as_u16())));
            }
            let append = have > 0 && resp.status().as_u16() == 206; // сервер мог проигнорировать Range
            let received0 = if append { have } else { 0 };
            {
                let mut i = lock(&t.info);
                i.received = received0;
                i.total = received0 + resp.content_length().unwrap_or(0);
            }
            let mut file = tokio::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .append(append)
                .truncate(!append)
                .open(part)
                .await
                .map_err(|e| Stop::Error(e.to_string()))?;
            let mut stream = resp.bytes_stream();
            let mut last = Instant::now();
            loop {
                tokio::select! {
                    chunk = stream.next() => match chunk {
                        None => {
                            file.flush().await.map_err(|e| Stop::Error(e.to_string()))?;
                            return Ok(());
                        }
                        Some(Err(e)) => return Err(Stop::Error(e.to_string())),
                        Some(Ok(b)) => {
                            file.write_all(&b).await.map_err(|e| Stop::Error(e.to_string()))?;
                            lock(&t.info).received += b.len() as u64;
                            if last.elapsed() > Duration::from_millis(250) { last = Instant::now(); self.push(); }
                        }
                    },
                    _ = rx.changed() => {
                        let _ = file.flush().await;
                        drop(file);
                        match self.on_cmd(t, rx).await { Next::Cancel => return Err(Stop::Canceled), _ => continue 'outer }
                    }
                }
            }
        }
    }

    /// Реакция на команду: пауза ждёт «продолжить» или «отмена».
    async fn on_cmd(&self, t: &Task, rx: &mut watch::Receiver<Cmd>) -> Next {
        loop {
            let cmd = *rx.borrow_and_update();
            match cmd {
                Cmd::Cancel => return Next::Cancel,
                Cmd::Run => return Next::Go,
                Cmd::Pause => {
                    self.set_state(t, "paused");
                    if rx.changed().await.is_err() {
                        return Next::Cancel;
                    }
                }
            }
        }
    }
}

enum Next {
    Go,
    Cancel,
}
enum Stop {
    Canceled,
    Error(String),
}
