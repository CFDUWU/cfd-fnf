//! Сессии запуска: поиск песен, авто-старт выбранной песни, opponent-mode,
//! временные файлы синхронизации для мультиплеера.
use crate::state::{now_ms, Instance};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

fn kind_cache() -> &'static Mutex<HashMap<PathBuf, Kind>> {
    static C: OnceLock<Mutex<HashMap<PathBuf, Kind>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

pub const SESSION_FILE: &str = "session.json";
pub const SESSION_GO: &str = "session_go.json";
pub const SESSION_READY: &str = "session_ready.json";
pub const LIVE_FILE: &str = "live.json";
pub const OPP_FILE: &str = "opp.json";
pub const RESULT_FILE: &str = "match_result.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Cne,
    PsychOld,
    PsychNew,
    Nmv,
    Unsupported,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SongEntry {
    pub id: String,
    /// Внутреннее имя для движка (CNE — папка песни, Psych — название из чарта)
    pub name: String,
    pub display: String,
    pub diff: String,
    #[serde(default)]
    pub diff_index: i64,
    #[serde(default)]
    pub folder: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct SessionFile {
    pub v: i64,
    pub id: String,
    /// normal | duel | opponent
    pub mode: String,
    /// bf | opp — за кого играет этот игрок
    pub role: String,
    pub multi: bool,
    pub auto_start: bool,
    pub opponent_mode: bool,
    pub song_key: String,
    pub song_display: String,
    pub song_name: String,
    pub diff: String,
    pub diff_index: i64,
    pub folder: String,
}

/// Движок сборки для целей сессий/мультиплеера.
pub fn kind_of(i: &Instance) -> Kind {
    let dir = i.dir();
    if let Ok(c) = kind_cache().lock() {
        if let Some(k) = c.get(&dir) {
            return *k;
        }
    }
    let engine = i
        .mods
        .iter()
        .find(|m| m.standalone)
        .and_then(|m| m.game_engine.as_deref())
        .unwrap_or(&i.engine);
    let result = if engine == "Codename Engine" {
        Kind::Cne
    } else if engine == "V-Slice" {
        Kind::Unsupported
    } else if let Some(exe) = crate::engines::find_exe(&dir) {
        // Nightmare Vision (VS Impostor Legacy) — отдельный движок со своими скриптами
        if crate::game::file_has_markers(&exe, &[b"funkin.scripts.FunkinScript", b"NMV_VERSION"]) {
            Kind::Nmv
        } else if engine == "Psych Engine" {
            if dir.join("assets").join("shared").join("data").is_dir() || dir.join("assets").join("shared").join("weeks").is_dir() {
                Kind::PsychNew
            } else {
                Kind::PsychOld
            }
        } else if (dir.join("assets").join("shared").join("data").is_dir() || dir.join("assets").join("shared").join("weeks").is_dir())
            && dir.join("mods").is_dir()
        {
            Kind::PsychNew
        } else {
            Kind::Unsupported
        }
    } else if engine == "Psych Engine" {
        if dir.join("assets").join("shared").join("data").is_dir() || dir.join("assets").join("shared").join("weeks").is_dir() {
            Kind::PsychNew
        } else {
            Kind::PsychOld
        }
    } else {
        Kind::Unsupported
    };
    if let Ok(mut c) = kind_cache().lock() {
        c.insert(dir, result);
    }
    result
}


/// Как Paths.formatToSongPath в Psych.
pub fn format_song_path(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_whitespace() || "~&;:<>#".contains(c) {
            out.push('-');
        } else if ".,'\"%?!".contains(c) {
            // drop
        } else {
            out.push(c.to_ascii_lowercase());
        }
    }
    out.trim().to_string()
}

fn read_json(path: &Path) -> Option<Value> {
    let txt = fs::read_to_string(path).ok()?;
    let txt = txt.trim_start_matches('\u{feff}');
    serde_json::from_str::<Value>(txt).ok()
}

fn unwrap_song<'a>(v: &'a Value) -> &'a Value {
    match v.get("song") {
        Some(s) if s.is_object() => s,
        _ => v,
    }
}

fn diff_from_suffix(suffix: &str) -> (String, i64) {
    let s = suffix.trim_start_matches('-').to_lowercase();
    if s.is_empty() || s == "normal" {
        ("normal".into(), 1)
    } else if s == "easy" {
        ("easy".into(), 0)
    } else if s == "hard" {
        ("hard".into(), 2)
    } else {
        (s, 1)
    }
}

