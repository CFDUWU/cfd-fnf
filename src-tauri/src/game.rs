//! Запуск игры, подсчёт очков, скрипты очков, мультиплеерный обмен счётом, проверка релизов движков.
use crate::state::{lock, now_ms, AppState, Instance, Mod, SongStat, State};
use crate::{engines, shop, skins};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;

/* ---------- Скрипты подсчёта очков ---------- */
const CNE_TPL: &str = include_str!("../scripts/score_cne.hx");
const CNE_TITLE_TPL: &str = include_str!("../scripts/cne_title.hx");
const CNE_FREEPLAY_TPL: &str = include_str!("../scripts/cne_freeplay.hx");
const NMV_TITLE_TPL: &str = include_str!("../scripts/nmv_title.hx");
const NMV_MULTI_TPL: &str = include_str!("../scripts/nmv_multi.hx");
const PSY_GLOBAL_TPL: &str = include_str!("../scripts/score_psych.lua");
const PSY_WRAP_TPL: &str = include_str!("../scripts/score_psych_wrap.lua");
const PSY_WRAP_MARK: &str = "CFD-SCORE-WRAPPER";

/// Путь для вставки в Lua/HScript: прямые слэши, при необходимости с завершающим `/`.
fn slash_path(p: &Path, trailing: bool) -> String {
    let mut s = p.to_string_lossy().replace('\\', "/");
    if trailing && !s.ends_with('/') {
        s.push('/');
    }
    s
}
fn lua_dir(p: &Path) -> String {
    slash_path(p, true).replace('\'', "\\'")
}
fn lua_file(p: &Path) -> String {
    slash_path(p, false).replace('\'', "\\'")
}
fn haxe_dir(p: &Path) -> String {
    // HScript (hscript.Parser) не делает интерполяцию строк, как Haxe, поэтому `$` не трогаем
    slash_path(p, true).replace('\'', "\\'")
}

#[derive(Clone, Copy, Default)]
struct PsychCaps {
    /// в exe есть Lua (FunkinLua/Lua_helper)
    lua: bool,
    /// глобальные скрипты из mods/scripts поддерживаются (0.5+)
    global: bool,
}

static PSY_CAPS: OnceLock<Mutex<HashMap<PathBuf, PsychCaps>>> = OnceLock::new();

/// Ищет маркеры в файле, не загружая его целиком (exe бывает десятки МБ).
fn scan_markers(path: &Path, needles: &[&[u8]]) -> Vec<bool> {
    use std::io::Read;
    let mut found = vec![false; needles.len()];
    let Ok(mut f) = fs::File::open(path) else { return found };
    let max = needles.iter().map(|n| n.len()).max().unwrap_or(0);
    if max == 0 {
        return found;
    }
    let mut buf = vec![0u8; 1 << 20];
    let mut tail: Vec<u8> = Vec::new();
    loop {
        let Ok(n) = f.read(&mut buf) else { return found };
        if n == 0 {
            break;
        }
        let mut data = Vec::with_capacity(tail.len() + n);
        data.extend_from_slice(&tail);
        data.extend_from_slice(&buf[..n]);
        for (i, nd) in needles.iter().enumerate() {
            if !found[i] && data.windows(nd.len()).any(|w| w == *nd) {
                found[i] = true;
            }
        }
        if found.iter().all(|x| *x) {
            break;
        }
        let keep = max.saturating_sub(1).min(data.len());
        tail = data[data.len() - keep..].to_vec();
    }
    found
}

pub fn file_has_markers(path: &Path, needles: &[&[u8]]) -> bool {
    scan_markers(path, needles).iter().any(|x| *x)
}

/// Возможности Psych-сборки по её exe. Результат кэшируется: проверка exe не бесплатная.
fn psych_caps(dir: &Path) -> PsychCaps {
    let Some(exe) = engines::find_exe(dir) else { return PsychCaps::default() };
    let cache = PSY_CAPS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(c) = lock(cache).get(&exe) {
        return *c;
    }
    let m = scan_markers(&exe, &[b"FunkinLua", b"Lua_helper", b"onCreatePost"]);
    let caps = PsychCaps { lua: m[0] || m[1], global: m[2] };
    lock(cache).insert(exe, caps);
    caps
}

