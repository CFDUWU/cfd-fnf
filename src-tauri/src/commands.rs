//! Tauri-команды: то, что раньше было ipcMain.handle в main.js.
use crate::catalog::{self, BrowseArgs, ModFile};
use crate::lobby::{ModBrief, PlayerInfo};
use crate::state::{base36, lock, now_ms, AppState, Instance, Keybinds, State, Track};
use crate::{engines, game, session, shop, skins, songs};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State as TState, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

type Res<T> = Result<T, String>;
type St<'a> = TState<'a, AppState>;

#[tauri::command]
pub fn state_get(st: St) -> State {
    st.snapshot()
}

#[tauri::command]
pub fn settings_set(st: St, patch: Value) -> Res<State> {
    st.update(|s| {
        if let Some(k) = patch.get("keybinds").and_then(|k| serde_json::from_value::<Keybinds>(k.clone()).ok()) {
            s.settings.keybinds = k;
        }
        if let Some(n) = patch.get("nick").and_then(|n| n.as_str()) {
            s.settings.nick = Some(n.chars().take(24).collect());
        }
        if let Some(l) = patch.get("lang").and_then(|n| n.as_str()) {
            s.settings.lang = l.to_string();
        }
        if let Some(t) = patch.get("theme").and_then(|n| n.as_str()) {
            if t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') && !t.is_empty() {
                s.settings.theme = t.to_string();
            }
        }
        if let Some(a) = patch.get("accent") {
            s.settings.accent = a.as_str().filter(|x| x.len() == 7 && x.starts_with('#') && x[1..].chars().all(|c| c.is_ascii_hexdigit())).map(|x| x.to_string());
        }
        if let Some(n) = patch.get("wallpaperDim").and_then(|n| n.as_i64()) {
            s.settings.wallpaper_dim = n.clamp(0, 90);
        }
        if let Some(n) = patch.get("wallpaperBlur").and_then(|n| n.as_i64()) {
            s.settings.wallpaper_blur = n.clamp(0, 30);
        }
        if let Some(n) = patch.get("uiScale").and_then(|n| n.as_i64()) {
            s.settings.ui_scale = n.clamp(80, 130);
        }
        if let Some(b) = patch.get("animations").and_then(|n| n.as_bool()) {
            s.settings.animations = b;
        }
        if let Some(b) = patch.get("sfx").and_then(|n| n.as_bool()) {
            s.settings.sfx = b;
        }
        if let Some(b) = patch.get("updateCheck").and_then(|n| n.as_bool()) {
            s.settings.update_check = b;
        }
        if let Some(b) = patch.get("debugLog").and_then(|n| n.as_bool()) {
            s.settings.debug_log = b;
        }
    })
}

#[derive(Deserialize)]
pub struct NewInstance {
    name: String,
    engine: String,
    #[serde(default)]
    version: String,
}

#[tauri::command]
pub fn instance_create(st: St, d: NewInstance) -> Res<State> {
    if engines::repo_of(&d.engine).is_none() {
        return Err(format!("Неизвестный движок: {}", d.engine));
    }
    st.tx(|s| {
        let id = base36(now_ms() as u64);
        let dir = PathBuf::from(&s.settings.games_dir).join(&id);
        fs::create_dir_all(dir.join("mods")).map_err(|e| format!("Не удалось создать папку сборки: {e}"))?;
        s.instances.push(Instance {
            id,
            name: d.name.trim().chars().take(80).collect(),
            engine: d.engine,
            version: d.version,
            dir: dir.to_string_lossy().into_owned(),
            keybinds: s.settings.keybinds.clone(), // копия дефолтных биндов
            ..Default::default()
        });
        Ok(s.clone())
    })
}

#[tauri::command]
pub fn instance_delete(st: St, id: String) -> Res<State> {
    if lock(&st.running).contains_key(&id) {
        return Err("Сначала закрой игру".into());
    }
    st.tx(|s| {
        if let Some(i) = s.inst(&id) {
            let d = i.dir();
            if d.components().count() >= 2 {
                let _ = fs::remove_dir_all(d);
            }
        }
        s.instances.retain(|x| x.id != id);
        Ok(s.clone())
    })
}

#[tauri::command]
pub async fn gb_browse(a: BrowseArgs) -> Res<Vec<catalog::ModRec>> {
    catalog::browse(a).await
}
#[tauri::command]
pub async fn gb_details(id: i64) -> Res<catalog::Details> {
    catalog::details(id).await
}

#[tauri::command]
pub async fn engine_versions(engine: String) -> Res<Vec<engines::EngineVer>> {
    engines::versions(&engine).await
}

fn make_instance(s: &mut State, name: &str, engine: &str, version: &str) -> Res<String> {
    let id = base36(now_ms() as u64);
    let dir = PathBuf::from(&s.settings.games_dir).join(&id);
    fs::create_dir_all(dir.join("mods")).map_err(|e| format!("Не удалось создать папку сборки: {e}"))?;
    s.instances.push(Instance {
        id: id.clone(),
        name: name.trim().chars().take(80).collect(),
        engine: engine.to_string(),
        dir: dir.to_string_lossy().into_owned(),
        version: version.to_string(),
        keybinds: s.settings.keybinds.clone(), // копия дефолтных биндов
        ..Default::default()
    });
    Ok(id)
}

pub struct InstallOut {
    pub state: State,
    pub inst_id: String,
    /// что лаунчер решил сам (движок, версия, отдельная игра) — показывается пользователю
    pub note: Option<String>,
}