fn add_entry(out: &mut Vec<SongEntry>, seen: &mut HashSet<String>, e: SongEntry) {
    if e.name.is_empty() || e.diff.is_empty() {
        return;
    }
    if seen.insert(e.id.clone()) {
        out.push(e);
    }
}

fn scan_psych_data_root(root: &Path, mod_folder: &str, out: &mut Vec<SongEntry>, seen: &mut HashSet<String>) {
    let Ok(rd) = fs::read_dir(root) else { return };
    let mut dirs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    dirs.sort();
    for dir in dirs {
        let folder = dir.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
        if folder.is_empty() || folder.starts_with('.') {
            continue;
        }
        let low = folder.to_lowercase();
        if matches!(low.as_str(), "events" | "characters" | "stages" | "weeks" | "dialogue" | "notetypes" | "noteskins" | "pets" | "config" | "songs") {
            continue;
        }
        let Ok(files) = fs::read_dir(&dir) else { continue };
        let mut charts: Vec<(String, PathBuf)> = vec![];
        for f in files.flatten() {
            let p = f.path();
            if !p.is_file() {
                continue;
            }
            let fname = f.file_name().to_string_lossy().to_string();
            let Some(stem) = fname.strip_suffix(".json") else { continue };
            if stem == "events" || !stem.starts_with(&folder) {
                continue;
            }
            let rest = &stem[folder.len()..];
            let suffix = if rest.is_empty() {
                String::new()
            } else if let Some(s) = rest.strip_prefix('-') {
                s.to_string()
            } else {
                continue;
            };
            charts.push((suffix, p));
        }
        charts.sort_by(|a, b| a.0.cmp(&b.0));
        for (suffix, path) in charts {
            let Some(j) = read_json(&path) else { continue };
            let song = unwrap_song(&j);
            let title = song["song"].as_str().filter(|s| !s.trim().is_empty()).map(str::to_string).unwrap_or_else(|| folder.clone());
            let (diff, diff_index) = diff_from_suffix(&suffix);
            let id = format!("psych|{}|{}", format_song_path(&title), diff);
            add_entry(
                out,
                seen,
                SongEntry {
                    id,
                    name: title.clone(),
                    display: title,
                    diff,
                    diff_index,
                    folder: mod_folder.to_string(),
                },
            );
        }
    }
}

fn scan_cne_songs(inst: &Path, out: &mut Vec<SongEntry>, seen: &mut HashSet<String>) {
    let mut roots: Vec<(PathBuf, String)> = vec![(inst.join("assets").join("songs"), String::new())];
    if let Ok(rd) = fs::read_dir(inst.join("mods")) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if let Some(name) = p.file_name().map(|x| x.to_string_lossy().to_string()) {
                    let s = p.join("songs");
                    if s.is_dir() {
                        roots.push((s, name));
                    }
                }
            }
        }
    }
    for (root, folder) in roots {
        let Ok(rd) = fs::read_dir(&root) else { continue };
        let mut dirs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        dirs.sort();
        for dir in dirs {
            let song = dir.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
            if song.starts_with('.') {
                continue;
            }
            let charts = dir.join("charts");
            let Ok(cr) = fs::read_dir(&charts) else { continue };
            let mut diffs: Vec<String> = vec![];
            for f in cr.flatten() {
                let p = f.path();
                if !p.is_file() {
                    continue;
                }
                let fname = f.file_name().to_string_lossy().to_string();
                if let Some(stem) = fname.strip_suffix(".json") {
                    diffs.push(stem.to_lowercase());
                }
            }
            diffs.sort_by_key(|d| match d.as_str() {
                "easy" => 0,
                "normal" => 1,
                "hard" => 2,
                _ => 9,
            });
            let display = read_json(&dir.join("meta.json"))
                .and_then(|m| m["displayName"].as_str().map(str::to_string))
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| song.clone());
            for (idx, d) in diffs.into_iter().enumerate() {
                let id = format!("cne|{}|{}", song.to_lowercase(), d);
                add_entry(
                    out,
                    seen,
                    SongEntry {
                        id,
                        name: song.clone(),
                        display: display.clone(),
                        diff: d,
                        diff_index: idx as i64,
                        folder: folder.clone(),
                    },
                );
            }
        }
    }
}