/// Поддерживает ли движок этой сборки подсчёт очков.
pub fn engine_score_capable_dir(dir: &Path, engine: &str) -> bool {
    match engine {
        "Codename Engine" => true, // в CNE скрипты есть всегда
        "Psych Engine" => psych_caps(dir).lua,
        _ => false,
    }
}
fn standalone_mod(i: &Instance) -> Option<&Mod> {
    i.mods.iter().find(|m| m.standalone)
}
/// Движок, который реально запускает сборка: у отдельной игры он записан в моде.
fn instance_engine(i: &Instance) -> &str {
    standalone_mod(i).and_then(|m| m.game_engine.as_deref()).unwrap_or(&i.engine)
}

fn write_cne(path: &Path, dir: &Path) {
    if let Some(p) = path.parent() {
        let _ = fs::create_dir_all(p);
    }
    let _ = fs::write(path, CNE_TPL.replace("__DIR__", &haxe_dir(dir)));
}
fn write_cne_states(dir: &Path) {
    let states = dir.join("assets").join("data").join("states");
    for (name, tpl) in [("TitleState", CNE_TITLE_TPL), ("FreeplayState", CNE_FREEPLAY_TPL)] {
        let p = states.join(format!("{name}.hx"));
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(&p, tpl.replace("__DIR__", &haxe_dir(dir)));
        // старый (неправильный) путь от предыдущих версий
        let _ = fs::remove_file(states.join(name).join("LIB_assets.hx"));
        let _ = fs::remove_file(states.join(name).join("LIB_default.hx"));
    }
}
fn remove_cne_states(dir: &Path) {
    let states = dir.join("assets").join("data").join("states");
    for name in ["TitleState", "FreeplayState"] {
        let _ = fs::remove_file(states.join(format!("{name}.hx")));
    }
}
fn write_nmv_scripts(dir: &Path) {
    let scripts = dir.join("assets").join("scripts");
    let states = scripts.join("states");
    let _ = fs::create_dir_all(&states);
    let _ = fs::write(scripts.join("cfd_multi.hx"), NMV_MULTI_TPL.replace("__DIR__", &haxe_dir(dir)));
    let title = states.join("TitleState.hx");
    if !title.exists() || fs::read_to_string(&title).map(|t| t.contains("CFD-MULTI")).unwrap_or(false) {
        let _ = fs::write(&title, NMV_TITLE_TPL.replace("__DIR__", &haxe_dir(dir)));
    }
}
fn write_psych_global(path: &Path, dir: &Path) {
    if let Some(p) = path.parent() {
        let _ = fs::create_dir_all(p);
    }
    let _ = fs::write(path, PSY_GLOBAL_TPL.replace("__DIR__", &lua_dir(dir)));
}

/* ---------- Psych 0.4.x: обёртки вокруг script.lua ---------- */
fn is_song_data_dir(p: &Path) -> bool {
    let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    if name.is_empty() {
        return false;
    }
    let Ok(rd) = fs::read_dir(p) else { return false };
    for e in rd.flatten() {
        let f = e.file_name().to_string_lossy().to_lowercase();
        if !f.ends_with(".json") {
            continue;
        }
        let stem = f.trim_end_matches(".json");
        if stem == name || stem.starts_with(&format!("{name}-")) {
            return true; // рядом с папкой песни лежит её чарт (song.json / song-easy.json)
        }
    }
    false
}

fn song_dirs(data_root: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    let Ok(rd) = fs::read_dir(data_root) else { return out };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() && is_song_data_dir(&p) {
            out.push(p);
        }
    }
    out
}

fn is_wrapper(p: &Path) -> bool {
    fs::read_to_string(p).map(|t| t.contains(PSY_WRAP_MARK)).unwrap_or(false)
}

fn wrap_script(dir: &Path, inst_dir: &Path) {
    let script = dir.join("script.lua");
    let orig = dir.join("script.cfd_orig.lua");
    if script.is_file() && !is_wrapper(&script) {
        // сохраняем оригинал; старый бэкап (если остался) заменяем
        if orig.is_file() {
            let _ = fs::remove_file(&orig);
        }
        if fs::rename(&script, &orig).is_err() {
            return;
        }
    }
    let orig_code = if orig.is_file() { lua_file(&orig) } else { String::new() };
    let code = PSY_WRAP_TPL.replace("__DIR__", &lua_dir(inst_dir)).replace("__ORIG__", &orig_code);
    let _ = fs::write(&script, code);
}

fn unwrap_script(dir: &Path) {
    let script = dir.join("script.lua");
    let orig = dir.join("script.cfd_orig.lua");
    if !is_wrapper(&script) {
        return;
    }
    let _ = fs::remove_file(&script);
    if orig.is_file() {
        let _ = fs::rename(&orig, &script);
    }
}

