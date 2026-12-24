//! Скины BF: подмена bf-персонажа в модах сборки и встроенные скины лаунчера.
use crate::state::{Instance, Mod};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Специальный «мод» для встроенных скинов лаунчера.
pub const BUILTIN: &str = "__builtin__";
const BUILTIN_SUB: &str = "Встроенный скин";

struct Cfg {
    dir: &'static str,
    ext: &'static str,
}
fn cfg(engine: &str) -> Option<Cfg> {
    match engine {
        "Psych Engine" => Some(Cfg { dir: "characters", ext: ".json" }),
        "Codename Engine" => Some(Cfg { dir: "data/characters", ext: ".xml" }),
        _ => None,
    }
}

fn re(cell: &'static OnceLock<Regex>, p: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(p).unwrap())
}
fn bf_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"(?i)^(bf|boyfriend)")
}
fn bf_sub_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"(?i)^(bf|boyfriend)_.+")
}
fn dead_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"(?i)dead|death|gameover|game-over")
}
pub fn id_ok(s: &str) -> bool {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"^[\w.-]+$").is_match(s)
}

/* ---------- Встроенные скины ---------- */
pub struct Builtin {
    pub id: &'static str,
    pub name: &'static str,
    pub sprite: &'static str,
    pub psych_json: &'static str,
    pub cne_xml: &'static str,
    pub sprite_xml: &'static str,
    pub sprite_png: &'static [u8],
    pub icon_png: &'static [u8],
}

macro_rules! builtin {
    ($id:literal, $name:literal, $sprite:literal) => {
        Builtin {
            id: $id,
            name: $name,
            sprite: $sprite,
            psych_json: include_str!(concat!("../assets/skins/", $id, "/psych.json")),
            cne_xml: include_str!(concat!("../assets/skins/", $id, "/cne.xml")),
            sprite_xml: include_str!(concat!("../assets/skins/", $id, "/sprite.xml")),
            sprite_png: include_bytes!(concat!("../assets/skins/", $id, "/sprite.png")),
            icon_png: include_bytes!(concat!("../assets/skins/", $id, "/icon.png")),
        }
    };
}

pub static BUILTINS: &[Builtin] = &[
    builtin!("impostor-red", "Red Impostor", "cfd_impostor_red"),
    builtin!("impostor-green", "Green Impostor", "cfd_impostor_green"),
    builtin!("impostor-white", "White Impostor", "cfd_impostor_white"),
    builtin!("impostor-pink", "Pink Impostor", "cfd_impostor_pink"),
    builtin!("impostor-grey", "Grey Impostor", "cfd_impostor_grey"),
    builtin!("impostor-black", "Black Impostor", "cfd_impostor_black"),
    builtin!("stickman", "Stickman", "cfd_stickman"),
    builtin!("kapi", "Kapi", "cfd_kapi"),
];

pub fn builtin(id: &str) -> Option<&'static Builtin> {
    BUILTINS.iter().find(|b| b.id == id)
}

/// Движок сборки: у отдельной игры он записан в моде, у обычной — в самой сборке.
pub fn engine_of(i: &Instance) -> &str {
    i.mods
        .iter()
        .find(|m| m.standalone)
        .and_then(|m| m.game_engine.as_deref())
        .unwrap_or(&i.engine)
}

/// Поддерживает ли сборка скины (Psych 0.4+ с JSON-персонажами или Codename Engine).
pub fn supported(i: &Instance) -> bool {
    let engine = engine_of(i);
    cfg(engine).is_some() && crate::game::engine_score_capable_dir(&i.dir(), engine)
}

/// Корень для подмены в самой игре (вне модов конкретного мода):
/// Psych — общая папка mods/ (её файлы перекрывают assets/), CNE — assets/ (подменяем с бэкапом).
fn override_root(i: &Instance, engine: &str) -> Option<PathBuf> {
    match engine {
        "Psych Engine" => Some(i.dir().join("mods")),
        "Codename Engine" => Some(i.dir().join("assets")),
        _ => None,
    }
}

#[derive(Serialize, Deserialize, Default)]
struct Marker {
    #[serde(default)]
    files: Vec<String>,
    #[serde(default)]
    backups: Vec<String>,
}

fn marker_of(root: &Path) -> Option<Marker> {
    serde_json::from_str(&fs::read_to_string(root.join("cfd_skin.json")).ok()?).ok()
}