fn scan_nmv_songs(inst: &Path, out: &mut Vec<SongEntry>, seen: &mut HashSet<String>) {
    let mut roots: Vec<PathBuf> = vec![inst.join("assets").join("songs")];
    if let Ok(rd) = fs::read_dir(inst.join("mods")) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                let s = p.join("songs");
                if s.is_dir() {
                    roots.push(s);
                }
            }
        }
    }
    for root in roots {
        let Ok(rd) = fs::read_dir(&root) else { continue };
        let mut dirs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        dirs.sort();
        for dir in dirs {
            let song_dir = dir.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
            let data = dir.join("data");
            let Ok(files) = fs::read_dir(&data) else { continue };
            let mut charts: Vec<(String, PathBuf)> = vec![];
            for f in files.flatten() {
                let p = f.path();
                if !p.is_file() {
                    continue;
                }
                let fname = f.file_name().to_string_lossy().to_string();
                if fname == "events.json" {
                    continue;
                }
                if let Some(stem) = fname.strip_suffix(".json") {
                    charts.push((stem.to_lowercase(), p));
                }
            }
            charts.sort_by(|a, b| a.0.cmp(&b.0));
            for (idx, (diff, path)) in charts.into_iter().enumerate() {
                let Some(j) = read_json(&path) else { continue };
                let song = unwrap_song(&j);
                let display = song["song"].as_str().filter(|s| !s.trim().is_empty()).map(str::to_string).unwrap_or_else(|| song_dir.clone());
                let id = format!("nmv|{}|{}", format_song_path(&song_dir), diff);
                add_entry(
                    out,
                    seen,
                    SongEntry {
                        id,
                        name: display.clone(),
                        display,
                        diff,
                        diff_index: idx as i64,
                        folder: String::new(),
                    },
                );
            }
        }
    }
}

pub fn list_songs(i: &Instance) -> Vec<SongEntry> {
    let dir = i.dir();
    let kind = kind_of(i);
    let mut out = vec![];
    let mut seen = HashSet::new();
    match kind {
        Kind::Cne => scan_cne_songs(&dir, &mut out, &mut seen),
        Kind::PsychOld | Kind::PsychNew => {
            if kind == Kind::PsychNew {
                scan_psych_data_root(&dir.join("assets").join("shared").join("data"), "", &mut out, &mut seen);
            } else {
                scan_psych_data_root(&dir.join("assets").join("data"), "", &mut out, &mut seen);
            }
            if dir.join("mods").join("data").is_dir() {
                scan_psych_data_root(&dir.join("mods").join("data"), "", &mut out, &mut seen);
            }
            if let Ok(rd) = fs::read_dir(dir.join("mods")) {
                for e in rd.flatten() {
                    let p = e.path();
                    if !p.is_dir() {
                        continue;
                    }
                    let name = e.file_name().to_string_lossy().to_string();
                    let low = name.to_lowercase();
                    if low.starts_with('.') || matches!(low.as_str(), "data" | "scripts" | "songs" | "cfd_scores" | "__macosx") {
                        continue;
                    }
                    let d = p.join("data");
                    if d.is_dir() {
                        scan_psych_data_root(&d, &name, &mut out, &mut seen);
                    }
                }
            }
        }
        Kind::Nmv => scan_nmv_songs(&dir, &mut out, &mut seen),
        Kind::Unsupported => {}
    }
    out.sort_by(|a, b| {
        a.display
            .to_lowercase()
            .cmp(&b.display.to_lowercase())
            .then(a.diff_index.cmp(&b.diff_index))
            .then(a.diff.cmp(&b.diff))
    });
    out
}

pub fn find_song(i: &Instance, id: &str) -> Option<SongEntry> {
    list_songs(i).into_iter().find(|s| s.id == id)
}

/* ---------- Файлы сессии ---------- */

pub fn score_dir(i: &Instance) -> PathBuf {
    i.score_root()
}

pub fn write_session(i: &Instance, cfg: &SessionFile) -> std::io::Result<()> {
    let d = score_dir(i);
    fs::create_dir_all(&d)?;
    fs::write(d.join(SESSION_FILE), serde_json::to_string(cfg).unwrap())
}

pub fn read_session(i: &Instance) -> Option<SessionFile> {
    let txt = fs::read_to_string(score_dir(i).join(SESSION_FILE)).ok()?;
    serde_json::from_str(&txt).ok()
}

pub fn write_go(i: &Instance, session: &str, delay: f64) -> std::io::Result<()> {
    let d = score_dir(i);
    fs::create_dir_all(&d)?;
    fs::write(d.join(SESSION_GO), json!({ "id": session, "delay": delay }).to_string())
}

pub fn remove_runtime_files(i: &Instance) {
    let d = score_dir(i);
    for f in [SESSION_FILE, SESSION_GO, SESSION_READY, LIVE_FILE, OPP_FILE, RESULT_FILE] {
        let _ = fs::remove_file(d.join(f));
    }
}