fn wrap_data_root(data: &Path, inst_dir: &Path) {
    for d in song_dirs(data) {
        wrap_script(&d, inst_dir);
    }
}
fn unwrap_data_root(data: &Path) {
    // проверяем все подпапки, а не только с чартом: чарт могли удалить уже после оборачивания
    let Ok(rd) = fs::read_dir(data) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            unwrap_script(&p);
        }
    }
}

/// Все папки data, где могут лежать песни этой сборки.
fn psych_data_roots(i: &Instance, standalone: bool) -> Vec<PathBuf> {
    let mut roots = vec![];
    let base = i.dir().join("assets").join("data");
    if base.is_dir() {
        roots.push(base);
    }
    let mods = i.dir().join("mods");
    let shared = mods.join("data");
    if shared.is_dir() {
        roots.push(shared);
    }
    if standalone {
        if let Ok(rd) = fs::read_dir(&mods) {
            for e in rd.flatten() {
                let p = e.path();
                if !p.is_dir() {
                    continue;
                }
                let name = e.file_name().to_string_lossy().to_lowercase();
                if name.starts_with('.') || matches!(name.as_str(), "scripts" | "cfd_scores" | "__macosx") {
                    continue;
                }
                let d = p.join("data");
                if d.is_dir() {
                    roots.push(d);
                }
            }
        }
    } else {
        for m in &i.mods {
            if m.standalone {
                continue;
            }
            let d = i.mod_root(m).join("data");
            if d.is_dir() {
                roots.push(d);
            }
        }
    }
    roots
}

/// CNE: скрипты в папках модов отдельной игры (у обычной сборки они известны из i.mods).
fn cne_mod_scripts(i: &Instance) -> Vec<PathBuf> {
    let mut out = vec![];
    let mods = i.dir().join("mods");
    let Ok(rd) = fs::read_dir(&mods) else { return out };
    for e in rd.flatten() {
        let p = e.path();
        if !p.is_dir() {
            continue;
        }
        let name = e.file_name().to_string_lossy().to_lowercase();
        if name.starts_with('.') || matches!(name.as_str(), "scripts" | "cfd_scores" | "__macosx") {
            continue;
        }
        if p.join("songs").is_dir() || p.join("pack.json").is_file() {
            out.push(p.join("songs").join("cfd_score.hx"));
        }
    }
    out
}

/// Ставит скрипты подсчёта очков для всей сборки. Вызывается перед каждым запуском.
pub fn ensure_score(i: &Instance) {
    let engine = instance_engine(i);
    if !engine_score_capable_dir(&i.dir(), engine) {
        return;
    }
    let _ = fs::create_dir_all(i.score_root());
    let standalone = standalone_mod(i).is_some();
    match engine {
        "Codename Engine" => {
            if !i.dir().join("assets").is_dir() {
                return;
            }
            write_cne(&i.dir().join("assets").join("songs").join("cfd_score.hx"), &i.dir());
            write_cne_states(&i.dir());
            if standalone {
                for f in cne_mod_scripts(i) {
                    write_cne(&f, &i.dir());
                }
            } else {
                for m in &i.mods {
                    if !m.standalone {
                        write_cne(&i.mod_root(m).join("songs").join("cfd_score.hx"), &i.dir());
                    }
                }
            }
        }
        "Psych Engine" => {
            let caps = psych_caps(&i.dir());
            let global = i.dir().join("mods").join("scripts").join("cfd_score.lua");
            if caps.global {
                // если движок обновили с 0.4.x, старые обёртки надо снять, иначе очки удвоятся
                for root in psych_data_roots(i, standalone) {
                    unwrap_data_root(&root);
                }
                write_psych_global(&global, &i.dir());
            } else if caps.lua {
                // 0.4.x не умеет глобальные скрипты — старый файл только мешает
                let _ = fs::remove_file(&global);
                for root in psych_data_roots(i, standalone) {
                    wrap_data_root(&root, &i.dir());
                }
            }
        }
        _ => {}
    }
}

/// Снимает все скрипты подсчёта очков сборки (для отдельной игры и при отключении).
pub fn remove_score(i: &Instance) {
    let _ = fs::remove_file(i.dir().join("assets").join("songs").join("cfd_score.hx"));
    remove_cne_states(&i.dir());
    let _ = fs::remove_file(i.dir().join("mods").join("scripts").join("cfd_score.lua"));
    for m in &i.mods {
        if !m.standalone {
            let _ = fs::remove_file(i.mod_root(m).join("songs").join("cfd_score.hx"));
        }
    }
    for f in cne_mod_scripts(i) {
        let _ = fs::remove_file(f);
    }
    let standalone = standalone_mod(i).is_some();
    for root in psych_data_roots(i, standalone) {
        unwrap_data_root(&root);
    }
}