fn safe(s: &str) -> bool {
    !s.is_empty() && !s.contains("..") && !Path::new(s).is_absolute()
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SkinEntry {
    #[serde(rename = "mod")]
    pub mod_folder: String,
    pub mod_name: String,
    #[serde(rename = "char")]
    pub char_id: String,
    /// Отображаемое имя скина
    pub name: String,
}

/// Встроенные скины + все BF-подобные персонажи из модов сборки (кроме файлов, которые положил сам лаунчер)
/// Папка `mods/images` — внутренняя папка лаунчера с картинками оверлея мультиплеера,
/// а не настоящий мод. Такую папку нельзя считать модом и применять к ней скины/очки.
pub fn is_helper_mod(i: &Instance, m: &Mod) -> bool {
    m.folder.eq_ignore_ascii_case("images") && i.mod_root(m).join("cfd_key_left.png").is_file()
}

pub fn list(i: &Instance) -> Vec<SkinEntry> {
    if !supported(i) {
        return vec![];
    }
    let Some(c) = cfg(engine_of(i)) else { return vec![] };
    let mut out: Vec<SkinEntry> = BUILTINS
        .iter()
        .map(|b| SkinEntry {
            mod_folder: BUILTIN.into(),
            mod_name: BUILTIN_SUB.into(),
            char_id: b.id.into(),
            name: b.name.into(),
        })
        .collect();
    for m in &i.mods {
        if m.standalone || is_helper_mod(i, m) {
            continue;
        }
        let root = i.mod_root(m);
        let d = root.join(c.dir);
        let Ok(rd) = fs::read_dir(&d) else { continue };
        let ours = marker_of(&root).map(|m| m.files).unwrap_or_default();
        let mut names: Vec<String> = rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        names.sort();
        for f in names {
            let Some(id) = f.strip_suffix(c.ext) else { continue };
            if !bf_re().is_match(id) || dead_re().is_match(id) || !id_ok(id) {
                continue;
            }
            if ours.contains(&format!("{}/{}", c.dir, f)) {
                continue;
            }
            out.push(SkinEntry {
                mod_folder: m.folder.clone(),
                mod_name: m.name.clone(),
                char_id: id.to_string(),
                name: id.to_string(),
            });
        }
    }
    out
}

fn assets(engine: &str, src_root: &Path, file: &Path) -> Vec<String> {
    let txt = fs::read_to_string(file).unwrap_or_default();
    let mut out: Vec<String> = vec![];
    if engine == "Psych Engine" {
        if let Ok(j) = serde_json::from_str::<serde_json::Value>(&txt) {
            if let Some(img) = j["image"].as_str().filter(|s| safe(s)) {
                for e in [".png", ".xml", ".txt"] {
                    out.push(format!("images/{img}{e}"));
                }
            }
            if let Some(ic) = j["healthicon"].as_str().filter(|s| safe(s)) {
                out.push(format!("images/icons/icon-{ic}.png"));
                out.push(format!("images/icons/{ic}.png"));
            }
        }
    } else {
        let sp = Regex::new(r#"\bsprite="([^"]+)""#).unwrap().captures(&txt).map(|c| c[1].to_string());
        let ic = Regex::new(r#"\bicon="([^"]+)""#).unwrap().captures(&txt).map(|c| c[1].to_string());
        if let Some(sp) = sp.filter(|s| safe(s)) {
            for b in [format!("images/characters/{sp}"), format!("images/{sp}")] {
                for e in [".png", ".xml"] {
                    out.push(format!("{b}{e}"));
                }
            }
        }
        if let Some(ic) = ic.filter(|s| safe(s)) {
            // CNE: новый формат — папка icons/<icon>/icon.png, старый — icons/<icon>.png
            out.push(format!("images/icons/{ic}/icon.png"));
            out.push(format!("images/icons/{ic}.png"));
        }
    }
    out.into_iter().filter(|r| src_root.join(r).exists()).collect()
}

fn put(dst_root: &Path, rel: &str, src_file: &Path, mk: &mut Marker) -> std::io::Result<()> {
    let dest = dst_root.join(rel);
    if let (Ok(a), Ok(b)) = (dest.canonicalize(), src_file.canonicalize()) {
        if a == b {
            return Ok(());
        }
    }
    if let Some(p) = dest.parent() {
        fs::create_dir_all(p)?;
    }
    if dest.exists() && !mk.files.iter().any(|f| f == rel) {
        // оригинал мода — убираем в бэкап
        let b = dst_root.join("cfd_backup").join(rel);
        if let Some(p) = b.parent() {
            fs::create_dir_all(p)?;
        }
        let _ = fs::remove_file(&b);
        fs::rename(&dest, &b)?;
        mk.backups.push(rel.to_string());
    }
    fs::copy(src_file, &dest)?;
    if !mk.files.iter().any(|f| f == rel) {
        mk.files.push(rel.to_string());
    }
    Ok(())
}

fn put_bytes(dst_root: &Path, rel: &str, data: &[u8], mk: &mut Marker) -> std::io::Result<()> {
    let dest = dst_root.join(rel);
    if let Some(p) = dest.parent() {
        fs::create_dir_all(p)?;
    }
    if dest.exists() && !mk.files.iter().any(|f| f == rel) {
        let b = dst_root.join("cfd_backup").join(rel);
        if let Some(p) = b.parent() {
            fs::create_dir_all(p)?;
        }
        let _ = fs::remove_file(&b);
        fs::rename(&dest, &b)?;
        mk.backups.push(rel.to_string());
    }
    fs::write(&dest, data)?;
    if !mk.files.iter().any(|f| f == rel) {
        mk.files.push(rel.to_string());
    }
    Ok(())
}

/// Какие персонажи сборки подменяем: bf, boyfriend, а также bf_* и boyfriend_*
fn targets(root: &Path, c: &Cfg) -> Vec<String> {
    let mut ids: Vec<String> = vec!["bf".into(), "boyfriend".into()];
    if let Ok(rd) = fs::read_dir(root.join(c.dir)) {
        let mut extra: Vec<String> = vec![];
        for e in rd.flatten() {
            let f = e.file_name().to_string_lossy().to_string();
            if let Some(id) = f.strip_suffix(c.ext) {
                if bf_sub_re().is_match(id) && !dead_re().is_match(id) && id_ok(id) && !ids.contains(&id.to_string()) {
                    extra.push(id.to_string());
                }
            }
        }
        extra.sort();
        ids.extend(extra);
    }
    ids.into_iter().map(|id| format!("{}/{}{}", c.dir, id, c.ext)).collect()
}

fn restore_root(root: &Path) {
    let Some(mk) = marker_of(root) else { return };
    for rel in &mk.files {
        let _ = fs::remove_file(root.join(rel));
    }
    for rel in &mk.backups {
        let b = root.join("cfd_backup").join(rel);
        if b.exists() {
            if let Some(p) = root.join(rel).parent() {
                let _ = fs::create_dir_all(p);
            }
            let _ = fs::rename(&b, root.join(rel));
        }
    }
    let _ = fs::remove_file(root.join("cfd_skin.json"));
    let _ = fs::remove_dir_all(root.join("cfd_backup"));
}

/// Возвращает моду его оригинальные файлы
pub fn restore(i: &Instance, m: &Mod) {
    restore_root(&i.mod_root(m));
}

/// Снимает подмену со всех модов и с самой игры (вызывается, когда игра не запущена).
pub fn restore_instance(i: &Instance) {
    for m in &i.mods {
        restore(i, m);
    }
    let engine = engine_of(i);
    if let Some(r) = override_root(i, engine) {
        restore_root(&r);
    }
}

fn apply_builtin(root: &Path, engine: &str, c: &Cfg, b: &Builtin) -> std::io::Result<()> {
    let mut mk = Marker::default();
    let char_data = if engine == "Codename Engine" { b.cne_xml.as_bytes() } else { b.psych_json.as_bytes() };
    for t in targets(root, c) {
        put_bytes(root, &t, char_data, &mut mk)?;
    }
    put_bytes(root, &format!("images/characters/{}.png", b.sprite), b.sprite_png, &mut mk)?;
    put_bytes(root, &format!("images/characters/{}.xml", b.sprite), b.sprite_xml.as_bytes(), &mut mk)?;
    if engine == "Codename Engine" {
        put_bytes(root, &format!("images/icons/{}/icon.png", b.sprite), b.icon_png, &mut mk)?;
        put_bytes(root, &format!("images/icons/{}.png", b.sprite), b.icon_png, &mut mk)?;
    } else {
        put_bytes(root, &format!("images/icons/icon-{}.png", b.sprite), b.icon_png, &mut mk)?;
    }
    fs::write(root.join("cfd_skin.json"), serde_json::to_string(&mk).unwrap())?;
    Ok(())
}

/// Применяет выбранный скин к сборке (к модам с тумблером «Скины» и/или к самой игре).
pub fn apply(i: &Instance) -> std::io::Result<()> {
    let engine = engine_of(i);
    let Some(c) = cfg(engine) else { return Ok(()) };
    // сначала всегда возвращаем всё в исходный вид
    for m in &i.mods {
        restore(i, m);
    }
    if let Some(r) = override_root(i, engine) {
        restore_root(&r);
    }
    let Some(sel) = &i.skin else { return Ok(()) };
    if !supported(i) {
        return Ok(());
    }
    let standalone = i.mods.iter().any(|m| m.standalone);
    let non_standalone: Vec<&Mod> = i.mods.iter().filter(|m| !m.standalone && !is_helper_mod(i, m)).collect();
    let mut roots: Vec<PathBuf> = vec![];
    for m in &non_standalone {
        if m.flags.skins {
            roots.push(i.mod_root(m));
        }
    }
    // отдельные игры и сборки без модов (базовая игра) — подменяем BF в самой игре
    if standalone || non_standalone.is_empty() {
        if let Some(r) = override_root(i, engine) {
            roots.push(r);
        }
    }
    if roots.is_empty() {
        return Ok(());
    }
    if sel.mod_folder == BUILTIN {
        let Some(b) = builtin(&sel.char) else { return Ok(()) };
        for root in roots {
            apply_builtin(&root, engine, &c, b)?;
        }
        return Ok(());
    }
    let Some(src) = i.mods.iter().find(|x| x.folder == sel.mod_folder && !x.standalone) else { return Ok(()) };
    if !id_ok(&sel.char) {
        return Ok(());
    }
    let src_root = i.mod_root(src);
    let src_file: PathBuf = src_root.join(c.dir).join(format!("{}{}", sel.char, c.ext));
    if !src_file.exists() {
        return Ok(());
    }
    let need = assets(engine, &src_root, &src_file);
    for root in roots {
        let mut mk = Marker::default();
        for t in targets(&root, &c) {
            put(&root, &t, &src_file, &mut mk)?;
        }
        for rel in &need {
            put(&root, rel, &src_root.join(rel), &mut mk)?;
        }
        fs::write(root.join("cfd_skin.json"), serde_json::to_string(&mk).unwrap())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Skin;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cfd-skins-{}-{}", name, crate::state::now_ms()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn builtins_embedded() {
        assert_eq!(BUILTINS.len(), 8);
        for b in BUILTINS {
            assert!(builtin(b.id).is_some());
            assert!(!b.psych_json.is_empty());
            assert!(!b.cne_xml.is_empty());
            assert!(b.sprite_png.len() > 1000);
            assert!(b.icon_png.len() > 100);
            assert!(b.psych_json.contains(b.sprite));
            assert!(b.cne_xml.contains(b.sprite));
            assert!(b.sprite_xml.contains(b.sprite));
        }
        for id in ["impostor-red", "impostor-green", "impostor-white", "impostor-pink", "impostor-grey", "impostor-black", "stickman", "kapi"] {
            assert!(builtin(id).is_some(), "missing {id}");
        }
    }

    #[test]
    fn builtin_applies_to_cne_and_restores() {
        let d = tmp("cne");
        let bf_xml = d.join("assets/data/characters/bf.xml");
        fs::create_dir_all(bf_xml.parent().unwrap()).unwrap();
        fs::write(&bf_xml, b"ORIGINAL").unwrap();
        let mut i = Instance::default();
        i.id = "x".into();
        i.engine = "Codename Engine".into();
        i.dir = d.to_string_lossy().into_owned();
        i.skin = Some(Skin { mod_folder: BUILTIN.into(), char: "impostor-red".into() });
        apply(&i).unwrap();
        let new_bf = fs::read_to_string(&bf_xml).unwrap();
        assert!(new_bf.contains("cfd_impostor_red"));
        assert!(d.join("assets/images/characters/cfd_impostor_red.png").is_file());
        assert!(d.join("assets/images/characters/cfd_impostor_red.xml").is_file());
        assert!(d.join("assets/images/icons/cfd_impostor_red/icon.png").is_file());
        assert!(d.join("assets/data/characters/boyfriend.xml").is_file());
        restore_instance(&i);
        assert_eq!(fs::read_to_string(&bf_xml).unwrap(), "ORIGINAL");
        assert!(!d.join("assets/images/characters/cfd_impostor_red.png").exists());
        assert!(!d.join("assets/cfd_skin.json").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn builtin_applies_to_standalone_psych_mods() {
        let d = tmp("psych");
        fs::create_dir_all(d.join("mods/characters")).unwrap();
        let exe_marker = d.join("PsychEngine.exe");
        // маркеры Psych 0.4+ (FunkinLua / Lua_helper) для supported()
        fs::write(&exe_marker, b"FunkinLua Lua_helper").unwrap();
        let mut i = Instance::default();
        i.id = "y".into();
        i.engine = "Своя игра".into();
        i.dir = d.to_string_lossy().into_owned();
        i.mods.push(Mod { standalone: true, folder: "__game__".into(), game_engine: Some("Psych Engine".into()), ..Default::default() });
        i.skin = Some(Skin { mod_folder: BUILTIN.into(), char: "stickman".into() });
        apply(&i).unwrap();
        let bf = d.join("mods/characters/bf.json");
        assert!(bf.is_file());
        let txt = fs::read_to_string(&bf).unwrap();
        assert!(txt.contains("cfd_stickman"));
        assert!(d.join("mods/images/characters/cfd_stickman.png").is_file());
        assert!(d.join("mods/images/icons/icon-cfd_stickman.png").is_file());
        restore_instance(&i);
        assert!(!bf.exists());
        let _ = fs::remove_dir_all(&d);
    }
}