/* ---------- opponent-mode: временное переворачивание чартов ---------- */

const OPP_SUFFIX: &str = ".cfd_opp_orig";
const OPP_MANIFEST: &str = "cfd_opp_restore.json";

fn transform_chart_file(path: &Path, manifest: &mut Vec<String>, base: &Path) -> bool {
    let Some(mut v) = read_json(path) else { return false };
    let obj = match v.get_mut("song") {
        Some(s) if s.is_object() => s,
        _ => &mut v,
    };
    let notes_ok = obj
        .get("notes")
        .and_then(|n| n.as_array())
        .map(|a| a.iter().any(|s| s.get("mustHitSection").is_some()))
        .unwrap_or(false);
    if !notes_ok {
        return false;
    }
    let p1 = obj.get("player1").and_then(|x| x.as_str()).map(str::to_string);
    let p2 = obj.get("player2").and_then(|x| x.as_str()).map(str::to_string);
    if let (Some(a), Some(b)) = (p1, p2) {
        obj["player1"] = json!(b);
        obj["player2"] = json!(a);
    }
    let psych_v1 = obj
        .get("format")
        .and_then(|x| x.as_str())
        .map(|f| f.starts_with("psych_v1"))
        .unwrap_or(false);
    if let Some(secs) = obj.get_mut("notes").and_then(|n| n.as_array_mut()) {
        for sec in secs.iter_mut() {
            if let Some(m) = sec.get_mut("mustHitSection") {
                if let Some(b) = m.as_bool() {
                    *m = json!(!b);
                }
            }
            if psych_v1 {
                if let Some(arr) = sec.get_mut("sectionNotes").and_then(|n| n.as_array_mut()) {
                    for n in arr.iter_mut() {
                        if let Some(a) = n.as_array_mut() {
                            if a.len() > 1 {
                                if let Some(lane) = a[1].as_i64() {
                                    if (0..8).contains(&lane) {
                                        a[1] = json!(if lane < 4 { lane + 4 } else { lane - 4 });
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    let backup = PathBuf::from(format!("{}{}", path.to_string_lossy(), OPP_SUFFIX));
    if fs::rename(path, &backup).is_err() {
        return false;
    }
    let write_ok = fs::write(path, serde_json::to_string(&v).unwrap_or_default()).is_ok();
    if !write_ok {
        let _ = fs::remove_file(path);
        let _ = fs::rename(&backup, path);
        return false;
    }
    if let Ok(rel) = path.strip_prefix(base) {
        manifest.push(rel.to_string_lossy().replace('\\', "/"));
    }
    true
}

fn chart_files_for(kind: Kind, inst: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    let mut push_data_root = |root: PathBuf| {
        let Ok(rd) = fs::read_dir(&root) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if !p.is_dir() {
                continue;
            }
            let low = p.file_name().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            if matches!(low.as_str(), "events" | "characters" | "stages" | "weeks" | "dialogue" | "notetypes" | "noteskins" | "pets" | "config" | "songs") {
                continue;
            }
            if let Ok(files) = fs::read_dir(&p) {
                for f in files.flatten() {
                    let fp = f.path();
                    if fp.is_file() && fp.extension().map(|x| x == "json").unwrap_or(false) {
                        out.push(fp);
                    }
                }
            }
        }
    };
    match kind {
        Kind::PsychOld => {
            push_data_root(inst.join("assets").join("data"));
            push_data_root(inst.join("mods").join("data"));
            if let Ok(rd) = fs::read_dir(inst.join("mods")) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        let low = e.file_name().to_string_lossy().to_lowercase();
                        if low.starts_with('.') || matches!(low.as_str(), "data" | "scripts" | "songs" | "cfd_scores" | "__macosx") {
                            continue;
                        }
                        push_data_root(p.join("data"));
                    }
                }
            }
        }
        Kind::PsychNew => {
            push_data_root(inst.join("assets").join("shared").join("data"));
            push_data_root(inst.join("mods").join("data"));
            if let Ok(rd) = fs::read_dir(inst.join("mods")) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        let low = e.file_name().to_string_lossy().to_lowercase();
                        if low.starts_with('.') || matches!(low.as_str(), "data" | "scripts" | "songs" | "cfd_scores" | "__macosx") {
                            continue;
                        }
                        push_data_root(p.join("data"));
                    }
                }
            }
        }
        Kind::Nmv => {
            let mut add_songs = |root: PathBuf| {
                let Ok(rd) = fs::read_dir(&root) else { return };
                for e in rd.flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        if let Ok(files) = fs::read_dir(p.join("data")) {
                            for f in files.flatten() {
                                let fp = f.path();
                                if fp.is_file() && fp.extension().map(|x| x == "json").unwrap_or(false) {
                                    out.push(fp);
                                }
                            }
                        }
                    }
                }
            };
            add_songs(inst.join("assets").join("songs"));
            if let Ok(rd) = fs::read_dir(inst.join("mods")) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        add_songs(p.join("songs"));
                    }
                }
            }
        }
        Kind::Cne | Kind::Unsupported => {}
    }
    out
}