/// Кладёт/убирает скрипт подсчёта очков для конкретного мода.
pub fn apply_score(i: &Instance, m: &Mod, on: bool) {
    let engine = m.game_engine.as_deref().unwrap_or(&i.engine);
    if !engine_score_capable_dir(&i.dir(), engine) {
        return;
    }
    let _ = fs::create_dir_all(i.score_root());
    if m.standalone {
        if on {
            ensure_score(i);
        } else {
            remove_score(i);
        }
        return;
    }
    match engine {
        "Codename Engine" => {
            let f = i.mod_root(m).join("songs").join("cfd_score.hx");
            if on {
                write_cne(&f, &i.dir());
            } else {
                let _ = fs::remove_file(&f);
            }
        }
        "Psych Engine" => {
            let caps = psych_caps(&i.dir());
            if caps.global {
                let f = i.dir().join("mods").join("scripts").join("cfd_score.lua");
                if on {
                    write_psych_global(&f, &i.dir());
                } else {
                    let _ = fs::remove_file(&f);
                }
            } else if caps.lua {
                let data = i.mod_root(m).join("data");
                if on {
                    wrap_data_root(&data, &i.dir());
                } else {
                    unwrap_data_root(&data);
                }
            }
        }
        _ => {}
    }
}

/// Читает файлы результатов, которые пишут скрипты, и добавляет очки в статистику
pub fn ingest_scores(st: &AppState, id: &str) -> usize {
    let snap = st.snapshot();
    let Some(i) = snap.inst(id) else { return 0 };
    let re = regex::Regex::new(r"^\d+_\d+\.json$").unwrap();
    // быстрая проверка без записи состояния: есть ли вообще файлы результатов
    let any = fs::read_dir(i.score_root())
        .map(|rd| rd.flatten().any(|e| re.is_match(&e.file_name().to_string_lossy())))
        .unwrap_or(false);
    if !any {
        return 0;
    }
    let mut last: Option<i64> = None;
    let r = st.tx(|s| {
        let Some(inst) = s.inst(id).cloned() else { return Ok(0usize) };
        let mut n = 0usize;
        let Ok(rd) = fs::read_dir(inst.score_root()) else { return Ok(0) };
        for e in rd.flatten() {
            let fname = e.file_name().to_string_lossy().to_string();
            if !re.is_match(&fname) {
                continue; // только результаты песен (не live.json/opp.json)
            }
            let p = e.path();
            let parsed: Option<Value> = fs::read_to_string(&p).ok().and_then(|t| serde_json::from_str(&t).ok());
            match parsed {
                Some(r) => {
                    let sc = r["score"].as_f64().or_else(|| r["score"].as_str().and_then(|x| x.parse().ok())).map(|x| x.floor());
                    if let Some(sc) = sc.filter(|x| x.is_finite() && *x > 0.0 && *x <= 5e7) {
                        let sc = sc as i64;
                        let song: String = r["song"].as_str().unwrap_or("").chars().take(80).collect();
                        let diff: String = r["diff"].as_str().unwrap_or("").chars().take(20).collect();
                        let folder = r["folder"]
                            .as_str()
                            .map(str::trim)
                            .filter(|f| !f.is_empty() && *f != "null" && !f.contains(['/', '\\']) && !f.contains(".."))
                            .map(str::to_string)
                            .filter(|f| inst.mods.iter().any(|m| !m.standalone && m.folder == *f));
                        let mod_name = folder
                            .as_ref()
                            .and_then(|f| inst.mods.iter().find(|m| m.folder == *f).map(|m| m.name.clone()))
                            .unwrap_or_else(|| inst.name.clone());
                        let key: String = format!("{}|{}|{}|{}", inst.id, folder.as_deref().unwrap_or(""), song, diff).chars().take(200).collect();
                        let ent = s.stats.songs.entry(key).or_insert_with(|| SongStat {
                            song: song.clone(),
                            mod_name,
                            diff: diff.clone(),
                            ..Default::default()
                        });
                        ent.best = ent.best.max(sc);
                        ent.plays += 1;
                        ent.points += sc;
                        ent.inst = Some(inst.id.clone());
                        ent.folder = folder;
                        s.stats.points += sc;
                        n += 1;
                        last = Some(sc);
                    }
                }
                None => {
                    // файл мог быть недописан
                    let fresh = fs::metadata(&p).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).map(|d| d < Duration::from_secs(10)).unwrap_or(false);
                    if fresh {
                        continue;
                    }
                }
            }
            let _ = fs::remove_file(&p);
        }
        Ok(n)
    });
    let n = r.unwrap_or(0);
    if let Some(sc) = last {
        *lock(&st.last_run) = Some((sc, now_ms()));
    }
    n
}

