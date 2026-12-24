//! Состояние лаунчера (state.json) и общий AppState.
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

pub const COIN_STEP: i64 = 2500;
pub const MUSIC_PRICE: i64 = 400;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Keybinds {
    pub left: String,
    pub down: String,
    pub up: String,
    pub right: String,
    pub accept: String,
    pub back: String,
}
impl Default for Keybinds {
    fn default() -> Self {
        let s = |x: &str| x.to_string();
        Keybinds { left: s("A"), down: s("S"), up: s("W"), right: s("D"), accept: s("ENTER"), back: s("ESCAPE") }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub keybinds: Keybinds,
    pub games_dir: String,
    pub lang: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nick: Option<String>,
    /// id темы оформления (dark, amoled, light, ...)
    pub theme: String,
    /// свой цвет акцента (#rrggbb) или None — как в теме
    pub accent: Option<String>,
    /// имя файла обоев в папке data/wallpaper
    pub wallpaper: Option<String>,
    pub wallpaper_dim: i64,
    pub wallpaper_blur: i64,
    pub animations: bool,
    pub sfx: bool,
    pub update_check: bool,
    pub debug_log: bool,
    pub ui_scale: i64,
}
impl Default for Settings {
    fn default() -> Self {
        Settings {
            keybinds: Keybinds::default(),
            games_dir: String::new(),
            lang: "ru".into(),
            nick: None,
            theme: "dark".into(),
            accent: None,
            wallpaper: None,
            wallpaper_dim: 55,
            wallpaper_blur: 0,
            animations: true,
            sfx: true,
            update_check: true,
            debug_log: false,
            ui_scale: 100,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Compat {
    pub skins: bool,
    pub multi: bool,
    pub why: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Flags {
    pub skins: bool,
    pub multi: bool,
    pub score: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Mod {
    pub mod_id: i64,
    pub name: String,
    pub version: String,
    pub folder: String,
    pub compat: Compat,
    pub flags: Flags,
    /// отдельная игра со своим exe (не мод для движка из сборки)
    pub standalone: bool,
    /// суммарное время, проведённое в игре с этим модом (секунды)
    pub playtime: i64,
    /// движок отдельной игры, определённый по её файлам (например, Psych Engine)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game_engine: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Skin {
    #[serde(rename = "mod")]
    pub mod_folder: String,
    pub char: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Instance {
    pub id: String,
    pub name: String,
    pub engine: String,
    pub version: String,
    pub dir: String,
    pub playtime: i64,
    pub keybinds: Keybinds,
    pub mods: Vec<Mod>,
    pub skin: Option<Skin>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub engine_ready: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub engine_tag: Option<String>,
    /// последний запуск игры (мс), для сортировки библиотеки
    pub last_played: i64,
}
impl Instance {
    pub fn dir(&self) -> PathBuf {
        PathBuf::from(&self.dir)
    }
    pub fn mod_root(&self, m: &Mod) -> PathBuf {
        self.dir().join("mods").join(&m.folder)
    }
    /// Общая папка результатов для всей сборки: сюда пишут скрипты, отсюда читает лаунчер.
    /// Не зависит от мода: очки считаются и в сборке без модов, и в отдельной игре.
    pub fn score_root(&self) -> PathBuf {
        self.dir().join("cfd_scores")
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct SongStat {
    pub song: String,
    #[serde(rename = "mod")]
    pub mod_name: String,
    pub diff: String,
    pub best: i64,
    pub plays: i64,
    pub points: i64,
    pub inst: Option<String>,
    pub folder: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Stats {
    pub points: i64,
    pub songs: IndexMap<String, SongStat>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Wallet {
    pub spent: i64,
    pub bonus: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub file: String,
    pub source: String,
    pub unlocked: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Unlocks {
    pub skins: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Updates {
    pub last_check: String,
    pub seen: BTreeMap<String, String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct State {
    pub settings: Settings,
    pub instances: Vec<Instance>,
    pub stats: Stats,
    pub wallet: Wallet,
    pub music: Vec<Track>,
    pub unlocks: Unlocks,
    pub updates: Updates,
    /// Одноразовая миграция: включить подсчёт очков у уже установленных модов.
    #[serde(default)]
    pub score_v2: bool,
}

impl State {
    pub fn coins(&self) -> i64 {
        self.stats.points / COIN_STEP + self.wallet.bonus - self.wallet.spent
    }
    pub fn inst(&self, id: &str) -> Option<&Instance> {
        self.instances.iter().find(|i| i.id == id)
    }
    pub fn inst_mut(&mut self, id: &str) -> Option<&mut Instance> {
        self.instances.iter_mut().find(|i| i.id == id)
    }
}

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Как `Date.now().toString(36)`
pub fn base36(mut n: u64) -> String {
    if n == 0 {
        return "0".into();
    }
    let mut v = Vec::new();
    while n > 0 {
        v.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[(n % 36) as usize]);
        n /= 36;
    }
    v.reverse();
    String::from_utf8(v).unwrap()
}

/// Короткий уникальный id: время + 3 случайных символа
pub fn new_id() -> String {
    use rand::RngExt;
    let mut r = rand::rng();
    let tail: String = (0..3).map(|_| b"0123456789abcdefghijklmnopqrstuvwxyz"[r.random_range(0..36usize)] as char).collect();
    format!("{}{}", base36(now_ms() as u64), tail)
}

pub struct RunningGame {
    pub name: String,
}

pub struct AppState {
    pub data: PathBuf,
    state: Mutex<State>,
    pub running: Mutex<HashMap<String, RunningGame>>,
    pub last_run: Mutex<Option<(i64, i64)>>, // (очки, время мс)
    pub engine_locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    pub downloads: Arc<crate::downloads::Downloads>,
    pub lobby: Arc<crate::lobby::LobbyHandle>,
}

impl AppState {
    pub fn new(data: PathBuf, downloads: Arc<crate::downloads::Downloads>, lobby: Arc<crate::lobby::LobbyHandle>) -> Self {
        let st = load_from_disk(&data);
        AppState {
            data,
            state: Mutex::new(st),
            running: Mutex::new(HashMap::new()),
            last_run: Mutex::new(None),
            engine_locks: Mutex::new(HashMap::new()),
            downloads,
            lobby,
        }
    }

    pub fn snapshot(&self) -> State {
        lock(&self.state).clone()
    }

    /// Транзакция: меняем копию, на диск пишем атомарно, и только потом заменяем состояние в памяти.
    /// Если closure вернула ошибку — ничего не меняется (как `throw` до `save()` в старой версии).
    pub fn tx<R>(&self, f: impl FnOnce(&mut State) -> Result<R, String>) -> Result<R, String> {
        let mut g = lock(&self.state);
        let mut s = g.clone();
        let r = f(&mut s)?;
        save_to_disk(&self.data, &s)?;
        *g = s;
        Ok(r)
    }

    /// Транзакция, которая не может завершиться ошибкой логики (ошибка записи на диск всё равно возможна)
    pub fn update(&self, f: impl FnOnce(&mut State)) -> Result<State, String> {
        self.tx(|s| {
            f(s);
            Ok(s.clone())
        })
    }

    pub fn music_dir(&self) -> PathBuf {
        self.data.join("music")
    }
    pub fn songs_dir(&self) -> PathBuf {
        self.data.join("songs")
    }
    pub fn wallpaper_dir(&self) -> PathBuf {
        self.data.join("wallpaper")
    }
    pub fn engines_dir(&self) -> PathBuf {
        self.data.join("engines")
    }
}

fn state_file(data: &Path) -> PathBuf {
    data.join("state.json")
}

fn load_from_disk(data: &Path) -> State {
    let file = state_file(data);
    let mut st = match fs::read_to_string(&file) {
        Ok(txt) => match serde_json::from_str::<State>(&txt) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("state.json повреждён: {e}");
                let _ = fs::rename(&file, data.join("state.json.corrupt")); // не затираем повреждённый файл
                State::default()
            }
        },
        Err(_) => State::default(),
    };
    if st.settings.games_dir.is_empty() {
        st.settings.games_dir = data.join("instances").to_string_lossy().into_owned();
    }
    // старые отдельные игры: движок в state.json не был записан — определяем по файлам.
    // Заодно проверяем, умеет ли конкретная сборка Psych исполнять Lua-скрипты:
    // в очень старых версиях (0.2.x/0.3.x) их нет, и обещать подсчёт очков нельзя.
    let migrate_scores = !st.score_v2;
    for i in &mut st.instances {
        // Убираем служебную папку mods/images, если старая версия ошибочно записала её как мод.
        let ic = i.clone();
        i.mods.retain(|m| m.standalone || !crate::skins::is_helper_mod(&ic, m));
        let dir = PathBuf::from(&i.dir);
        let inst_engine = i.engine.clone();
        for m in &mut i.mods {
            if !m.standalone {
                continue;
            }
            if m.game_engine.is_none() {
                m.game_engine = crate::modpack::detect_game_engine(&dir).map(str::to_string);
            }
            m.flags.score = crate::game::engine_score_capable_dir(&dir, m.game_engine.as_deref().unwrap_or(""));
            m.flags.skins = false;
            m.flags.multi = false;
        }
        if migrate_scores {
            let capable = crate::game::engine_score_capable_dir(&dir, &inst_engine);
            for m in &mut i.mods {
                if !m.standalone {
                    m.flags.score = capable;
                }
            }
        }
    }
    st.score_v2 = true;
    st
}

fn save_to_disk(data: &Path, s: &State) -> Result<(), String> {
    fs::create_dir_all(data).map_err(|e| e.to_string())?;
    let file = state_file(data);
    let tmp = data.join("state.json.tmp");
    let json = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
    fs::write(&tmp, json).map_err(|e| format!("Не удалось сохранить состояние: {e}"))?;
    fs::rename(&tmp, &file).map_err(|e| format!("Не удалось сохранить состояние: {e}"))
}