pub fn restore_opponent_charts(i: &Instance) {
    let base = i.dir();
    let mf = score_dir(i).join(OPP_MANIFEST);
    if let Some(v) = read_json(&mf) {
        if let Some(arr) = v.as_array() {
            for rel in arr.iter().filter_map(|x| x.as_str()) {
                let orig = base.join(rel);
                let backup = PathBuf::from(format!("{}{}", orig.to_string_lossy(), OPP_SUFFIX));
                if backup.exists() {
                    let _ = fs::remove_file(&orig);
                    let _ = fs::rename(&backup, &orig);
                }
            }
        }
        let _ = fs::remove_file(&mf);
    }
}

pub fn prepare_opponent_charts(i: &Instance) -> Result<(), String> {
    restore_opponent_charts(i);
    let kind = kind_of(i);
    // Psych со скриптами (Lua) и Nightmare Vision переключают управление на лету
    // в игровых скриптах: персонажи и чарты остаются на своих местах.
    if !matches!(kind, Kind::PsychOld | Kind::PsychNew) {
        return Ok(());
    }
    if crate::game::engine_score_capable_dir(&i.dir(), "Psych Engine") {
        return Ok(());
    }
    // Старые сборки Psych без Lua: другого способа включить opponent-mode нет,
    // поэтому для них остаётся запасной вариант с переворотом чарта.
    let base = i.dir();
    let mut manifest: Vec<String> = vec![];
    for f in chart_files_for(kind, &base) {
        transform_chart_file(&f, &mut manifest, &base);
    }
    let d = score_dir(i);
    let _ = fs::create_dir_all(&d);
    let _ = fs::write(d.join(OPP_MANIFEST), serde_json::to_string(&manifest).unwrap_or_default());
    Ok(())
}

/* ---------- временная неделя для авто-старта Psych ---------- */

#[derive(Serialize, Deserialize, Default)]
struct TmpManifest {
    created: Vec<String>,
    dirs: Vec<String>,
    modslist_path: Option<String>,
    modslist_backup: Option<String>,
}

const TMP_MANIFEST: &str = "cfd_tmp.json";
const AUTO_MOD: &str = "zzzz_cfd_auto";
const AUTO_WEEK: &str = "zzzz_cfd_auto";

fn make_week_json(kind: Kind, entry: &SongEntry) -> Value {
    let mut w = json!({
        "songs": [[entry.name, "bf", [146, 113, 253]]],
        "weekCharacters": ["bf", "bf", "gf"],
        "weekBackground": "stage",
        "weekBefore": "",
        "storyName": "CFD",
        "weekName": "CFD",
        "startUnlocked": true,
        "hideStoryMode": true,
        "hideFreeplay": false
    });
    if kind == Kind::PsychNew {
        w["difficulties"] = json!(entry.diff.to_lowercase());
    } else {
        w["freeplayColor"] = json!([146, 113, 253]);
    }
    w
}

fn modslist_update(path: &Path, put_last: Option<&str>, mf: &mut TmpManifest) -> Result<(), String> {
    let old = fs::read_to_string(path).ok();
    if mf.modslist_path.is_none() {
        mf.modslist_path = Some(path.to_string_lossy().into_owned());
        mf.modslist_backup = old.clone();
    }
    let mut lines: Vec<String> = old
        .unwrap_or_default()
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .filter(|l| !l.starts_with(&format!("{AUTO_MOD}|")) && !l.starts_with(&format!("{AUTO_WEEK}|")))
        .collect();
    if let Some(folder) = put_last {
        lines.retain(|l| !l.starts_with(&format!("{folder}|")));
        lines.push(format!("{folder}|1"));
    }
    fs::write(path, lines.join("\n")).map_err(|e| e.to_string())
}