/* ---------- Мультиплеер: файлы счёта соперника ---------- */
pub fn write_opp_data(i: &Instance, d: &Value) {

    let dir = i.score_root();
    let _ = fs::create_dir_all(&dir);
    let _ = fs::write(dir.join(crate::session::OPP_FILE), d.to_string());
}

pub fn clean_opp(i: &Instance) {
    for f in ["opp.json", "live.json"] {
        let _ = fs::remove_file(i.score_root().join(f));
    }
    // старые места (до перехода на общую папку) тоже чистим
    for m in &i.mods {
        let old = if m.standalone { i.dir().join("mods") } else { i.mod_root(m) };
        for f in ["opp.json", "live.json"] {
            let _ = fs::remove_file(old.join("cfd_scores").join(f));
        }
    }
}

/// Закрытый скин не применяется
fn skin_gate(s: &State, i: &Instance) -> Instance {
    let mut j = i.clone();
    if let Some(sel) = &i.skin {
        let locked = if sel.mod_folder == skins::BUILTIN {
            skins::builtin(&sel.char).is_none() || !shop::skin_free(s, &format!("builtin|{}", sel.char), &sel.char)
        } else {
            match i.mods.iter().find(|x| x.folder == sel.mod_folder && !x.standalone) {
                Some(mm) => !shop::skin_free(s, &format!("{}|{}", mm.mod_id, sel.char), &sel.char),
                None => true,
            }
        };
        if locked {
            j.skin = None;
        }
    }
    j
}

/* ---------- Движки и запуск ---------- */
/// Готовит движок сборки. `mod_date` — дата выхода мода (unix, сек): по ней при версии «auto» подбирается подходящий релиз.
pub async fn ensure_engine(st: &AppState, id: &str, mod_date: Option<i64>) -> Result<(), String> {
    let l = lock(&st.engine_locks).entry(id.to_string()).or_default().clone();
    let _g = l.lock().await; // параллельные вызовы ждут первый и потом видят готовый движок
    let i = st.snapshot().inst(id).cloned().ok_or("Сборка не найдена")?;
    if i.engine == engines::CUSTOM {
        // игра пришла вместе с модом — скачивать нечего
        return if engines::find_exe(&i.dir()).is_some() { Ok(()) } else { Err("В сборке нет файла игры. Удали сборку и поставь мод заново.".into()) };
    }
    if i.engine_ready == Some(true) && engines::find_exe(&i.dir()).is_some() {
        return Ok(());
    }
    let ver = engines::Ver::parse(&i.version, mod_date);
    let tag = engines::install(st, &i.engine, &ver, &i.dir()).await?;
    st.tx(|s| {
        let j = s.inst_mut(id).ok_or("Сборка не найдена")?;
        j.engine_ready = Some(true);
        j.engine_tag = Some(tag.clone());
        j.version = tag; // версия закрепляется: переустановка движка возьмёт ту же
        Ok(())
    })
}

fn send_run(app: &AppHandle, st: &AppState) {
    let list: Vec<Value> = lock(&st.running).iter().map(|(id, r)| json!({ "id": id, "name": r.name })).collect();
    let _ = app.emit("game:state", list);
}

/// Разбирает match_result.json, который пишет игровой скрипт по окончании песни.
pub fn read_result_file(i: &Instance) -> Option<crate::lobby::PlayerResult> {
    let p = i.score_root().join(crate::session::RESULT_FILE);
    let v: Value = serde_json::from_str(&fs::read_to_string(&p).ok()?).ok()?;
    Some(crate::lobby::PlayerResult {
        score: v["score"].as_f64().unwrap_or(0.0).max(0.0) as i64,
        misses: v["misses"].as_f64().unwrap_or(0.0).max(0.0) as i64,
        acc: v["acc"].as_f64().unwrap_or(0.0).clamp(0.0, 100.0),
        failed: v["failed"].as_bool().unwrap_or(false),
    })
}
fn result_session(i: &Instance) -> Option<String> {
    let p = i.score_root().join(crate::session::RESULT_FILE);
    let v: Value = serde_json::from_str(&fs::read_to_string(&p).ok()?).ok()?;
    v["id"].as_str().map(str::to_string)
}

pub async fn play(app: AppHandle, id: String) -> Result<(), String> {
    play_session(app, id, None).await
}

