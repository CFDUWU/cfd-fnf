//! Мультиплеер: TCP-лобби на 2–4 игроков (обычный режим) или 2 игроков (дуэль).
//! Хост — авторитетный сервер комнаты, гости подключаются к нему. JSON-сообщения построчно.
use crate::session::{self, SongEntry};
use crate::state::{lock, AppState};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

const VER: i64 = 2;
pub const MAX_PLAYERS: usize = 4;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ModBrief {
    pub mod_id: i64,
    pub name: String,
    pub version: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct PlayerInfo {
    pub name: String,
    pub engine: String,
    pub tag: String,
    pub mods: Vec<ModBrief>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Live {
    #[serde(default)]
    pub score: i64,
    #[serde(default)]
    pub misses: i64,
    #[serde(default)]
    pub acc: f64,
    /// Битовая маска: 1 — left, 2 — down, 4 — up, 8 — right
    #[serde(default)]
    pub keys: u8,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct PlayerResult {
    #[serde(default)]
    pub score: i64,
    #[serde(default)]
    pub misses: i64,
    #[serde(default)]
    pub acc: f64,
    #[serde(default)]
    pub failed: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct PlayerView {
    pub id: u64,
    pub name: String,
    pub is_host: bool,
    #[serde(default)]
    pub ready: bool,
    #[serde(default)]
    pub connected: bool,
    #[serde(default)]
    pub live: Option<Live>,
    #[serde(default)]
    pub result: Option<PlayerResult>,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub engine: String,
    #[serde(default)]
    pub tag: String,
    #[serde(default)]
    pub mods: Vec<ModBrief>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    role: Option<String>,
    status: String,
    error: String,
    me: Option<PlayerInfo>,
    my_id: Option<u64>,
    players: Vec<PlayerView>,
    mode: String,
    metric: String,
    song: Option<SongEntry>,
    phase: String,
    host_role: String,
    my_role: Option<String>,
    my_ready: bool,
    song_ok: bool,
    go: bool,
    inst_id: Option<String>,
    port: u16,
    ips: Vec<String>,
}

fn idle() -> Snapshot {
    Snapshot {
        role: None,
        status: "idle".into(),
        error: String::new(),
        me: None,
        my_id: None,
        players: vec![],
        mode: "normal".into(),
        metric: "score".into(),
        song: None,
        phase: "lobby".into(),
        host_role: "bf".into(),
        my_role: None,
        my_ready: false,
        song_ok: true,
        go: false,
        inst_id: None,
        port: 0,
        ips: vec![],
    }
}

struct PeerConn {
    id: u64,
    tx: mpsc::UnboundedSender<String>,
    info: Option<PlayerInfo>,
    ready: bool,
    live: Option<Live>,
    result: Option<PlayerResult>,
    game_ready: bool,
}

struct Lobby {
    snap: Snapshot,
    // host side
    peers: HashMap<u64, PeerConn>,
    host_ready: bool,
    host_live: Option<Live>,
    host_result: Option<PlayerResult>,
    host_game_ready: bool,
    // guest side
    tx: Option<mpsc::UnboundedSender<String>>,
    remote_players: Vec<PlayerView>,
    remote_host_info: Option<PlayerInfo>,
    remote_song: Option<SongEntry>,
    remote_mode: String,
    remote_metric: String,
    remote_phase: String,
    remote_host_role: String,
    remote_session: String,
    remote_go: bool,
    my_ready: bool,
    my_live: Option<Live>,
    my_result: Option<PlayerResult>,
    my_game_ready: bool,
    // shared room state (host authoritative, guest mirrors remote_*)
    mode: String,
    metric: String,
    song: Option<SongEntry>,
    phase: String,
    host_role: String,
    session: String,
    go: bool,
    session_inst: String,
    launched_session: String,
    go_written: String,
    tasks: Vec<tauri::async_runtime::JoinHandle<()>>,
    gen: u64,
    conn: u64,
}

pub struct LobbyHandle {
    inner: Mutex<Lobby>,
    app: AppHandle,
}

fn lan_ips() -> Vec<String> {
    local_ip_address::list_afinet_netifas()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(_, ip)| match ip {
            std::net::IpAddr::V4(v) if !v.is_loopback() => Some(v.to_string()),
            _ => None,
        })
        .collect()
}

fn to_str(v: &Value, n: usize) -> String {
    match v {
        Value::String(s) => s.chars().take(n).collect(),
        Value::Null => String::new(),
        o => o.to_string().chars().take(n).collect(),
    }
}
fn to_num(v: &Value) -> f64 {
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())).filter(|x| x.is_finite()).unwrap_or(0.0)
}
fn role_opp(r: &str) -> String {
    if r == "opp" { "bf".into() } else { "opp".into() }
}

fn info_from(v: &Value) -> PlayerInfo {
    let mods = v["mods"]
        .as_array()
        .map(|a| {
            a.iter()
                .take(300)
                .map(|x| ModBrief {
                    mod_id: to_num(&x["modId"]).floor() as i64,
                    name: to_str(&x["name"], 80),
                    version: to_str(&x["version"], 120),
                })
                .collect()
        })
        .unwrap_or_default();
    let name = to_str(&v["name"], 24);
    PlayerInfo {
        name: if name.is_empty() { "Игрок".into() } else { name },
        engine: to_str(&v["engine"], 40),
        tag: to_str(&v["tag"], 40),
        mods,
    }
}

fn live_from(v: &Value) -> Live {
    Live {
        score: to_num(&v["score"]).floor().max(0.0) as i64,
        misses: to_num(&v["misses"]).floor().max(0.0) as i64,
        acc: to_num(&v["acc"]).clamp(0.0, 100.0),
        keys: to_num(&v["keys"]).clamp(0.0, 15.0) as u8,
    }
}

fn result_from(v: &Value) -> PlayerResult {
    PlayerResult {
        score: to_num(&v["score"]).floor().max(0.0) as i64,
        misses: to_num(&v["misses"]).floor().max(0.0) as i64,
        acc: to_num(&v["acc"]).clamp(0.0, 100.0),
        failed: v["failed"].as_bool().unwrap_or(false),
    }
}


fn json_entry(e: &SongEntry) -> Value {
    serde_json::to_value(e).unwrap_or(Value::Null)
}
fn entry_from(v: &Value) -> Option<SongEntry> {
    serde_json::from_value::<SongEntry>(v.clone()).ok()
}

impl LobbyHandle {
    pub fn new(app: AppHandle) -> Arc<Self> {
        Arc::new(LobbyHandle {
            inner: Mutex::new(Lobby {
                snap: idle(),
                peers: HashMap::new(),
                host_ready: false,
                host_live: None,
                host_result: None,
                host_game_ready: false,
                tx: None,
                remote_players: vec![],
                remote_host_info: None,
                remote_song: None,
                remote_mode: "normal".into(),
                remote_metric: "score".into(),
                remote_phase: "lobby".into(),
                remote_host_role: "bf".into(),
                remote_session: String::new(),
                remote_go: false,
                my_ready: false,
                my_live: None,
                my_result: None,
                my_game_ready: false,
                mode: "normal".into(),
                metric: "score".into(),
                song: None,
                phase: "lobby".into(),
                host_role: "bf".into(),
                session: String::new(),
                go: false,
                session_inst: String::new(),
                launched_session: String::new(),
                go_written: String::new(),
                tasks: vec![],
                gen: 0,
                conn: 0,
            }),
            app,
        })
    }

    pub fn status(&self) -> String {
        lock(&self.inner).snap.status.clone()
    }
    pub fn inst_id(&self) -> Option<String> {
        lock(&self.inner).snap.inst_id.clone()
    }
    pub fn my_name(&self) -> String {
        lock(&self.inner).snap.me.as_ref().map(|m| m.name.clone()).unwrap_or_default()
    }
    pub fn peer(&self) -> Option<PlayerInfo> {
        // для гостя — информация о хосте (для синхронизации модов)
        lock(&self.inner).remote_host_info.clone()
    }
    pub fn set_inst(&self, id: &str) {
        let mut l = lock(&self.inner);
        l.snap.inst_id = Some(id.to_string());
        l.session_inst = id.to_string();
    }

    pub fn push(&self) {
        let s = lock(&self.inner).snap.clone();
        let _ = self.app.emit("lobby:state", s);
    }

    pub fn reset(&self) {
        let mut l = lock(&self.inner);
        for t in l.tasks.drain(..) {
            t.abort();
        }
        l.peers.clear();
        l.tx = None;
        l.host_ready = false;
        l.host_live = None;
        l.host_result = None;
        l.host_game_ready = false;
        l.remote_players.clear();
        l.remote_host_info = None;
        l.remote_song = None;
        l.remote_mode = "normal".into();
        l.remote_metric = "score".into();
        l.remote_phase = "lobby".into();
        l.remote_host_role = "bf".into();
        l.remote_session.clear();
        l.remote_go = false;
        l.my_ready = false;
        l.my_live = None;
        l.my_result = None;
        l.my_game_ready = false;
        l.mode = "normal".into();
        l.metric = "score".into();
        l.song = None;
        l.phase = "lobby".into();
        l.host_role = "bf".into();
        l.session.clear();
        l.go = false;
        l.session_inst.clear();
        l.launched_session.clear();
        l.go_written.clear();
        l.gen += 1;
        l.snap = idle();
    }

    fn fail(&self, gen: u64, m: &str) {
        {
            let mut l = lock(&self.inner);
            if l.gen != gen {
                return;
            }
            l.snap.error = m.to_string();
            l.snap.status = "error".into();
        }
        self.push();
    }

    fn send_conn(&self, conn: u64, o: Value) {
        let l = lock(&self.inner);
        if let Some(p) = l.peers.get(&conn) {
            let _ = p.tx.send(format!("{o}\n"));
        }
    }
    fn send_up(&self, o: Value) {
        if let Some(tx) = &lock(&self.inner).tx {
            let _ = tx.send(format!("{o}\n"));
        }
    }

    fn hello_json(me: &PlayerInfo) -> Value {
        json!({ "t": "hello", "v": VER, "name": me.name, "engine": me.engine, "tag": me.tag, "mods": me.mods })
    }

    pub async fn host(self: &Arc<Self>, me: PlayerInfo, port: u16) {
        self.reset();
        let gen = {
            let mut l = lock(&self.inner);
            l.snap.role = Some("host".into());
            l.snap.me = Some(me);
            l.snap.my_id = Some(0);
            l.snap.port = port;
            l.snap.status = "waiting".into();
            l.snap.ips = lan_ips();
            l.snap.song_ok = true;
            l.gen
        };
        match TcpListener::bind(("0.0.0.0", port)).await {
            Err(e) => {
                let msg = if e.kind() == std::io::ErrorKind::AddrInUse { "Порт уже занят, выбери другой".to_string() } else { e.to_string() };
                self.fail(gen, &msg);
            }
            Ok(listener) => {
                let me2 = self.clone();
                let h = tauri::async_runtime::spawn(async move {
                    loop {
                        let Ok((s, _)) = listener.accept().await else { break };
                        let full = {
                            let l = lock(&me2.inner);
                            let max_peers = if l.mode == "duel" { 1 } else { MAX_PLAYERS - 1 };
                            l.gen != gen || l.peers.len() >= max_peers || l.phase != "lobby" && l.phase != "results"
                        };
                        if full {
                            drop(s);
                            continue;
                        }
                        me2.attach(s, gen, false);
                    }
                });
                lock(&self.inner).tasks.push(h);
                self.push();
            }
        }
    }

    pub fn join(self: &Arc<Self>, me: PlayerInfo, host: String, port: u16) {
        self.reset();
        let gen = {
            let mut l = lock(&self.inner);
            l.snap.role = Some("guest".into());
            l.snap.me = Some(me);
            l.snap.status = "connecting".into();
            l.gen
        };
        let me2 = self.clone();
        let h = tauri::async_runtime::spawn(async move {
            match tokio::time::timeout(Duration::from_secs(8), TcpStream::connect((host.as_str(), port))).await {
                Err(_) => me2.fail(gen, "Не удалось подключиться: нет ответа"),
                Ok(Err(e)) => me2.fail(gen, &format!("Не удалось подключиться: {e}")),
                Ok(Ok(s)) => me2.attach(s, gen, true),
            }
        });
        lock(&self.inner).tasks.push(h);
        self.push();
    }

    fn attach(self: &Arc<Self>, s: TcpStream, gen: u64, is_guest: bool) {
        let _ = s.set_nodelay(true);
        let (rd, mut wr) = s.into_split();
        let (tx, mut rx) = mpsc::unbounded_channel::<String>();
        let conn = {
            let mut l = lock(&self.inner);
            if l.gen != gen {
                return;
            }
            l.conn += 1;
            let conn = l.conn;
            if is_guest {
                l.tx = Some(tx.clone());
                l.snap.status = "connected".into();
                l.snap.error.clear();
            } else {
                let max_peers = if l.mode == "duel" { 1 } else { MAX_PLAYERS - 1 };
                if l.peers.len() >= max_peers || l.phase != "lobby" && l.phase != "results" {
                    return;
                }
                l.peers.insert(
                    conn,
                    PeerConn { id: conn, tx: tx.clone(), info: None, ready: false, live: None, result: None, game_ready: false },
                );
                l.snap.status = "connected".into();
                l.snap.error.clear();
            }
            conn
        };
        let writer = tauri::async_runtime::spawn(async move {
            while let Some(line) = rx.recv().await {
                if wr.write_all(line.as_bytes()).await.is_err() {
                    break;
                }
            }
            let _ = wr.shutdown().await;
        });
        let me = self.clone();
        let reader = tauri::async_runtime::spawn(async move {
            let mut br = BufReader::new(rd);
            let mut buf: Vec<u8> = Vec::new();
            loop {
                buf.clear();
                let n = (&mut br).take(200_001).read_until(b'\n', &mut buf).await.unwrap_or(0);
                if n == 0 || buf.last() != Some(&b'\n') {
                    break;
                }
                if let Ok(m) = serde_json::from_slice::<Value>(&buf) {
                    if !me.msg(m, gen, conn, is_guest) {
                        break;
                    }
                }
            }
            me.closed(gen, conn, is_guest);
        });
        {
            let mut l = lock(&self.inner);
            l.tasks.push(writer);
            l.tasks.push(reader);
        }
        let hello = {
            let l = lock(&self.inner);
            l.snap.me.clone().map(|m| Self::hello_json(&m))
        };
        if let Some(h) = hello {
            if is_guest {
                self.send_up(h);
            } else {
                self.send_conn(conn, h);
            }
        }
        if !is_guest {
            // хост сразу сообщает гостю параметры комнаты (гость появится после hello)
            self.host_refresh();
        } else {
            self.push();
        }
    }

    fn closed(&self, gen: u64, conn: u64, is_guest: bool) {
        let mut need_refresh = false;
        {
            let mut l = lock(&self.inner);
            if l.gen != gen {
                return;
            }
            if is_guest {
                if l.tx.is_none() {
                    return;
                }
                l.tx = None;
                l.snap.status = "error".into();
                l.snap.error = "Соединение закрыто".into();
                l.remote_players.clear();
                l.remote_session.clear();
                l.remote_go = false;
                l.phase = "lobby".into();
                l.snap.phase = "lobby".into();
                l.snap.players.clear();
            } else {
                let Some(p) = l.peers.remove(&conn) else { return };
                let _ = p;
                l.phase = "lobby".into();
                l.go = false;
                l.host_live = None;
                l.host_result = None;
                l.host_game_ready = false;
                l.snap.status = if l.peers.is_empty() { "waiting".into() } else { "connected".into() };
                need_refresh = true;
            }
        }
        if need_refresh {
            self.host_refresh();
        }
        self.push();
    }

    /* ---------- host room state ---------- */

    fn host_players(&self) -> Vec<PlayerView> {
        let l = lock(&self.inner);
        let mut out = vec![];
        if let Some(me) = &l.snap.me {
            let role = if l.mode == "duel" { l.host_role.clone() } else { "bf".into() };
            out.push(PlayerView {
                id: 0,
                name: me.name.clone(),
                is_host: true,
                ready: l.host_ready,
                connected: true,
                live: l.host_live.clone(),
                result: l.host_result.clone(),
                role: Some(role),
                engine: me.engine.clone(),
                tag: me.tag.clone(),
                mods: me.mods.clone(),
            });
        }
        let mut ids: Vec<u64> = l.peers.keys().cloned().collect();
        ids.sort();
        for id in ids {
            let p = &l.peers[&id];
            let Some(info) = &p.info else { continue };
            let role = if l.mode == "duel" { role_opp(&l.host_role) } else { "bf".into() };
            out.push(PlayerView {
                id: p.id,
                name: info.name.clone(),
                is_host: false,
                ready: p.ready,
                connected: true,
                live: p.live.clone(),
                result: p.result.clone(),
                role: Some(role),
                engine: info.engine.clone(),
                tag: info.tag.clone(),
                mods: info.mods.clone(),
            });
        }
        out
    }

    fn room_json(&self, players: &[PlayerView], you: u64) -> Value {
        let l = lock(&self.inner);
        let host_info = l.snap.me.as_ref().map(|m| json!({ "name": m.name, "engine": m.engine, "tag": m.tag, "mods": m.mods }));
        json!({
            "t": "room",
            "v": VER,
            "youId": you,
            "mode": l.mode,
            "metric": l.metric,
            "song": l.song.as_ref().map(json_entry),
            "phase": l.phase,
            "hostRole": l.host_role,
            "session": l.session,
            "go": l.go,
            "hostInfo": host_info,
            "players": players,
        })
    }

    fn broadcast_room(&self) {
        let players = self.host_players();
        {
            let mut l = lock(&self.inner);
            let role_me = if l.mode == "duel" { l.host_role.clone() } else { "bf".into() };
            l.snap.players = players.clone();
            l.snap.mode = l.mode.clone();
            l.snap.metric = l.metric.clone();
            l.snap.song = l.song.clone();
            l.snap.phase = l.phase.clone();
            l.snap.host_role = l.host_role.clone();
            l.snap.my_role = Some(role_me);
            l.snap.my_ready = l.host_ready;
            l.snap.my_id = Some(0);
            l.snap.song_ok = true;
            l.snap.status = if l.peers.is_empty() { "waiting".into() } else { "connected".into() };
            l.snap.error.clear();
        }
        let conns: Vec<(u64, u64)> = {
            let l = lock(&self.inner);
            l.peers.iter().map(|(c, p)| (*c, p.id)).collect()
        };
        for (conn, pid) in conns {
            let room = self.room_json(&players, pid);
            self.send_conn(conn, room);
        }
        self.push();
        self.write_opp_local();
    }

    fn host_refresh(&self) {
        self.broadcast_room();
    }

    fn host_all_game_ready(&self) -> bool {
        let l = lock(&self.inner);
        let need = l.peers.values().filter(|p| p.info.is_some()).count();
        need > 0 && l.host_game_ready && l.peers.values().filter(|p| p.info.is_some()).all(|p| p.game_ready)
    }

    fn host_all_results(&self) -> bool {
        let l = lock(&self.inner);
        let need = l.peers.values().filter(|p| p.info.is_some()).count();
        need > 0 && l.host_result.is_some() && l.peers.values().filter(|p| p.info.is_some()).all(|p| p.result.is_some())
    }

    fn host_go(&self) {
        let inst = {
            let mut l = lock(&self.inner);
            if l.phase == "playing" {
                return;
            }
            l.phase = "playing".into();
            l.go = true;
            l.go_written.clear();
            l.snap.inst_id.clone()
        };
        if let Some(id) = inst {
            let st = self.app.state::<AppState>();
            if let Some(i) = st.snapshot().inst(&id) {
                let _ = session::write_go(&i, &lock(&self.inner).session, 2.5);
            }
        }
        self.broadcast_room();
    }

    fn host_maybe_results(&self) {
        if self.host_all_results() {
            let mut l = lock(&self.inner);
            l.phase = "results".into();
            l.go = false;
            drop(l);
            self.broadcast_room();
        }
    }

    /* ---------- guest room mirror ---------- */

    fn apply_room(&self, m: &Value) {
        let you = to_num(&m["youId"]).floor().max(0.0) as u64;
        let players: Vec<PlayerView> = m["players"]
            .as_array()
            .map(|a| a.iter().filter_map(|x| serde_json::from_value::<PlayerView>(x.clone()).ok()).collect())
            .unwrap_or_default();
        let mode = to_str(&m["mode"], 20);
        let metric = to_str(&m["metric"], 20);
        let phase = to_str(&m["phase"], 20);
        let host_role = to_str(&m["hostRole"], 10);
        let session = to_str(&m["session"], 40);
        let go = m["go"].as_bool().unwrap_or(false);
        let song = m.get("song").and_then(entry_from);
        let host_info = m.get("hostInfo").and_then(|v| if v.is_object() { Some(info_from(v)) } else { None });
        let my_role = players
            .iter()
            .find(|p| p.id == you)
            .and_then(|p| p.role.clone())
            .or_else(|| if mode == "duel" { Some(role_opp(&host_role)) } else { Some("bf".into()) });
        let my_ready = players.iter().find(|p| p.id == you).map(|p| p.ready).unwrap_or(false);
        let mut launch: Option<(String, String, String, String)> = None;
        let mut go_now: Option<(String, String)> = None;
        {
            let mut l = lock(&self.inner);
            if l.snap.role.as_deref() != Some("guest") {
                return;
            }
            let old_song_id = l.song.as_ref().map(|x| x.id.clone());
            l.remote_players = players.clone();
            l.remote_song = song.clone();
            l.remote_mode = mode.clone();
            l.remote_metric = metric.clone();
            l.remote_phase = phase.clone();
            l.remote_host_role = host_role.clone();
            l.remote_session = session.clone();
            l.remote_go = go;
            l.remote_host_info = host_info;
            l.mode = mode.clone();
            l.metric = metric.clone();
            l.song = song.clone();
            l.phase = phase.clone();
            l.host_role = host_role.clone();
            l.session = session.clone();
            l.go = go;
            if !session.is_empty() && l.launched_session != session {
                l.launched_session.clear();
                l.my_game_ready = false;
                l.my_result = None;
                l.my_live = None;
                l.go_written.clear();
            }
            l.my_ready = my_ready;
            l.my_live = players.iter().find(|p| p.id == you).and_then(|p| p.live.clone());
            l.my_result = players.iter().find(|p| p.id == you).and_then(|p| p.result.clone());
            l.snap.status = "connected".into();
            l.snap.error.clear();
            l.snap.my_id = Some(you);
            l.snap.players = players;
            l.snap.mode = mode.clone();
            l.snap.metric = metric.clone();
            l.snap.song = song.clone();
            l.snap.phase = phase.clone();
            l.snap.host_role = host_role.clone();
            l.snap.my_role = my_role.clone();
            l.snap.my_ready = my_ready;
            l.snap.go = go;
            if phase == "launch" || phase == "playing" {
                l.phase = "playing".into();
                l.snap.phase = "playing".into();
            }
            if phase == "results" {
                l.go = false;
                l.snap.go = false;
            }
            let new_song_id = song.as_ref().map(|x| x.id.clone());
            let song_ok = if old_song_id == new_song_id && l.snap.song.is_some() {
                l.snap.song_ok
            } else {
                match (&song, &l.snap.inst_id) {
                    (None, _) => true,
                    (Some(s), Some(id)) => {
                        let st = self.app.state::<AppState>();
                        st.snapshot().inst(id).map(|i| session::find_song(&i, &s.id).is_some()).unwrap_or(false)
                    }
                    _ => false,
                }
            };
            l.snap.song_ok = song_ok;
            if phase == "launch" && !session.is_empty() && l.launched_session != session {
                l.launched_session = session.clone();
                if let (Some(s), Some(inst)) = (song.clone(), l.snap.inst_id.clone()) {
                    let role = my_role.unwrap_or_else(|| "bf".into());
                    launch = Some((inst, session.clone(), mode.clone(), role));
                    let _ = s;
                }
            }
            if go && !session.is_empty() && l.go_written != session {
                l.go_written = session.clone();
                if let Some(inst) = l.snap.inst_id.clone() {
                    go_now = Some((inst, session.clone()));
                }
            }
        }
        if let Some((inst, session, mode, role)) = launch {
            let song = { lock(&self.inner).remote_song.clone() };
            if let Some(song) = song {
                self.spawn_launch(inst, session, mode, role, song);
            }
        }
        if let Some((inst, session)) = go_now {
            let st = self.app.state::<AppState>();
            if let Some(i) = st.snapshot().inst(&inst) {
                let _ = session::write_go(&i, &session, 2.5);
            }
        }
        self.push();
        self.write_opp_local();
    }

    fn spawn_launch(&self, inst: String, session_id: String, mode: String, role: String, song: SongEntry) {
        let st = self.app.state::<AppState>();
        let Some(i) = st.snapshot().inst(&inst).cloned() else { return };
        let kind = session::kind_of(&i);
        let cfg = session::SessionFile {
            v: 1,
            id: session_id,
            mode: mode.clone(),
            role: role.clone(),
            multi: true,
            auto_start: matches!(kind, session::Kind::Cne | session::Kind::PsychOld | session::Kind::PsychNew | session::Kind::Nmv),
            opponent_mode: role == "opp",
            song_key: song.name.clone(),
            song_display: song.display.clone(),
            song_name: song.name.clone(),
            diff: song.diff.clone(),
            diff_index: song.diff_index,
            folder: song.folder.clone(),
        };
        let app = self.app.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(e) = crate::game::play_session(app.clone(), inst, Some(cfg)).await {
                eprintln!("session launch error: {e}");
                let _ = app.emit("lobby:error", e);
            }
        });
    }

    fn write_opp_local(&self) {
        let (inst, you, session, mode, players) = {
            let l = lock(&self.inner);
            let role = l.snap.role.as_deref().unwrap_or("");
            if role == "host" {
                (l.snap.inst_id.clone(), l.snap.my_id.unwrap_or(0), l.session.clone(), l.mode.clone(), l.snap.players.clone())
            } else if role == "guest" {
                (l.snap.inst_id.clone(), l.snap.my_id.unwrap_or(u64::MAX), l.session.clone(), l.remote_mode.clone(), l.remote_players.clone())
            } else {
                return;
            }
        };
        let Some(inst) = inst else { return };
        let st = self.app.state::<AppState>();
        let Some(i) = st.snapshot().inst(&inst).cloned() else { return };
        let others: Vec<Value> = players
            .iter()
            .filter(|p| p.id != you)
            .map(|p| {
                let live = p.live.clone().unwrap_or_default();
                json!({
                    "id": p.id, "name": p.name, "role": p.role, "keys": live.keys,
                    "score": live.score, "misses": live.misses, "acc": live.acc,
                    "result": p.result,
                })
            })
            .collect();
        let first = others.first().cloned().unwrap_or(Value::Null);
        let legacy_score = first["score"].as_i64().unwrap_or(0);
        let legacy_misses = first["misses"].as_i64().unwrap_or(0);
        let legacy_acc = first["acc"].as_f64().unwrap_or(0.0);
        let legacy_keys = first["keys"].as_u64().unwrap_or(0);
        let legacy_name = first["name"].as_str().unwrap_or("").to_string();
        let legacy_role = first["role"].as_str().unwrap_or("").to_string();
        let v = json!({
            "id": session,
            "mode": mode,
            "players": others,
            "name": legacy_name,
            "role": legacy_role,
            "score": legacy_score,
            "misses": legacy_misses,
            "acc": legacy_acc,
            "keys": legacy_keys,
        });
        crate::game::write_opp_data(&i, &v);
    }

    /* ---------- messages ---------- */

    fn msg(self: &Arc<Self>, m: Value, gen: u64, conn: u64, is_guest: bool) -> bool {
        let t = m["t"].as_str().unwrap_or("").to_string();
        if is_guest {
            // гость принимает сообщения от хоста
            match t.as_str() {
                "hello" => {
                    if m["v"].as_i64() != Some(VER) {
                        self.fail(gen, "Разные версии лаунчера у игроков");
                        return false;
                    }
                    return true;
                }
                "room" => {
                    if m["v"].as_i64() != Some(VER) {
                        self.fail(gen, "Разные версии лаунчера у игроков");
                        return false;
                    }
                    let gen_ok = lock(&self.inner).gen == gen;
                    if !gen_ok {
                        return false;
                    }
                    self.apply_room(&m);
                    return true;
                }
                _ => return true,
            }
        }
        // хост принимает сообщения от гостя
        match t.as_str() {
            "hello" => {
                if m["v"].as_i64() != Some(VER) {
                    {
                        let mut l = lock(&self.inner);
                        if let Some(p) = l.peers.get_mut(&conn) {
                            p.info = None;
                        }
                        if let Some(p) = l.peers.remove(&conn) {
                            drop(p);
                        }
                    }
                    let _ = self.app.emit("lobby:error", "Разные версии лаунчера у игроков");
                    let _ = self.app.emit("toast", json!({ "text": "Разные версии лаунчера у игроков" }));
                    return false;
                }
                {
                    let mut l = lock(&self.inner);
                    if l.gen != gen {
                        return false;
                    }
                    if let Some(p) = l.peers.get_mut(&conn) {
                        p.info = Some(info_from(&m));
                    }
                }
                self.host_refresh();
            }
            "ready" => {
                {
                    let mut l = lock(&self.inner);
                    if let Some(p) = l.peers.get_mut(&conn) {
                        p.ready = m["on"].as_bool().unwrap_or(false);
                    }
                }
                self.host_refresh();
            }
            "live" => {
                {
                    let mut l = lock(&self.inner);
                    if let Some(p) = l.peers.get_mut(&conn) {
                        p.live = Some(live_from(&m));
                    }
                }
                self.host_refresh();
            }
            "result" => {
                {
                    let mut l = lock(&self.inner);
                    if let Some(p) = l.peers.get_mut(&conn) {
                        p.result = Some(result_from(&m));
                    }
                }
                self.host_maybe_results();
                self.host_refresh();
            }
            "game_ready" => {
                {
                    let mut l = lock(&self.inner);
                    if l.phase == "playing" {
                        return true;
                    }
                    if let Some(p) = l.peers.get_mut(&conn) {
                        p.game_ready = true;
                    }
                }
                if self.host_all_game_ready() {
                    self.host_go();
                } else {
                    self.host_refresh();
                }
            }
            _ => {}
        }
        true
    }

    /* ---------- commands from launcher ---------- */

    pub fn set_ready(&self, on: bool) {
        let role = lock(&self.inner).snap.role.clone();
        match role.as_deref() {
            Some("host") => {
                {
                    let mut l = lock(&self.inner);
                    l.host_ready = on;
                    l.snap.my_ready = on;
                }
                self.host_refresh();
            }
            Some("guest") => {
                {
                    let mut l = lock(&self.inner);
                    l.my_ready = on;
                    l.snap.my_ready = on;
                }
                self.send_up(json!({ "t": "ready", "on": on }));
                self.push();
            }
            _ => {}
        }
    }

    pub fn set_room(&self, mode: Option<String>, metric: Option<String>, host_role: Option<String>, song: Option<Option<SongEntry>>) -> Result<(), String> {
        {
            let mut l = lock(&self.inner);
            if l.snap.role.as_deref() != Some("host") {
                return Err("Менять настройки может только хост".into());
            }
            if l.phase != "lobby" && l.phase != "results" {
                return Err("Игра уже идёт".into());
            }
            if let Some(m) = mode {
                if !["normal", "duel"].contains(&m.as_str()) {
                    return Err("Неизвестный режим".into());
                }
                if m == "duel" && l.peers.values().filter(|p| p.info.is_some()).count() + 1 > 2 {
                    return Err("В дуэли может играть только 2 игрока".into());
                }
                l.mode = m;
            }
            if let Some(m) = metric {
                if !["score", "accuracy", "misses"].contains(&m.as_str()) {
                    return Err("Неизвестный критерий победы".into());
                }
                l.metric = m;
            }
            if let Some(r) = host_role {
                if !["bf", "opp"].contains(&r.as_str()) {
                    return Err("Неизвестная роль".into());
                }
                l.host_role = r;
            }
            if let Some(s) = song {
                l.song = s;
            }
            if l.phase == "results" {
                // смена настроек после раунда возвращает в лобби
                l.phase = "lobby".into();
                l.host_result = None;
                l.host_live = None;
                l.host_game_ready = false;
                for p in l.peers.values_mut() {
                    p.result = None;
                    p.live = None;
                    p.game_ready = false;
                }
                l.session.clear();
                l.go = false;
            }
        }
        self.host_refresh();
        Ok(())
    }

    pub fn reset_round(&self) -> Result<(), String> {
        {
            let mut l = lock(&self.inner);
            if l.snap.role.as_deref() != Some("host") {
                return Err("Только хост может начать новый раунд".into());
            }
            l.phase = "lobby".into();
            l.go = false;
            l.session.clear();
            l.host_live = None;
            l.host_result = None;
            l.host_game_ready = false;
            l.host_ready = false;
            for p in l.peers.values_mut() {
                p.live = None;
                p.result = None;
                p.game_ready = false;
                p.ready = false;
            }
        }
        self.host_refresh();
        Ok(())
    }

    pub fn start_match(&self) -> Result<(), String> {
        let (inst, session_id, mode, role, song) = {
            let mut l = lock(&self.inner);
            if l.snap.role.as_deref() != Some("host") {
                return Err("Начать игру может только хост".into());
            }
            if l.phase != "lobby" && l.phase != "results" {
                return Err("Игра уже запускается".into());
            }
            let connected: Vec<&PeerConn> = l.peers.values().filter(|p| p.info.is_some()).collect();
            let total = 1 + connected.len();
            if total < 2 {
                return Err("Нужно хотя бы 2 игрока".into());
            }
            if l.mode == "duel" && total != 2 {
                return Err("В дуэли должно быть ровно 2 игрока".into());
            }
            if total > MAX_PLAYERS {
                return Err("Слишком много игроков".into());
            }
            if !l.host_ready || connected.iter().any(|p| !p.ready) {
                return Err("Не все игроки готовы".into());
            }
            let Some(song) = l.song.clone() else {
                return Err("Хост не выбрал песню".into());
            };
            let Some(inst) = l.snap.inst_id.clone() else {
                return Err("Сборка не выбрана".into());
            };
            let sid = session::session_stamp();
            l.session = sid.clone();
            l.phase = "launch".into();
            l.go = false;
            l.go_written.clear();
            l.launched_session = sid.clone();
            l.host_live = None;
            l.host_result = None;
            l.host_game_ready = false;
            for p in l.peers.values_mut() {
                p.live = None;
                p.result = None;
                p.game_ready = false;
            }
            let role = if l.mode == "duel" { l.host_role.clone() } else { "bf".into() };
            (inst, sid, l.mode.clone(), role, song)
        };
        // локальный запуск
        let st = self.app.state::<AppState>();
        let Some(i) = st.snapshot().inst(&inst).cloned() else { return Err("Сборка не найдена".into()) };
        let kind = session::kind_of(&i);
        let cfg = session::SessionFile {
            v: 1,
            id: session_id.clone(),
            mode: mode.clone(),
            role: role.clone(),
            multi: true,
            auto_start: matches!(kind, session::Kind::Cne | session::Kind::PsychOld | session::Kind::PsychNew | session::Kind::Nmv),
            opponent_mode: role == "opp",
            song_key: song.name.clone(),
            song_display: song.display.clone(),
            song_name: song.name.clone(),
            diff: song.diff.clone(),
            diff_index: song.diff_index,
            folder: song.folder.clone(),
        };
        {
            let mut l = lock(&self.inner);
            l.phase = "launch".into();
        }
        self.host_refresh();
        let app = self.app.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(e) = crate::game::play_session(app.clone(), inst, Some(cfg)).await {
                eprintln!("session launch error: {e}");
                let _ = app.emit("lobby:error", e);
                let lobby = app.state::<AppState>().lobby.clone();
                let mut l = lock(&lobby.inner);
                l.phase = "lobby".into();
                l.snap.phase = "lobby".into();
                l.snap.error = "Не удалось запустить игру".into();
                drop(l);
                lobby.host_refresh();
            }
        });
        Ok(())
    }

    pub fn send_local_live(&self, session: &str, d: Live) {
        let role = lock(&self.inner).snap.role.clone();
        match role.as_deref() {
            Some("host") => {
                {
                    let mut l = lock(&self.inner);
                    if l.phase != "playing" || l.session != session {
                        return;
                    }
                    if l.host_live.as_ref() == Some(&d) {
                        return;
                    }
                    l.host_live = Some(d);
                }
                self.host_refresh();
            }
            Some("guest") => {
                {
                    let l = lock(&self.inner);
                    if !(l.phase == "playing" || l.remote_phase == "playing") || l.remote_session != session {
                        return;
                    }
                }
                self.send_up(json!({ "t": "live", "session": session, "score": d.score, "misses": d.misses, "acc": d.acc, "keys": d.keys }));
            }
            _ => {}
        }
    }

    pub fn send_local_result(&self, session: &str, r: PlayerResult) {
        let role = lock(&self.inner).snap.role.clone();
        match role.as_deref() {
            Some("host") => {
                {
                    let mut l = lock(&self.inner);
                    if l.session != session || l.phase == "results" || l.phase == "lobby" {
                        return;
                    }
                    if l.host_result.is_some() {
                        return;
                    }
                    l.host_result = Some(r);
                }
                self.host_maybe_results();
                self.host_refresh();
            }
            Some("guest") => {
                {
                    let mut l = lock(&self.inner);
                    if l.remote_session != session || l.my_result.is_some() {
                        return;
                    }
                    l.my_result = Some(r.clone());
                }
                self.send_up(json!({ "t": "result", "session": session, "score": r.score, "misses": r.misses, "acc": r.acc, "failed": r.failed }));
            }
            _ => {}
        }
    }

    pub fn mark_game_ready(&self) {
        let role = lock(&self.inner).snap.role.clone();
        match role.as_deref() {
            Some("host") => {
                let session = {
                    let mut l = lock(&self.inner);
                    if l.phase != "launch" || l.host_game_ready {
                        return;
                    }
                    l.host_game_ready = true;
                    l.session.clone()
                };
                let _ = session;
                if self.host_all_game_ready() {
                    self.host_go();
                } else {
                    self.host_refresh();
                }
            }
            Some("guest") => {
                let session = {
                    let mut l = lock(&self.inner);
                    if l.my_game_ready || l.remote_phase != "launch" {
                        return;
                    }
                    l.my_game_ready = true;
                    l.remote_session.clone()
                };
                self.send_up(json!({ "t": "game_ready", "session": session }));
                self.push();
            }
            _ => {}
        }
    }

    pub fn update_me(&self, me: PlayerInfo) {
        let role = lock(&self.inner).snap.role.clone();
        {
            let mut l = lock(&self.inner);
            l.snap.me = Some(me.clone());
        }
        if role.as_deref() == Some("guest") {
            self.send_up(Self::hello_json(&me));
        }
        if role.as_deref() == Some("host") {
            self.host_refresh();
        } else {
            self.push();
        }
    }


}