pub fn restore_tmp(i: &Instance) {
    let base = i.dir();
    let mf_path = score_dir(i).join(TMP_MANIFEST);
    let Some(mf) = read_json(&mf_path).and_then(|v| serde_json::from_value::<TmpManifest>(v).ok()) else { return };
    for f in &mf.created {
        let _ = fs::remove_file(f);
    }
    for d in mf.dirs.iter().rev() {
        let _ = fs::remove_dir(d);
    }
    if let Some(p) = &mf.modslist_path {
        match &mf.modslist_backup {
            Some(txt) => {
                let _ = fs::write(p, txt);
            }
            None => {
                if let Ok(txt) = fs::read_to_string(p) {
                    let kept: Vec<&str> = txt.lines().filter(|l| !l.trim_start().starts_with(&format!("{AUTO_MOD}|"))).collect();
                    let _ = fs::write(p, kept.join("\n"));
                }
            }
        }
    }
    let _ = fs::remove_file(mf_path);
    let _ = base;
}

fn ensure_dir(dir: &Path, mf: &mut TmpManifest) -> Result<(), String> {
    if !dir.exists() {
        let mut cur = dir.to_path_buf();
        let mut missing = vec![];
        while !cur.exists() {
            missing.push(cur.clone());
            let Some(p) = cur.parent() else { break };
            cur = p.to_path_buf();
        }
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        for m in missing.into_iter().rev() {
            let s = m.to_string_lossy().into_owned();
            if !mf.dirs.contains(&s) {
                mf.dirs.push(s);
            }
        }
    }
    Ok(())
}

fn write_created(path: &Path, data: &[u8], mf: &mut TmpManifest) -> Result<(), String> {
    if let Some(p) = path.parent() {
        ensure_dir(p, mf)?;
    }
    if !path.exists() {
        mf.created.push(path.to_string_lossy().into_owned());
    }
    fs::write(path, data).map_err(|e| e.to_string())
}

pub fn prepare_auto_week(i: &Instance, kind: Kind, entry: &SongEntry) -> Result<(), String> {
    restore_tmp(i);
    let base = i.dir();
    let mut mf = TmpManifest::default();
    let week = serde_json::to_string_pretty(&make_week_json(kind, entry)).unwrap_or_default();
    let mut use_mod_folder: Option<String> = None;
    if kind == Kind::PsychNew && !entry.folder.is_empty() && base.join("mods").join(&entry.folder).is_dir() {
        use_mod_folder = Some(entry.folder.clone());
    } else if kind == Kind::PsychOld && !entry.folder.is_empty() && base.join("mods").join(&entry.folder).is_dir() {
        use_mod_folder = Some(entry.folder.clone());
    }
    let week_path = if let Some(folder) = use_mod_folder {
        let w = base.join("mods").join(&folder).join("weeks").join(format!("{AUTO_WEEK}.json"));
        write_created(&w, week.as_bytes(), &mut mf)?;
        if kind == Kind::PsychNew {
            modslist_update(&base.join("modsList.txt"), Some(&folder), &mut mf)?;
        }
        w
    } else {
        let mod_dir = base.join("mods").join(AUTO_MOD);
        if kind == Kind::PsychNew {
            write_created(
                &mod_dir.join("pack.json"),
                br#"{"name":"CFD Auto","description":"CFD session helper","restart":false,"runsGlobally":false,"color":[0,0,0]}"#,
                &mut mf,
            )?;
        }
        let w = mod_dir.join("weeks").join(format!("{AUTO_WEEK}.json"));
        write_created(&w, week.as_bytes(), &mut mf)?;
        if kind == Kind::PsychNew {
            modslist_update(&base.join("modsList.txt"), Some(AUTO_MOD), &mut mf)?;
        }
        w
    };
    let _ = week_path;
    let d = score_dir(i);
    let _ = fs::create_dir_all(&d);
    fs::write(d.join(TMP_MANIFEST), serde_json::to_string(&mf).unwrap_or_default()).map_err(|e| e.to_string())?;
    Ok(())
}

pub const KEY_LEFT_PNG: &[u8] = include_bytes!("../assets/multi/key_left.png");
pub const KEY_DOWN_PNG: &[u8] = include_bytes!("../assets/multi/key_down.png");
pub const KEY_UP_PNG: &[u8] = include_bytes!("../assets/multi/key_up.png");
pub const KEY_RIGHT_PNG: &[u8] = include_bytes!("../assets/multi/key_right.png");

/// Кладёт картинки стрелок для оверлея дуэли (Psych 0.4.x не умеет создавать текст из Lua).
pub fn install_multi_assets(i: &Instance) {
    if !matches!(kind_of(i), Kind::PsychOld | Kind::PsychNew) {
        return;
    }
    let dir = i.dir().join("mods").join("images");
    let _ = fs::create_dir_all(&dir);
    for (name, data) in [
        ("cfd_key_left.png", KEY_LEFT_PNG),
        ("cfd_key_down.png", KEY_DOWN_PNG),
        ("cfd_key_up.png", KEY_UP_PNG),
        ("cfd_key_right.png", KEY_RIGHT_PNG),
    ] {
        let p = dir.join(name);
        if !p.exists() {
            let _ = fs::write(p, data);
        }
    }
}