pub async fn play_session(app: AppHandle, id: String, sess: Option<crate::session::SessionFile>) -> Result<(), String> {
    let st = app.state::<AppState>();
    let st: &AppState = &st;
    if !lock(&st.running).is_empty() {
        return Err("Игра уже запущена".into());
    }
    ensure_engine(st, &id, None).await?;
    let i = st.snapshot().inst(&id).cloned().ok_or("Сборка не найдена")?;
    let exe = engines::find_exe(&i.dir()).ok_or("В сборке не найден запускаемый файл игры")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&exe, fs::Permissions::from_mode(0o755));
    }
    fs::write(i.dir().join("cfd-keybinds.json"), serde_json::to_string_pretty(&i.keybinds).unwrap()).map_err(|e| e.to_string())?;
    // Убираем хвосты прошлых запусков (временная неделя, перевёрнутые чарты, старые файлы сессии)
    crate::session::cleanup_runtime(&i);
    // Флаг debug-логов для игровых скриптов: включён — пишем/показываем [CFD]-логи.
    let dbg_dir = i.score_root();
    let _ = fs::create_dir_all(&dbg_dir);
    let dbg_flag = dbg_dir.join("cfd_debug_on");
    if st.snapshot().settings.debug_log {
        let _ = fs::write(&dbg_flag, "1");
    } else {
        let _ = fs::remove_file(&dbg_flag);
    }
    if st.lobby.status() != "connected" {
        clean_opp(&i);
    }
    let kind = crate::session::kind_of(&i);
    let is_opp = sess.as_ref().map(|s| s.opponent_mode || s.role == "opp" || s.mode == "opponent").unwrap_or(false);
    let skins_off = sess.as_ref().map(|s| s.multi || is_opp || s.mode == "duel").unwrap_or(false);
    if is_opp {
        if let Err(e) = crate::session::prepare_opponent_charts(&i) {
            eprintln!("opponent charts: {e}");
        }
    }
    if let Some(cfg) = &sess {
        if let Err(e) = crate::session::write_session(&i, cfg) {
            eprintln!("session write: {e}");
        }
        if cfg.auto_start && matches!(kind, crate::session::Kind::PsychOld | crate::session::Kind::PsychNew) {
            let entry = crate::session::SongEntry {
                id: String::new(),
                name: cfg.song_name.clone(),
                display: cfg.song_display.clone(),
                diff: cfg.diff.clone(),
                diff_index: cfg.diff_index,
                folder: cfg.folder.clone(),
            };
            if let Err(e) = crate::session::prepare_auto_week(&i, kind, &entry) {
                eprintln!("auto week: {e}");
            }
        }
    }
    if skins_off {
        skins::restore_instance(&i);
    } else if let Err(e) = skins::apply(&skin_gate(&st.snapshot(), &i)) {
        eprintln!("skins: {e}");
    }
    ensure_score(&i); // скрипты очков ставим для всей сборки: работают и без модов
    if kind == crate::session::Kind::Nmv {
        write_nmv_scripts(&i.dir());
    }
    crate::session::install_multi_assets(&i);
    let log_path = i.dir().join("latest.log");
    let log = fs::File::create(&log_path).map_err(|e| e.to_string())?;
    let log2 = log.try_clone().map_err(|e| e.to_string())?;
    let mut cmd = tokio::process::Command::new(&exe);
    cmd.current_dir(exe.parent().unwrap_or(&i.dir())).stdin(Stdio::null()).stdout(Stdio::from(log)).stderr(Stdio::from(log2));
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            let msg = format!("Ошибка запуска: {e}");
            let _ = fs::write(&log_path, &msg);
            crate::session::cleanup_runtime(&i);
            return Err(msg);
        }
    };
    let child_pid = child.id().unwrap_or(0);
    if let Some(cfg) = &sess {
        if cfg.auto_start && matches!(kind, crate::session::Kind::PsychOld | crate::session::Kind::PsychNew) && child_pid != 0 {
            let kind2 = kind;
            let diff_index = cfg.diff_index;
            tokio::spawn(async move {
                crate::session::navigate_psych(child_pid, kind2, diff_index).await;
            });
        }
    }
    let t0 = now_ms();
    let _ = st.tx(|s| {
        if let Some(j) = s.inst_mut(&id) {
            j.last_played = t0;
        }
        Ok(())
    });
    lock(&st.running).insert(id.clone(), crate::state::RunningGame { name: i.name.clone() });
    send_run(&app, st);

    let app2 = app.clone();
    tokio::spawn(async move {
        let st = app2.state::<AppState>();
        let mut tick = tokio::time::interval(Duration::from_secs(4));
        tick.tick().await;
        let code = loop {
            tokio::select! {
                r = child.wait() => break r.ok().and_then(|s| s.code()),
                _ = tick.tick() => {
                    if ingest_scores(&st, &id) > 0 {
                        let _ = app2.emit("state:changed", ());
                    }
                }
            }
        };
        ingest_scores(&st, &id);
        // Если игру закрыли, а результат не успели отправить — отправляем то, что есть
        if let Some(cfg) = &sess {
            let same = result_session(&i).map(|s| s == cfg.id).unwrap_or(false);
            let res = if same { read_result_file(&i) } else { None };
            let r = res.unwrap_or(crate::lobby::PlayerResult { score: 0, misses: 0, acc: 0.0, failed: true });
            st.lobby.send_local_result(&cfg.id, r);
        }
        if let Ok(mut f) = fs::OpenOptions::new().append(true).open(&log_path) {
            use std::io::Write;
            let _ = write!(f, "\n[Игра завершилась, код {}]\n", code.map(|c| c.to_string()).unwrap_or_else(|| "?".into()));
        }
        let secs = (now_ms() - t0) / 1000;
        let _ = st.update(|s| {
            if let Some(j) = s.inst_mut(&id) {
                j.playtime += secs;
                for m in &mut j.mods {
                    m.playtime += secs;
                }
            }
        });
        crate::session::cleanup_runtime(&i);
        lock(&st.running).remove(&id);
        send_run(&app2, &st);
        let _ = app2.emit("state:changed", ());
    });
    Ok(())
}