/// Ставит мод.
/// * `inst_id` задан — мод ставится в эту сборку (движок и его версия не меняются);
/// * не задан — под мод создаётся новая сборка. `engine`: название движка или `auto` (определить по файлам мода),
///   `engine_ver`: `auto` (релиз, актуальный на дату мода), `latest` или тег релиза.
pub async fn install_mod(st: &AppState, inst_id: Option<&str>, engine: Option<&str>, engine_ver: Option<&str>, mod_id: i64, name: &str, file: &ModFile) -> Res<InstallOut> {
    if let Some(id) = inst_id {
        st.snapshot().inst(id).ok_or("Сборка не найдена")?;
    }
    if let Some(e) = engine.filter(|e| !e.is_empty() && *e != "auto") {
        if engines::repo_of(e).is_none() {
            return Err(format!("Неизвестный движок: {e}"));
        }
    }
    st.downloads.stage(&format!("Скачиваем мод {name}…"));
    let staged = catalog::download_and_stage(st, name, file).await?;
    let r = install_staged(st, inst_id, engine, engine_ver, mod_id, name, file, &staged).await;
    catalog::discard(&staged);
    r
}

#[allow(clippy::too_many_arguments)]
async fn install_staged(st: &AppState, inst_id: Option<&str>, engine: Option<&str>, engine_ver: Option<&str>, mod_id: i64, name: &str, file: &ModFile, staged: &catalog::Staged) -> Res<InstallOut> {
    use crate::modpack::Kind;
    let standalone = matches!(staged.analysis.kind, Kind::Standalone { .. });
    let mut notes: Vec<String> = vec![];

    let (inst_id, created) = match inst_id {
        Some(id) => {
            if standalone {
                return Err("Этот мод — отдельная игра со своим движком, её нельзя поставить в готовую сборку. Выбери «Новая сборка» в окне установки.".into());
            }
            (id.to_string(), false)
        }
        None => {
            let (eng, ver): (String, String) = if standalone {
                notes.push(match staged.analysis.engine {
                    Some(e) => format!("Мод — отдельная игра на {e}: создана сборка, которая запускает её как игру."),
                    None => "Мод оказался отдельной игрой со своим exe — создана сборка, которая запускает именно её.".into(),
                });
                (engines::CUSTOM.into(), "latest".into())
            } else {
                let chosen = engine.filter(|e| !e.is_empty() && *e != "auto");
                let eng = match (chosen, staged.analysis.engine) {
                    (Some(e), _) => e.to_string(),
                    (None, Some(e)) => {
                        notes.push(format!("Движок определён по файлам мода: {e}."));
                        e.to_string()
                    }
                    (None, None) => {
                        notes.push("Не удалось определить движок по файлам мода — взят Psych Engine. Если мод не запустится, создай сборку вручную и выбери другой движок.".into());
                        "Psych Engine".to_string()
                    }
                };
                (eng, engine_ver.filter(|v| !v.is_empty()).unwrap_or("auto").to_string())
            };
            (st.tx(|s| make_instance(s, name, &eng, &ver))?, true)
        }
    };

    let r = install_inner(st, &inst_id, mod_id, name, file, staged, standalone, created, &mut notes).await;
    match r {
        Ok(state) => {
            let note = if notes.is_empty() { None } else { Some(notes.join("\n")) };
            Ok(InstallOut { state, inst_id, note })
        }
        Err(e) => {
            if created {
                // не оставляем пустую сборку после неудачной установки
                let _ = st.tx(|s| {
                    if let Some(i) = s.inst(&inst_id) {
                        if i.mods.is_empty() {
                            let _ = fs::remove_dir_all(i.dir());
                            s.instances.retain(|x| x.id != inst_id);
                        }
                    }
                    Ok(())
                });
            }
            Err(e)
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn install_inner(st: &AppState, inst_id: &str, mod_id: i64, name: &str, file: &ModFile, staged: &catalog::Staged, standalone: bool, created: bool, notes: &mut Vec<String>) -> Res<State> {
    use crate::modpack::Kind;
    // движок для мода: качается сам; при версии «auto» берётся релиз, актуальный на дату выхода мода.
    // Отдельной игре движок не нужен: сначала кладём саму игру, а exe проверяем после копирования.
    if !standalone {
        game::ensure_engine(st, inst_id, Some(file.date)).await?;
    }
    let inst = st.snapshot().inst(inst_id).cloned().ok_or("Сборка не найдена")?;
    if created && !standalone {
        notes.push(format!("Движок: {}{}.", inst.engine, inst.engine_tag.as_deref().map(|t| format!(" {t}")).unwrap_or_default()));
    }
    let dir = inst.dir();

    let entry = match &staged.analysis.kind {
        Kind::Standalone { root } => {
            st.downloads.stage(&format!("Устанавливаем игру {name}…"));
            catalog::place_standalone(&dir, root)?;
            if engines::find_exe(&dir).is_none() {
                return Err("Игра из мода скопирована, но запускаемый файл не найден (возможно, это сборка не под вашу систему).".into());
            }
            let game_engine = staged.analysis.engine.map(str::to_string);
            let score = game::engine_score_capable_dir(&dir, game_engine.as_deref().unwrap_or(""));
            if score {
                notes.push("Очки за пройденные песни будут учитываться.".into());
            } else if game_engine.as_deref() == Some("Psych Engine") {
                notes.push("В этой версии Psych Engine нет поддержки Lua-скриптов — очки за песни не считаются.".into());
            }
            crate::state::Mod {
                mod_id,
                name: name.to_string(),
                version: file.file.clone(),
                folder: "__game__".into(), // отдельной папки в mods/ у такой игры нет
                compat: crate::state::Compat { skins: false, multi: false, why: vec!["Отдельная игра со своим движком".into()] },
                flags: crate::state::Flags { skins: false, multi: false, score },
                standalone: true,
                playtime: 0,
                game_engine,
            }
        }
        Kind::Mod { root, extra } => {
            st.downloads.stage(&format!("Устанавливаем мод {name}…"));
            let folder = format!("{}-{}", catalog::slug(name), mod_id);
            let r = catalog::place_mod(&dir, &folder, root, extra)?;
            if staged.analysis.suspicious {
                notes.push("В архиве мода не нашлось привычных папок (songs, data, weeks…). Если песен в игре нет — мод собран нестандартно или предназначен для другого движка.".into());
            }
            if !extra.is_empty() {
                notes.push(format!("В архиве было ещё модов: {} — они установлены рядом.", extra.len()));
            }
            crate::state::Mod {
                mod_id,
                name: name.to_string(),
                version: file.file.clone(),
                folder: r.folder,
                flags: crate::state::Flags { skins: r.compat.skins, multi: r.compat.multi, score: game::engine_score_capable_dir(&inst.dir(), &inst.engine) },
                compat: r.compat,
                standalone: false,
                playtime: 0,
                game_engine: None,
            }
        }
    };

    st.tx(|s| {
        let j = s.inst_mut(inst_id).ok_or("Сборка не найдена")?;
        j.mods.retain(|m| m.mod_id != mod_id);
        if entry.standalone {
            j.engine_ready = Some(true);
        }
        let score = entry.flags.score;
        j.mods.push(entry);
        if score {
            let m = j.mods.last().cloned().unwrap();
            game::apply_score(j, &m, true); // скрипт очков добавляется автоматически
        }
        Ok(s.clone())
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallArgs {
    #[serde(default)]
    inst_id: Option<String>,
    #[serde(default)]
    engine: Option<String>,
    #[serde(default)]
    engine_version: Option<String>,
    mod_id: i64,
    name: String,
    file: ModFile,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Installed {
    state: State,
    inst_id: String,
    note: Option<String>,
}
#[tauri::command]
pub async fn gb_install(st: St<'_>, a: InstallArgs) -> Res<Installed> {
    let o = install_mod(&st, a.inst_id.as_deref(), a.engine.as_deref(), a.engine_version.as_deref(), a.mod_id, &a.name, &a.file).await?;
    Ok(Installed { state: o.state, inst_id: o.inst_id, note: o.note })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlagArgs {
    inst_id: String,
    mod_id: i64,
    flag: String,
    value: bool,
}
#[tauri::command]
pub fn mod_flag(st: St, a: FlagArgs) -> Res<State> {
    st.tx(|s| {
        if let Some(i) = s.inst_mut(&a.inst_id) {
            let snapshot = i.clone();
            if let Some(m) = i.mods.iter_mut().find(|m| m.mod_id == a.mod_id) {
                match a.flag.as_str() {
                    "skins" => m.flags.skins = a.value,
                    "multi" => m.flags.multi = a.value,
                    "score" => {
                        m.flags.score = a.value;
                        game::apply_score(&snapshot, m, a.value);
                    }
                    _ => {}
                }
            }
        }
        Ok(s.clone())
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveArgs {
    inst_id: String,
    mod_id: i64,
}
#[tauri::command]
pub fn mod_remove(st: St, a: RemoveArgs) -> Res<State> {
    st.tx(|s| {
        if let Some(i) = s.inst_mut(&a.inst_id) {
            if let Some(m) = i.mods.iter().find(|m| m.mod_id == a.mod_id) {
                if m.standalone {
                    game::remove_score(&*i); // папку игры не трогаем, только снимаем скрипты очков
                } else {
                    let _ = fs::remove_dir_all(i.mod_root(m));
                }
            }
            i.mods.retain(|x| x.mod_id != a.mod_id);
            if let Some(sk) = &i.skin {
                if sk.mod_folder != skins::BUILTIN && !i.mods.iter().any(|x| x.folder == sk.mod_folder) {
                    i.skin = None;
                }
            }
        }
        Ok(s.clone())
    })
}

/* ---------- Локальные моды: размеры, пересканирование, импорт, папки ---------- */
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenArgs {
    id: String,
    #[serde(default)]
    mod_id: Option<i64>,
}

fn open_dir(app: &AppHandle, path: &std::path::Path) -> Res<()> {
    if !path.exists() {
        return Err("Папка не найдена на диске".into());
    }
    app.opener()
        .open_path(path.to_string_lossy().into_owned(), None::<&str>)
        .map_err(|e| format!("Не удалось открыть папку: {e}"))
}

/// Открывает папку сборки или папку конкретного мода в проводнике
#[tauri::command]
pub fn open_folder(app: AppHandle, st: St, d: OpenArgs) -> Res<()> {
    let snap = st.snapshot();
    let i = snap.inst(&d.id).ok_or("Сборка не найдена")?;
    let path = match d.mod_id {
        Some(mid) => {
            let m = i.mods.iter().find(|x| x.mod_id == mid).ok_or("Мод не найден")?;
            if m.standalone { i.dir() } else { i.mod_root(m) }
        }
        None => i.dir(),
    };
    open_dir(&app, &path)
}

fn dir_size(dir: &std::path::Path) -> u64 {
    let mut total = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(p) = stack.pop() {
        let Ok(rd) = fs::read_dir(&p) else { continue };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                stack.push(e.path());
            } else if ft.is_file() {
                total += e.metadata().map(|m| m.len()).unwrap_or(0);
            }
        }
    }
    total
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SizeOf {
    mod_id: i64,
    size: u64,
}

/// Размер каждой папки модов сборки (у отдельной игры — размер всей игры)
#[tauri::command]
pub async fn mod_sizes(st: St<'_>, id: String) -> Res<Vec<SizeOf>> {
    let i = st.snapshot().inst(&id).cloned().ok_or("Сборка не найдена")?;
    let jobs: Vec<(i64, PathBuf)> = i.mods.iter().map(|m| (m.mod_id, if m.standalone { i.dir() } else { i.mod_root(m) })).collect();
    let list = tauri::async_runtime::spawn_blocking(move || {
        jobs.into_iter().map(|(mod_id, p)| SizeOf { mod_id, size: dir_size(&p) }).collect::<Vec<_>>()
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(list)
}

/// Размеры всех сборок — для сортировки библиотеки
#[tauri::command]
pub async fn inst_sizes(st: St<'_>) -> Res<std::collections::HashMap<String, u64>> {
    let jobs: Vec<(String, PathBuf)> = st.snapshot().instances.iter().map(|i| (i.id.clone(), i.dir())).collect();
    let list = tauri::async_runtime::spawn_blocking(move || {
        jobs.into_iter().map(|(id, p)| (id, dir_size(&p))).collect::<Vec<_>>()
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(list.into_iter().collect())
}

/// Пересканирует папку mods/ сборки: новые папки добавляет в список, исчезнувшие убирает.
/// У отдельной игры в mods/ лежит сама игра, поэтому её не сканируем.
#[tauri::command]
pub fn mods_rescan(st: St, id: String) -> Res<State> {
    let snap = st.snapshot();
    let Some(i) = snap.inst(&id) else { return Err("Сборка не найдена".into()) };
    if i.mods.iter().any(|m| m.standalone) {
        return Ok(snap);
    }
    let mods_dir = i.dir().join("mods");
    let helper_images = mods_dir.join("images").join("cfd_key_left.png").is_file();
    struct Found {
        folder: String,
        compat: crate::state::Compat,
    }
    let mut found: Vec<Found> = vec![];
    if let Ok(rd) = fs::read_dir(&mods_dir) {
        for e in rd.flatten() {
            let p = e.path();
            if !p.is_dir() {
                continue;
            }
            let folder = e.file_name().to_string_lossy().to_string();
            let low = folder.to_lowercase();
            // служебные папки скриптов/очков и скрытые не считаем модами
            if low.starts_with('.') || matches!(low.as_str(), "scripts" | "cfd_scores" | "__macosx") || (low == "images" && helper_images) {
                continue;
            }
            let compat = catalog::scan(&p);
            found.push(Found { folder, compat });
        }
    }
    st.tx(|s| {
        let j = s.inst_mut(&id).ok_or("Сборка не найдена")?;
        j.mods.retain(|m| m.standalone || (mods_dir.join(&m.folder).is_dir() && !(helper_images && m.folder.eq_ignore_ascii_case("images"))));
        // название мода из каталога могло остаться без папки — скин на него больше не ссылается
        if let Some(sk) = &j.skin {
            if sk.mod_folder != skins::BUILTIN && !j.mods.iter().any(|x| x.folder == sk.mod_folder) {
                j.skin = None;
            }
        }
        for f in found {
            if j.mods.iter().any(|m| m.folder == f.folder) {
                continue;
            }
            let mut mid = -now_ms();
            while j.mods.iter().any(|m| m.mod_id == mid) {
                mid -= 1;
            }
            let score = game::engine_score_capable_dir(&i.dir(), &i.engine);
            let m = crate::state::Mod {
                mod_id: mid,
                name: f.folder.clone(),
                version: "папка в сборке".into(),
                folder: f.folder,
                flags: crate::state::Flags { skins: f.compat.skins, multi: f.compat.multi, score },
                compat: f.compat,
                standalone: false,
                playtime: 0,
                game_engine: None,
            };
            if m.flags.score {
                game::apply_score(&*j, &m, true);
            }
            j.mods.push(m);
        }
        Ok(s.clone())
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportArgs {
    #[serde(default)]
    pub inst_id: Option<String>,
    /// archive или folder
    pub kind: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    state: State,
    inst_id: Option<String>,
    note: Option<String>,
}

fn local_mod_id(st: &AppState) -> i64 {
    let snap = st.snapshot();
    let mut id = -now_ms();
    while snap.instances.iter().any(|i| i.mods.iter().any(|m| m.mod_id == id)) {
        id -= 1;
    }
    id
}

/// Импорт мода с диска: архив или папка. Без inst_id создаётся новая сборка.
#[tauri::command]
pub async fn local_import(app: AppHandle, win: WebviewWindow, a: ImportArgs) -> Res<Imported> {
    let st = app.state::<AppState>();
    if let Some(id) = &a.inst_id {
        let snap = st.snapshot();
        let i = snap.inst(id).ok_or("Сборка не найдена")?;
        if i.mods.iter().any(|m| m.standalone) {
            return Err("Нельзя добавить мод в отдельную игру — импортируй его в другую сборку.".into());
        }
    }
    let archive = match a.kind.as_str() {
        "archive" => true,
        "folder" => false,
        _ => return Err("Неизвестный способ импорта".into()),
    };
    let picked = pick(&app, &win, if archive { Pick::Archives } else { Pick::Folder }).await?;
    let Some(path) = picked.and_then(|v| v.into_iter().next()) else {
        return Ok(Imported { state: st.snapshot(), inst_id: None, note: None });
    };
    let raw = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "mod".into());
    let name = if archive {
        let low = raw.to_lowercase();
        let mut cut = raw.len();
        for suf in [".tar.gz", ".tgz", ".zip", ".7z", ".rar"] {
            if low.ends_with(suf) {
                cut = raw.len() - suf.len();
                break;
            }
        }
        let n = raw[..cut].trim().to_string();
        if n.is_empty() { "Мод".into() } else { n }
    } else {
        raw.clone()
    };
    let name: String = name.chars().take(80).collect();
    let meta = fs::metadata(&path).ok();
    let date = meta
        .as_ref()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or_else(|| now_ms() / 1000);
    let file = ModFile { id: 0, file: raw.clone(), url: String::new(), size: meta.map(|m| m.len()).unwrap_or(0), date };
    st.downloads.stage(if archive { "Распаковываем архив мода…" } else { "Копируем папку мода…" });
    let staged = if archive { catalog::stage_archive(&path, &raw).await? } else { catalog::stage_folder(&path, &name).await? };
    let mod_id = local_mod_id(&st);
    let r = install_staged(&st, a.inst_id.as_deref(), None, None, mod_id, &name, &file, &staged).await;
    catalog::discard(&staged);
    let o = r?;
    Ok(Imported { state: o.state, inst_id: Some(o.inst_id), note: o.note })
}

/* ---------- Загрузки, запуск, бинды ---------- */
#[tauri::command]
pub fn dl_list(st: St) -> Vec<crate::downloads::TaskInfo> {
    st.downloads.snap()
}
#[derive(Deserialize)]
pub struct DlAct {
    id: u64,
    act: String,
}
#[tauri::command]
pub fn dl_act(st: St, d: DlAct) {
    st.downloads.act(d.id, &d.act);
}

#[tauri::command]
pub async fn game_play(app: AppHandle, id: String) -> Res<()> {
    game::play(app, id).await
}

#[tauri::command]
pub async fn game_play_opponent(app: AppHandle, id: String) -> Res<()> {
    let cfg = session::SessionFile {
        v: 1,
        id: String::new(),
        mode: "opponent".into(),
        role: "opp".into(),
        multi: false,
        auto_start: false,
        opponent_mode: true,
        song_key: String::new(),
        song_display: String::new(),
        song_name: String::new(),
        diff: String::new(),
        diff_index: 1,
        folder: String::new(),
    };
    game::play_session(app, id, Some(cfg)).await
}

/// Список доступных песен сборки для выбора в мультиплеере.
#[tauri::command]
pub fn lobby_songs(st: St, inst_id: Option<String>) -> Res<Vec<session::SongEntry>> {
    let id = match inst_id.or_else(|| st.lobby.inst_id()) {
        Some(x) => x,
        None => return Ok(vec![]),
    };
    let i = st.snapshot().inst(&id).cloned().ok_or("Сборка не найдена")?;
    Ok(session::list_songs(&i))
}

#[tauri::command]
pub fn log_get(st: St, id: String) -> String {
    let Some(i) = st.snapshot().inst(&id).cloned() else { return String::new() };
    let bytes = fs::read(i.dir().join("latest.log")).unwrap_or_default();
    let txt = String::from_utf8_lossy(&bytes);
    let n = txt.chars().count();
    txt.chars().skip(n.saturating_sub(20000)).collect()
}

#[derive(Deserialize)]
pub struct KeysArgs {
    id: String,
    keybinds: Keybinds,
}
#[tauri::command]
pub fn inst_keys(st: St, d: KeysArgs) -> Res<State> {
    st.update(|s| {
        if let Some(i) = s.inst_mut(&d.id) {
            i.keybinds = d.keybinds.clone();
        }
    })
}
#[tauri::command]
pub fn keys_apply_all(st: St) -> Res<State> {
    st.update(|s| {
        let k = s.settings.keybinds.clone();
        for i in &mut s.instances {
            i.keybinds = k.clone();
        }
    })
}

/* ---------- Музыка лаунчера ---------- */
#[derive(Clone, Copy)]
enum Pick {
    Audio,
    AudioMany,
    Image,
    Folder,
    Archives,
}

/// Диалог выбора файла/папки. Блокирует поток — вызывать из spawn_blocking.
fn pick_blocking(app: &AppHandle, win: &WebviewWindow, kind: Pick) -> Option<Vec<PathBuf>> {
    let (tx, rx) = std::sync::mpsc::channel::<Option<Vec<PathBuf>>>();
    let b = app.dialog().file().set_parent(win);
    let one = |r: Option<tauri_plugin_dialog::FilePath>| r.and_then(|p| p.into_path().ok()).map(|p| vec![p]);
    match kind {
        Pick::AudioMany => b.add_filter("Аудио", &["mp3", "ogg", "wav", "flac", "m4a"]).pick_files(move |r| {
            let _ = tx.send(r.map(|v| v.into_iter().filter_map(|p| p.into_path().ok()).collect()));
        }),
        Pick::Audio => b.add_filter("Аудио", &["mp3", "ogg", "wav", "flac", "m4a"]).pick_file(move |r| {
            let _ = tx.send(one(r));
        }),
        Pick::Image => b.add_filter("Изображения", &["png", "jpg", "jpeg", "webp", "gif", "bmp"]).pick_file(move |r| {
            let _ = tx.send(one(r));
        }),
        Pick::Folder => b.pick_folder(move |r| {
            let _ = tx.send(one(r));
        }),
        Pick::Archives => b.add_filter("Архивы модов", &["zip", "7z", "rar", "tgz", "gz", "tar"]).pick_file(move |r| {
            let _ = tx.send(one(r));
        }),
    }
    rx.recv().ok().flatten()
}

async fn pick(app: &AppHandle, win: &WebviewWindow, kind: Pick) -> Res<Option<Vec<PathBuf>>> {
    let (app, win) = (app.clone(), win.clone());
    tauri::async_runtime::spawn_blocking(move || pick_blocking(&app, &win, kind)).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn music_add(app: AppHandle, win: WebviewWindow) -> Res<State> {
    let files = pick(&app, &win, Pick::AudioMany).await?;
    let st = app.state::<AppState>();
    let Some(files) = files.filter(|f| !f.is_empty()) else { return Ok(st.snapshot()) };
    let dir = st.music_dir();
    st.tx(|s| {
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        for src in &files {
            let id = format!("{}{}", base36(now_ms() as u64), &crate::state::new_id()[8..]);
            let ext = src.extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase())).unwrap_or_default();
            fs::copy(src, dir.join(format!("{id}{ext}"))).map_err(|e| e.to_string())?;
            let title = src.file_stem().map(|x| x.to_string_lossy().chars().take(80).collect()).unwrap_or_default();
            s.music.push(Track { id: id.clone(), title, file: format!("{id}{ext}"), source: "upload".into(), unlocked: false, key: None });
        }
        Ok(s.clone())
    })
}

#[tauri::command]
pub fn music_url(st: St, id: String) -> Option<String> {
    // закрытые треки не воспроизводятся
    let s = st.snapshot();
    let t = s.music.iter().find(|x| x.id == id && x.unlocked)?;
    Some(st.music_dir().join(&t.file).to_string_lossy().into_owned())
}

#[tauri::command]
pub fn music_buy(st: St, id: String) -> Res<State> {
    st.tx(|s| {
        let c = s.coins();
        let Some(t) = s.music.iter_mut().find(|x| x.id == id) else { return Ok(s.clone()) };
        if t.unlocked {
            return Ok(s.clone());
        }
        if c < crate::state::MUSIC_PRICE {
            return Err(format!("Не хватает коинов: нужно {}, у тебя {c}", crate::state::MUSIC_PRICE));
        }
        t.unlocked = true;
        s.wallet.spent += crate::state::MUSIC_PRICE;
        Ok(s.clone())
    })
}

#[tauri::command]
pub fn music_remove(st: St, id: String) -> Res<State> {
    let dir = st.music_dir();
    st.tx(|s| {
        if let Some(t) = s.music.iter().find(|x| x.id == id) {
            let _ = fs::remove_file(dir.join(&t.file));
        }
        s.music.retain(|x| x.id != id);
        Ok(s.clone())
    })
}

#[tauri::command]
pub fn open_url(app: AppHandle, u: String) {
    if u.starts_with("https://github.com/") {
        let _ = app.opener().open_url(u, None::<&str>);
    }
}

/* ---------- Оформление ---------- */
#[tauri::command]
pub async fn wallpaper_set(app: AppHandle, win: WebviewWindow) -> Res<State> {
    let st = app.state::<AppState>();
    let Some(src) = pick(&app, &win, Pick::Image).await?.and_then(|f| f.into_iter().next()) else { return Ok(st.snapshot()) };
    let dir = st.wallpaper_dir();
    st.tx(|s| {
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let ext = src.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_else(|| "png".into());
        let name = format!("wp-{}.{ext}", crate::state::new_id());
        fs::copy(&src, dir.join(&name)).map_err(|e| format!("Не удалось скопировать обои: {e}"))?;
        if let Some(old) = s.settings.wallpaper.replace(name) {
            let _ = fs::remove_file(dir.join(old));
        }
        Ok(s.clone())
    })
}
#[tauri::command]
pub fn wallpaper_clear(st: St) -> Res<State> {
    let dir = st.wallpaper_dir();
    st.tx(|s| {
        if let Some(old) = s.settings.wallpaper.take() {
            let _ = fs::remove_file(dir.join(old));
        }
        Ok(s.clone())
    })
}
#[tauri::command]
pub fn wallpaper_path(st: St) -> Option<String> {
    let w = st.snapshot().settings.wallpaper?;
    Some(st.wallpaper_dir().join(w).to_string_lossy().into_owned())
}
/// Папка для новых сборок (уже созданные остаются на месте)
#[tauri::command]
pub async fn games_dir_set(app: AppHandle, win: WebviewWindow) -> Res<State> {
    let st = app.state::<AppState>();
    let Some(dir) = pick(&app, &win, Pick::Folder).await?.and_then(|f| f.into_iter().next()) else { return Ok(st.snapshot()) };
    st.update(|s| s.settings.games_dir = dir.to_string_lossy().into_owned())
}

/* ---------- Скины ---------- */
#[derive(Serialize)]
pub struct SkinView {
    #[serde(flatten)]
    e: skins::SkinEntry,
    locked: bool,
}
#[tauri::command]
pub fn skins_list(st: St, id: String) -> Vec<SkinView> {
    let Some(i) = st.snapshot().inst(&id).cloned() else { return vec![] };
    if lock(&st.running).is_empty() {
        skins::restore_instance(&i); // вернуть моды и игру в исходный вид, чтобы увидеть все скины
    }
    let s = st.snapshot();
    skins::list(&i)
        .into_iter()
        .filter_map(|x| {
            let locked = if x.mod_folder == skins::BUILTIN {
                !shop::skin_free(&s, &format!("builtin|{}", x.char_id), &x.char_id)
            } else {
                let mm = i.mods.iter().find(|y| y.folder == x.mod_folder)?;
                !shop::skin_free(&s, &format!("{}|{}", mm.mod_id, x.char_id), &x.char_id)
            };
            Some(SkinView { e: x, locked })
        })
        .collect()
}

#[derive(Deserialize)]
pub struct SkinSet {
    id: String,
    #[serde(default, rename = "mod")]
    mod_folder: String,
    #[serde(default)]
    char: String,
}
#[tauri::command]
pub fn skins_set(st: St, d: SkinSet) -> Res<State> {
    st.tx(|s| {
        let snap = s.clone();
        let Some(i) = s.inst_mut(&d.id) else { return Ok(snap) };
        if d.mod_folder == skins::BUILTIN {
            if skins::builtin(&d.char).is_none() {
                i.skin = None;
                return Ok(s.clone());
            }
            if !shop::skin_free(&snap, &format!("builtin|{}", d.char), &d.char) {
                return Err("Скин закрыт: выбей его в кейсе или выкупи в магазине".into());
            }
            i.skin = Some(crate::state::Skin { mod_folder: skins::BUILTIN.into(), char: d.char.clone() });
            return Ok(s.clone());
        }
        let mm = i.mods.iter().find(|x| x.folder == d.mod_folder && !x.standalone).cloned();
        if let Some(mm) = &mm {
            if !shop::skin_free(&snap, &format!("{}|{}", mm.mod_id, d.char), &d.char) {
                return Err("Скин закрыт: выбей его в кейсе или выкупи в магазине".into());
            }
        }
        i.skin = if !d.mod_folder.is_empty() && skins::id_ok(&d.char) && mm.is_some() { Some(crate::state::Skin { mod_folder: d.mod_folder.clone(), char: d.char.clone() }) } else { None };
        Ok(s.clone())
    })
}

/* ---------- Редактор песен ---------- */
#[tauri::command]
pub fn song_list(st: St) -> Vec<songs::Summary> {
    songs::list(&st.songs_dir())
}
#[tauri::command]
pub fn song_create(st: St, d: songs::CreateArgs) -> Res<songs::Project> {
    songs::create(&st.songs_dir(), d)
}
#[tauri::command]
pub fn song_get(st: St, id: String) -> Res<songs::Project> {
    songs::get(&st.songs_dir(), &id)
}
#[tauri::command]
pub fn song_save(st: St, p: Value) -> Res<bool> {
    songs::save(&st.songs_dir(), &p)
}
#[tauri::command]
pub fn song_delete(st: St, id: String) -> Res<bool> {
    songs::del(&st.songs_dir(), &id)
}

#[derive(Deserialize)]
pub struct AudioArgs {
    id: String,
    kind: String,
}
#[tauri::command]
pub async fn song_audio(app: AppHandle, win: WebviewWindow, d: AudioArgs) -> Res<songs::Project> {
    if !["inst", "voices"].contains(&d.kind.as_str()) {
        return Err("Неверный тип аудио".into());
    }
    let files = pick(&app, &win, Pick::Audio).await?;
    let st = app.state::<AppState>();
    match files.and_then(|f| f.into_iter().next()) {
        None => songs::get(&st.songs_dir(), &d.id),
        Some(src) => songs::set_audio(&st.songs_dir(), &d.id, &d.kind, &src),
    }
}
#[tauri::command]
pub fn song_url(st: St, d: AudioArgs) -> Res<Option<String>> {
    Ok(songs::audio_path(&st.songs_dir(), &d.id, &d.kind)?.map(|p| p.to_string_lossy().into_owned()))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportArgs {
    id: String,
    inst_id: String,
}
#[tauri::command]
pub async fn song_export(st: St<'_>, d: ExportArgs) -> Res<State> {
    let inst = st.snapshot().inst(&d.inst_id).cloned().ok_or("Сборка не найдена")?;
    let r = songs::export_to(&st.data, &st.songs_dir(), &d.id, &inst).await?;
    st.tx(|s| {
        let j = s.inst_mut(&d.inst_id).ok_or("Сборка не найдена")?;
        if let Some(ex) = j.mods.iter_mut().find(|x| x.folder == r.folder) {
            ex.name = r.name.clone();
        } else {
            let score = game::engine_score_capable_dir(&inst.dir(), &inst.engine);
            j.mods.push(crate::state::Mod {
                mod_id: -now_ms(),
                name: r.name.clone(),
                version: "Своя песня".into(),
                folder: r.folder.clone(),
                compat: crate::state::Compat { skins: true, multi: true, why: vec![] },
                flags: crate::state::Flags { skins: true, multi: true, score },
                standalone: false,
                playtime: 0,
                game_engine: None,
            });
        }
        Ok(s.clone())
    })
}

/* ---------- Мультиплеер ---------- */
fn nick_of(n: &str) -> String {
    let t: String = n.trim().chars().take(24).collect();
    if t.is_empty() { "Игрок".into() } else { t }
}
fn my_info(i: &Instance, nick: &str) -> PlayerInfo {
    let engine = i
        .mods
        .iter()
        .find(|m| m.standalone)
        .and_then(|m| m.game_engine.clone())
        .unwrap_or_else(|| i.engine.clone());
    PlayerInfo {
        name: nick_of(nick),
        engine,
        tag: i.engine_tag.clone().unwrap_or_default(),
        mods: i.mods.iter().filter(|x| x.mod_id > 0).map(|x| ModBrief { mod_id: x.mod_id, name: x.name.clone(), version: x.version.clone() }).collect(), // синхронизируем только моды из каталога
    }
}
fn port_of(v: &Value) -> u16 {
    let n = v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())).map(|x| x.floor()).filter(|x| *x != 0.0 && x.is_finite()).unwrap_or(7777.0);
    n.clamp(1024.0, 65535.0) as u16
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LobbyArgs {
    inst_id: String,
    #[serde(default)]
    nick: String,
    #[serde(default)]
    host: String,
    #[serde(default)]
    port: Value,
}

#[tauri::command]
pub async fn lobby_host(st: St<'_>, d: LobbyArgs) -> Res<()> {
    let i = st.snapshot().inst(&d.inst_id).cloned().ok_or("Выбери сборку")?;
    let lobby = st.lobby.clone();
    lobby.host(my_info(&i, &d.nick), port_of(&d.port)).await;
    lobby.set_inst(&d.inst_id);
    lobby.push();
    Ok(())
}
#[tauri::command]
pub fn lobby_join(st: St, d: LobbyArgs) -> Res<()> {
    let i = st.snapshot().inst(&d.inst_id).cloned().ok_or("Выбери сборку")?;
    let ok = !d.host.is_empty() && d.host.len() <= 100 && d.host.chars().all(|c| c.is_ascii_alphanumeric() || "._:-".contains(c));
    if !ok {
        return Err("Неверный адрес".into());
    }
    let lobby = st.lobby.clone();
    lobby.join(my_info(&i, &d.nick), d.host.clone(), port_of(&d.port));
    lobby.set_inst(&d.inst_id);
    lobby.push();
    Ok(())
}
#[tauri::command]
pub fn lobby_ready(st: St, on: bool) {
    st.lobby.set_ready(on);
}
#[tauri::command]
pub fn lobby_start(st: St) -> Res<()> {
    st.lobby.start_match()
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomArgs {
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    metric: Option<String>,
    #[serde(default)]
    host_role: Option<String>,
    #[serde(default)]
    song_id: Option<String>,
    #[serde(default)]
    clear_song: Option<bool>,
}
#[tauri::command]
pub fn lobby_config(st: St, d: RoomArgs) -> Res<()> {
    let mut song: Option<Option<session::SongEntry>> = None;
    if d.clear_song.unwrap_or(false) {
        song = Some(None);
    } else if let Some(sid) = d.song_id.filter(|s| !s.is_empty()) {
        let inst = st.lobby.inst_id().ok_or("Нет подключения")?;
        let i = st.snapshot().inst(&inst).cloned().ok_or("Сборка не найдена")?;
        let e = session::find_song(&i, &sid).ok_or("Песня не найдена в сборке")?;
        song = Some(Some(e));
    }
    st.lobby.set_room(d.mode, d.metric, d.host_role, song)
}
#[tauri::command]
pub fn lobby_round_reset(st: St) -> Res<()> {
    st.lobby.reset_round()
}
#[tauri::command]
pub fn lobby_leave(st: St) {
    if let Some(i) = st.lobby.inst_id().and_then(|id| st.snapshot().inst(&id).cloned()) {
        game::clean_opp(&i);
        if lock(&st.running).is_empty() {
            session::cleanup_runtime(&i);
        }
    }
    st.lobby.reset();
    st.lobby.push();
}
/// Скачивает недостающие моды из каталога (те же версии, что у соперника)
#[tauri::command]
pub async fn lobby_sync(st: St<'_>) -> Res<State> {
    let inst_id = st.lobby.inst_id().ok_or("Нет подключения")?;
    let i = st.snapshot().inst(&inst_id).cloned().ok_or("Нет подключения")?;
    let peer = st.lobby.peer().ok_or("Нет подключения")?;
    let need: Vec<ModBrief> = peer.mods.into_iter().filter(|pm| pm.mod_id > 0 && !i.mods.iter().any(|x| x.mod_id == pm.mod_id && x.version == pm.version)).collect();
    for pm in need {
        let d = catalog::details(pm.mod_id).await?;
        let f = d.files.iter().find(|x| x.file == pm.version).or(d.files.first()).cloned();
        if let Some(f) = f {
            install_mod(&st, Some(&inst_id), None, None, pm.mod_id, &pm.name, &f).await?;
        }
    }
    if let Some(cur) = st.snapshot().inst(&inst_id).cloned() {
        st.lobby.update_me(my_info(&cur, &st.lobby.my_name()));
    }
    Ok(st.snapshot())
}

/* ---------- Магазин ---------- */
fn running_none(st: &AppState) -> bool {
    lock(&st.running).is_empty()
}
#[tauri::command]
pub fn shop_catalog(st: St) -> shop::Catalog {
    shop::catalog(&st.snapshot(), running_none(&st))
}
#[tauri::command]
pub fn shop_open(st: St, kind: String) -> Res<shop::OpenResult> {
    if !["skin", "music"].contains(&kind.as_str()) {
        return Err("Неизвестный кейс".into());
    }
    let (dir, restore) = (st.music_dir(), running_none(&st));
    st.tx(|s| shop::open(s, &kind, &dir, restore)) // предмет выдаётся сразу, анимация только показывает результат
}
#[derive(Deserialize)]
pub struct BuyArgs {
    kind: String,
    key: String,
}
#[tauri::command]
pub fn shop_buy(st: St, d: BuyArgs) -> Res<State> {
    if !["skin", "music"].contains(&d.kind.as_str()) {
        return Err("Неизвестный тип".into());
    }
    let (dir, restore) = (st.music_dir(), running_none(&st));
    st.tx(|s| {
        shop::buy(s, &d.kind, &d.key, &dir, restore)?;
        Ok(s.clone())
    })
}

/* ---------- Окно ---------- */
#[tauri::command]
pub fn win(window: WebviewWindow, a: String) {
    match a.as_str() {
        "min" => {
            let _ = window.minimize();
        }
        "max" => {
            if window.is_maximized().unwrap_or(false) {
                let _ = window.unmaximize();
            } else {
                let _ = window.maximize();
            }
        }
        "close" => {
            let _ = window.close();
        }
        "drag" => {
            let _ = window.start_dragging();
        }
        _ => {}
    }
}