/// Полная очистка временных изменений сборки (чарты, неделя, session/go/live/opp/result).
pub fn cleanup_runtime(i: &Instance) {
    restore_opponent_charts(i);
    restore_tmp(i);
    remove_runtime_files(i);
}

/* ---------- эмуляция нажатий для навигации Psych ---------- */

#[cfg(windows)]
mod win_keys {
    type HWND = isize;
    type BOOL = i32;
    type DWORD = u32;
    type LPARAM = isize;

    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(cb: extern "system" fn(HWND, LPARAM) -> BOOL, lparam: LPARAM) -> BOOL;
        fn GetWindowThreadProcessId(hwnd: HWND, pid: *mut DWORD) -> DWORD;
        fn GetForegroundWindow() -> HWND;
        fn IsWindowVisible(hwnd: HWND) -> BOOL;
        fn ShowWindow(hwnd: HWND, cmd: i32) -> BOOL;
        fn SetForegroundWindow(hwnd: HWND) -> BOOL;
        fn BringWindowToTop(hwnd: HWND) -> BOOL;
        fn SetFocus(hwnd: HWND) -> HWND;
        fn AttachThreadInput(id_attach: DWORD, id_attach_to: DWORD, attach: BOOL) -> BOOL;
        fn MapVirtualKeyW(code: u32, map_type: u32) -> u32;
        fn keybd_event(vk: u8, scan: u8, flags: DWORD, extra: usize);
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThreadId() -> DWORD;
    }

    struct Search {
        pid: DWORD,
        found: HWND,
    }

    extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            let s = &mut *(lparam as *mut Search);
            let mut pid: DWORD = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == s.pid && IsWindowVisible(hwnd) != 0 {
                s.found = hwnd;
                return 0;
            }
        }
        1
    }

    pub fn find_window(pid: u32) -> Option<isize> {
        let mut s = Search { pid, found: 0 };
        unsafe {
            EnumWindows(enum_cb, &mut s as *mut Search as LPARAM);
        }
        if s.found != 0 { Some(s.found) } else { None }
    }

    pub fn focus(hwnd: isize) {
        unsafe {
            let fg = GetForegroundWindow();
            let fg_thread = if fg != 0 { GetWindowThreadProcessId(fg, std::ptr::null_mut()) } else { 0 };
            let target_thread = GetWindowThreadProcessId(hwnd, std::ptr::null_mut());
            let cur = GetCurrentThreadId();
            if fg_thread != 0 {
                AttachThreadInput(cur, fg_thread, 1);
            }
            if target_thread != 0 {
                AttachThreadInput(cur, target_thread, 1);
            }
            ShowWindow(hwnd, 9); // SW_RESTORE
            BringWindowToTop(hwnd);
            SetForegroundWindow(hwnd);
            SetFocus(hwnd);
            if target_thread != 0 {
                AttachThreadInput(cur, target_thread, 0);
            }
            if fg_thread != 0 {
                AttachThreadInput(cur, fg_thread, 0);
            }
        }
    }

    pub fn tap(vk: u8) {
        unsafe {
            let scan = MapVirtualKeyW(vk as u32, 0) as u8;
            let ext: u32 = if matches!(vk, 0x21..=0x28) { 1 } else { 0 }; // стрелки/Home/End — extended keys
            keybd_event(vk, scan, ext, 0);
            std::thread::sleep(std::time::Duration::from_millis(65));
            keybd_event(vk, scan, ext | 2, 0); // KEYEVENTF_KEYUP
            std::thread::sleep(std::time::Duration::from_millis(80));
        }
    }

    pub const VK_RETURN: u8 = 0x0D;
    pub const VK_DOWN: u8 = 0x28;
    pub const VK_UP: u8 = 0x26;
    pub const VK_LEFT: u8 = 0x25;
    pub const VK_RIGHT: u8 = 0x27;
}

    /// Навигация в Psych: Title -> MainMenu -> Freeplay -> последняя песня (наша временная неделя).
    pub async fn navigate_psych(pid: u32, kind: Kind, diff_index: i64) {
    #[cfg(windows)]
    {
        let mut hwnd = None;
        for _ in 0..150 {
            if let Some(h) = win_keys::find_window(pid) {
                hwnd = Some(h);
                break;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        let Some(h) = hwnd else { return };
        tokio::time::sleep(Duration::from_millis(600)).await;
        win_keys::focus(h);
        if kind == Kind::PsychNew {
            // загрузка + интро титульника
            tokio::time::sleep(Duration::from_millis(5000)).await;
            win_keys::focus(h);
            win_keys::tap(win_keys::VK_RETURN); // скип интро
            tokio::time::sleep(Duration::from_millis(850)).await;
            win_keys::tap(win_keys::VK_RETURN); // в главное меню (таймер 1с)
            tokio::time::sleep(Duration::from_millis(2400)).await;
            win_keys::tap(win_keys::VK_DOWN); // story -> freeplay
            tokio::time::sleep(Duration::from_millis(400)).await;
            win_keys::tap(win_keys::VK_RETURN);
            tokio::time::sleep(Duration::from_millis(2400)).await;
            win_keys::tap(win_keys::VK_UP); // с 0-й на последнюю песню (наша временная неделя)
            tokio::time::sleep(Duration::from_millis(400)).await;
            win_keys::tap(win_keys::VK_RETURN);
        } else {
            // Psych 0.4.x: титульник (1с таймер + интро)
            tokio::time::sleep(Duration::from_millis(3500)).await;
            win_keys::focus(h);
            win_keys::tap(win_keys::VK_RETURN); // скип интро
            tokio::time::sleep(Duration::from_millis(850)).await;
            win_keys::tap(win_keys::VK_RETURN); // в главное меню (таймер 1с)
            tokio::time::sleep(Duration::from_millis(2400)).await;
            win_keys::tap(win_keys::VK_DOWN); // story -> freeplay
            tokio::time::sleep(Duration::from_millis(400)).await;
            win_keys::tap(win_keys::VK_RETURN);
            tokio::time::sleep(Duration::from_millis(2100)).await;
            win_keys::tap(win_keys::VK_UP); // обернуться к последней песне
            tokio::time::sleep(Duration::from_millis(400)).await;
            // выбор сложности: 0 Easy, 1 Normal, 2 Hard (по умолчанию 1)
            match diff_index {
                0 => {
                    win_keys::tap(win_keys::VK_LEFT);
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
                2 => {
                    win_keys::tap(win_keys::VK_RIGHT);
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
                _ => {}
            }
            win_keys::tap(win_keys::VK_RETURN);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (pid, kind, diff_index);
    }
}


pub fn session_stamp() -> String {
    now_ms().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transforms_psych_v1_and_old() {
        let d = std::env::temp_dir().join(format!("cfd-session-test-{}", now_ms()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let f_old = d.join("old.json");
        fs::write(
            &f_old,
            r#"{"song":{"song":"Test","player1":"bf","player2":"dad","notes":[{"mustHitSection":false,"sectionNotes":[[0,0,0]]},{"mustHitSection":true,"sectionNotes":[[100,2,0]]}]}}"#,
        )
        .unwrap();
        let f_v1 = d.join("v1.json");
        fs::write(
            &f_v1,
            r#"{"song":{"song":"Test","format":"psych_v1_convert","player1":"bf","player2":"dad","notes":[{"mustHitSection":false,"sectionNotes":[[0,6,0]]},{"mustHitSection":true,"sectionNotes":[[100,2,0]]}]}}"#,
        )
        .unwrap();
        let mut mf = vec![];
        assert!(transform_chart_file(&f_old, &mut mf, &d));
        assert!(transform_chart_file(&f_v1, &mut mf, &d));
        let a: Value = serde_json::from_str(&fs::read_to_string(&f_old).unwrap()).unwrap();
        let s = &a["song"];
        assert_eq!(s["player1"], "dad");
        assert_eq!(s["player2"], "bf");
        assert_eq!(s["notes"][0]["mustHitSection"], true);
        assert_eq!(s["notes"][0]["sectionNotes"][0][1], 0);
        let b: Value = serde_json::from_str(&fs::read_to_string(&f_v1).unwrap()).unwrap();
        let s = &b["song"];
        assert_eq!(s["notes"][0]["mustHitSection"], true);
        assert_eq!(s["notes"][0]["sectionNotes"][0][1], 2);
        assert_eq!(s["notes"][1]["sectionNotes"][0][1], 6);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn song_path_matches_psych() {
        assert_eq!(format_song_path("Sussus Moogus"), "sussus-moogus");
        assert_eq!(format_song_path("Dad Battle!"), "dad-battle");
    }
}