/// Передаём счёт/готовность/результат игры в лобби (раз в ~120 мс)
pub fn spawn_live_relay(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut last_live = String::new();
        let mut last_res = String::new();
        let mut last_ready = String::new();
        loop {
            tokio::time::sleep(Duration::from_millis(120)).await;
            let st = app.state::<AppState>();
            if st.lobby.status() != "connected" {
                continue;
            }
            let Some(rid) = lock(&st.running).keys().next().cloned() else { continue };
            let Some(i) = st.snapshot().inst(&rid).cloned() else { continue };
            let dir = i.score_root();
            let sess_id = crate::session::read_session(&i).map(|s| s.id);
            let Some(sess_id) = sess_id else { continue };
            // готовность игры (PlayState загружен, отсчёт удерживается)
            if let Ok(t) = fs::read_to_string(dir.join(crate::session::SESSION_READY)) {
                if t.contains(&sess_id) && last_ready != sess_id {
                    last_ready = sess_id.clone();
                    st.lobby.mark_game_ready();
                }
            }
            // live
            if let Ok(t) = fs::read_to_string(dir.join(crate::session::LIVE_FILE)) {
                if last_live != t {
                    if let Ok(v) = serde_json::from_str::<Value>(&t) {
                        if v["id"].as_str().map(|s| s == sess_id).unwrap_or(false) {
                            last_live = t.clone();
                            st.lobby.send_local_live(
                                &sess_id,
                                crate::lobby::Live {
                                    score: v["score"].as_f64().unwrap_or(0.0).max(0.0) as i64,
                                    misses: v["misses"].as_f64().unwrap_or(0.0).max(0.0) as i64,
                                    acc: v["acc"].as_f64().unwrap_or(0.0).clamp(0.0, 100.0),
                                    keys: v["keys"].as_u64().unwrap_or(0) as u8,
                                },
                            );
                        }
                    }
                }
            }
            // результат
            if let Ok(t) = fs::read_to_string(dir.join(crate::session::RESULT_FILE)) {
                if last_res != t {
                    if let Ok(v) = serde_json::from_str::<Value>(&t) {
                        if v["id"].as_str().map(|s| s == sess_id).unwrap_or(false) {
                            last_res = t.clone();
                            st.lobby.send_local_result(
                                &sess_id,
                                crate::lobby::PlayerResult {
                                    score: v["score"].as_f64().unwrap_or(0.0).max(0.0) as i64,
                                    misses: v["misses"].as_f64().unwrap_or(0.0).max(0.0) as i64,
                                    acc: v["acc"].as_f64().unwrap_or(0.0).clamp(0.0, 100.0),
                                    failed: v["failed"].as_bool().unwrap_or(false),
                                },
                            );
                        }
                    }
                }
            }
        }
    });
}

/* ---------- Проверка новых релизов движков ---------- */
fn notify_update(app: &AppHandle, engine: &str, tag: &str, url: &str) {
    let title = format!("Новый релиз: {engine} {tag}");
    let _ = app.emit("toast", json!({ "text": title, "url": url }));
    let _ = app.notification().builder().title(&title).body("Откройте лаунчер, чтобы перейти на страницу релиза").show();
}

pub async fn check_engine_updates(app: AppHandle) {
    let st = app.state::<AppState>();
    if !st.snapshot().settings.update_check {
        return;
    }
    let today = chrono::Local::now().format("%Y-%m-%d").to_string(); // по местному времени
    if st.snapshot().updates.last_check == today {
        return; // раз в день
    }
    let mut ok = 0;
    for (engine, repo) in engines::REPOS {
        let Ok(rels) = engines::github_releases(repo, 1).await else { continue };
        ok += 1;
        let Some(rel) = rels.first() else { continue };
        let tag = rel["tag_name"].as_str().unwrap_or("").to_string();
        let url = rel["html_url"].as_str().unwrap_or("").to_string();
        let prev = st.snapshot().updates.seen.get(*engine).cloned();
        if prev.as_deref() == Some(tag.as_str()) {
            continue;
        }
        let _ = st.update(|s| {
            s.updates.seen.insert(engine.to_string(), tag.clone()); // запоминаем сразу: одно уведомление на релиз
        });
        if prev.is_some() {
            notify_update(&app, engine, &tag, &url); // при первой проверке только запоминаем версию
        }
    }
    if ok > 0 {
        let _ = st.update(|s| s.updates.last_check = today);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cfd-game-{}-{}", name, now_ms()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn song_data_dir_detection() {
        let d = tmp("songdir");
        fs::create_dir_all(d.join("data/song")).unwrap();
        fs::write(d.join("data/song/song.json"), b"{}").unwrap();
        assert!(is_song_data_dir(&d.join("data/song")));

        fs::create_dir_all(d.join("data/other")).unwrap();
        fs::write(d.join("data/other/other-easy.json"), b"{}").unwrap();
        assert!(is_song_data_dir(&d.join("data/other")));

        // папка со скриптом, но без чарта — не песня
        fs::create_dir_all(d.join("data/stage")).unwrap();
        fs::write(d.join("data/stage/script.lua"), b"x").unwrap();
        assert!(!is_song_data_dir(&d.join("data/stage")));

        fs::create_dir_all(d.join("data/empty")).unwrap();
        assert!(!is_song_data_dir(&d.join("data/empty")));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn psych_wrap_roundtrip() {
        let d = tmp("wrap");
        let inst = d.join("inst");
        let song = inst.join("mods/data/test");
        fs::create_dir_all(&song).unwrap();
        fs::write(song.join("test.json"), b"{}").unwrap();
        let orig = "function onCreate() end\n";
        fs::write(song.join("script.lua"), orig).unwrap();

        wrap_script(&song, &inst);
        assert!(is_wrapper(&song.join("script.lua")));
        assert!(song.join("script.cfd_orig.lua").is_file());
        let wrapped = fs::read_to_string(song.join("script.lua")).unwrap();
        assert!(wrapped.contains(PSY_WRAP_MARK));
        assert!(wrapped.contains("script.cfd_orig.lua"));
        assert!(wrapped.contains("cfdDir = '"));
        assert!(!wrapped.contains("__ORIG__"));

        // повторное оборачивание не ломает бэкап
        wrap_script(&song, &inst);
        assert_eq!(fs::read_to_string(song.join("script.cfd_orig.lua")).unwrap(), orig);

        unwrap_script(&song);
        assert!(!is_wrapper(&song.join("script.lua")));
        assert_eq!(fs::read_to_string(song.join("script.lua")).unwrap(), orig);
        assert!(!song.join("script.cfd_orig.lua").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn psych_wrap_creates_script_without_original() {
        let d = tmp("wrap-new");
        let inst = d.join("inst");
        let song = inst.join("assets/data/base");
        fs::create_dir_all(&song).unwrap();
        fs::write(song.join("base.json"), b"{}").unwrap();

        wrap_script(&song, &inst);
        assert!(is_wrapper(&song.join("script.lua")));
        assert!(!song.join("script.cfd_orig.lua").exists());
        unwrap_script(&song);
        assert!(!song.join("script.lua").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn lua_paths_use_forward_slashes() {
        let p = Path::new(r"C:\Games\CFD\inst");
        assert_eq!(lua_dir(p), "C:/Games/CFD/inst/");
        assert_eq!(lua_file(&p.join("script.cfd_orig.lua")), "C:/Games/CFD/inst/script.cfd_orig.lua");
    }
}
