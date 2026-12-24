//! Разбор распакованного архива мода: где настоящий корень мода, это мод или отдельная игра, под какой он движок.
//!
//! Архивы с GameBanana устроены по-разному: `Мод/data`, `mods/Мод/data`, `Мод/mods/Мод/data`, просто `data` в корне,
//! а бывает целая игра с exe. Раньше лаунчер поднимал только одну вложенную папку, и мод вида `mods/Мод/...`
//! оказывался на уровень глубже, чем нужно: движок его не видел, и песен в сборке не было.
use std::fs;
use std::path::{Path, PathBuf};

pub enum Kind {
    /// Целая игра со своим exe: ставится в сборку как есть и запускается сама
    Standalone { root: PathBuf },
    /// Обычный мод: `root` кладётся в `mods/<папка>`, `extra` — дополнительные моды из того же архива
    Mod { root: PathBuf, extra: Vec<PathBuf> },
}

pub struct Analysis {
    pub kind: Kind,
    /// Движок, определённый по файлам мода
    pub engine: Option<&'static str>,
    /// В корне мода нет ни одной знакомой папки — вероятно, неподходящий архив
    pub suspicious: bool,
}

/// Папки, которые точно есть в корне мода Psych / Codename / V-Slice
const STRONG: &[&str] = &[
    "pack.json", "weeks", "characters", "stages", "songs", "data", "custom_events", "custom_notetypes", "scripts", "modpack.ini", "_polymod_meta.json",
];
/// Ресурсы: бывают и в модах-текстурах, но могут встретиться и в чужих папках архива
const WEAK: &[&str] = &["images", "sounds", "music", "videos", "fonts", "shaders", "shared", "pack.png", "_polymod_icon.png"];

fn lname(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn junk(name: &str) -> bool {
    matches!(name, "__macosx" | ".git" | ".github" | ".svn" | ".ds_store" | "thumbs.db" | "desktop.ini")
}

/// Файлы, которые часто лежат рядом с папкой мода и не мешают считать её единственной
fn doc_file(name: &str) -> bool {
    let ext = name.rsplit('.').next().unwrap_or("");
    name.contains('.') && matches!(ext, "txt" | "md" | "url" | "rtf" | "pdf" | "html" | "htm" | "nfo" | "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp")
}

fn entries(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir).map(|rd| rd.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    v.retain(|p| !junk(&lname(p)));
    v.sort();
    v
}
fn subdirs(dir: &Path) -> Vec<PathBuf> {
    entries(dir).into_iter().filter(|p| p.is_dir()).collect()
}

fn has_marker(dir: &Path, strong_only: bool) -> bool {
    entries(dir).iter().any(|p| {
        let n = lname(p);
        STRONG.contains(&n.as_str()) || (!strong_only && WEAK.contains(&n.as_str()))
    })
}

fn is_game_exe(name: &str) -> bool {
    let n = name.to_lowercase();
    n.ends_with(".exe") && !["unins", "crash", "redist", "update", "setup", "ffmpeg", "7z"].iter().any(|b| n.contains(b))
}

/// Папка с целой игрой: рядом лежат lime.ndll, либо exe и папка assets,
/// либо узнаваемый exe движка (Funkin.exe / PsychEngine.exe / CodenameEngine.exe)
fn find_standalone(dir: &Path, depth: u8) -> Option<PathBuf> {
    let es = entries(dir);
    let has_assets = es.iter().any(|p| p.is_dir() && lname(p) == "assets");
    let has_exe = es.iter().any(|p| p.is_file() && is_game_exe(&lname(p)));
    let has_lime = es.iter().any(|p| p.is_file() && lname(p) == "lime.ndll");
    let has_engine_exe = es.iter().any(|p| {
        if !p.is_file() || !is_game_exe(&lname(p)) {
            return false;
        }
        let n = lname(p);
        n.contains("funkin") || n.contains("psychengine") || n.contains("psych engine") || n.contains("codename")
    });
    if has_lime || has_engine_exe || (has_assets && has_exe) {
        return Some(dir.to_path_buf());
    }
    if depth >= 3 {
        return None;
    }
    subdirs(dir).iter().find_map(|s| find_standalone(s, depth + 1))
}

/// Самые верхние папки, похожие на корень мода
fn find_roots(dir: &Path, depth: u8) -> Vec<PathBuf> {
    if has_marker(dir, false) {
        return vec![dir.to_path_buf()];
    }
    if depth >= 5 {
        return vec![];
    }
    subdirs(dir)
        .iter()
        .filter(|s| !matches!(lname(s).as_str(), "source" | "src" | "docs" | "documentation"))
        .flat_map(|s| find_roots(s, depth + 1))
        .collect()
}

/// Поднимаемся, пока в папке единственная вложенная папка (не считая readme и картинок)
fn lift_single(dir: &Path) -> PathBuf {
    let mut cur = dir.to_path_buf();
    for _ in 0..6 {
        let es = entries(&cur);
        let dirs: Vec<&PathBuf> = es.iter().filter(|p| p.is_dir()).collect();
        let others = es.iter().filter(|p| p.is_file() && !doc_file(&lname(p))).count();
        if dirs.len() == 1 && others == 0 {
            cur = dirs[0].clone();
        } else {
            break;
        }
    }
    cur
}

fn walk_rel(base: &Path, d: &Path, out: &mut Vec<String>) {
    if out.len() > 30000 {
        return;
    }
    for p in entries(d) {
        if p.is_dir() {
            walk_rel(base, &p, out);
        } else if let Ok(rel) = p.strip_prefix(base) {
            out.push(rel.to_string_lossy().replace('\\', "/").to_lowercase());
        }
    }
}

fn count_files(dir: &Path) -> usize {
    let mut v = vec![];
    walk_rel(dir, dir, &mut v);
    v.len()
}

/// Движок по структуре папок мода. None — непонятно.
pub fn detect_engine(root: &Path) -> Option<&'static str> {
    let mut files = vec![];
    walk_rel(root, root, &mut files);
    // V-Slice (Polymod): метаданные мода _polymod_meta.json — однозначный признак
    if files.iter().any(|p| p == "_polymod_meta.json" || p.ends_with("/_polymod_meta.json")) {
        return Some("V-Slice");
    }
    let (mut psych, mut cne) = (0u32, 0u32);
    for p in &files {
        let xml = p.ends_with(".xml");
        if p == "modpack.ini"
            || p == "data/global.hx"
            || p.starts_with("data/config/")
            || p.starts_with("data/states/")
            || (p.starts_with("data/weeks/weeks/") && xml)
            || ((p.starts_with("data/stages/") || p.starts_with("data/characters/")) && xml)
            || (p.starts_with("songs/") && (p.ends_with("/meta.json") || p.contains("/charts/")))
        {
            cne += 1;
        }
        if p == "pack.json"
            || (p.starts_with("weeks/") && p.ends_with(".json"))
            || ((p.starts_with("characters/") || p.starts_with("stages/")) && p.ends_with(".json"))
            || p.starts_with("custom_events/")
            || p.starts_with("custom_notetypes/")
            || (p.starts_with("scripts/") && p.ends_with(".lua"))
            || (p.starts_with("data/") && p.ends_with(".lua"))
            || (p.starts_with("data/") && p.ends_with(".json") && p.matches('/').count() == 2)
            || (p.starts_with("songs/") && p.matches('/').count() == 2 && (p.ends_with("/inst.ogg") || p.ends_with("/voices.ogg")))
        {
            psych += 1;
        }
    }
    match (psych, cne) {
        (0, 0) => None,
        (p, c) if c > p => Some("Codename Engine"),
        _ => Some("Psych Engine"),
    }
}

/// Ищет байтовые маркеры в файле, не загружая его целиком
fn file_has_any(path: &Path, needles: &[&[u8]]) -> bool {
    use std::io::Read;
    let Ok(mut f) = fs::File::open(path) else { return false };
    let max = needles.iter().map(|n| n.len()).max().unwrap_or(0);
    if max == 0 {
        return false;
    }
    let mut buf = vec![0u8; 1 << 20];
    let mut tail: Vec<u8> = Vec::new();
    loop {
        let Ok(n) = f.read(&mut buf) else { return false };
        if n == 0 {
            break;
        }
        let mut data = Vec::with_capacity(tail.len() + n);
        data.extend_from_slice(&tail);
        data.extend_from_slice(&buf[..n]);
        if needles.iter().any(|nd| data.windows(nd.len()).any(|w| w == *nd)) {
            return true;
        }
        let keep = (max - 1).min(data.len());
        tail = data[data.len() - keep..].to_vec();
    }
    false
}

/// Есть ли в mods/ моды V-Slice (папка с _polymod_meta.json)
fn has_polymod_mods(root: &Path) -> bool {
    let Ok(rd) = fs::read_dir(root.join("mods")) else { return false };
    rd.flatten().any(|e| {
        let p = e.path();
        (p.is_dir() && p.join("_polymod_meta.json").is_file())
            || (p.is_file() && lname(&p) == "_polymod_meta.json")
    })
}

/// Движок отдельной игры по её файлам (exe и структуре папок). None — не определён.
pub fn detect_game_engine(root: &Path) -> Option<&'static str> {
    let names: Vec<String> = fs::read_dir(root)
        .map(|rd| rd.flatten().map(|e| lname(&e.path())).collect())
        .unwrap_or_default();
    if names.iter().any(|n| n.contains("psych")) {
        return Some("Psych Engine");
    }
    if names.iter().any(|n| n.contains("codename")) {
        return Some("Codename Engine");
    }
    if names.iter().any(|n| n.contains("kade")) {
        return Some("Kade Engine");
    }
    // V-Slice: официальный Funkin.exe, либо моды Polymod в mods/, либо маркеры Polymod в exe
    let has_funkin_exe = names.iter().any(|n| {
        n == "funkin.exe" || n == "funkin" || n == "funkin.x86_64" || (n.contains("funkin") && (n.ends_with(".exe") || n.ends_with(".app")))
    });
    if has_funkin_exe || has_polymod_mods(root) || root.join("_polymod_meta.json").is_file() {
        return Some("V-Slice");
    }
    if let Ok(rd) = fs::read_dir(root) {
        for e in rd.flatten() {
            let p = e.path();
            let n = lname(&p);
            if !p.is_file() {
                continue;
            }
            let is_bin = n.ends_with(".exe") || (cfg!(unix) && !n.contains('.') && !n.is_empty());
            if is_bin && file_has_any(&p, &[b"_polymod_meta.json", b"PolymodHandler"]) {
                return Some("V-Slice");
            }
        }
    }
    // старые сборки Psych: exe мог называться иначе, но есть mods/ и assets/
    let has_lime = names.iter().any(|n| n == "lime.ndll");
    if (root.join("mods").join("pack.json").exists() && root.join("assets").is_dir())
        || (has_lime && root.join("mods").is_dir() && (root.join("assets").join("shared").is_dir() || root.join("manifest").is_dir()))
    {
        return Some("Psych Engine");
    }
    None
}

pub fn analyze(stage: &Path) -> Analysis {
    if let Some(root) = find_standalone(stage, 0) {
        let engine = detect_game_engine(&root);
        return Analysis { kind: Kind::Standalone { root }, engine, suspicious: false };
    }
    let mut roots = find_roots(stage, 0);
    let (root, extra) = match roots.len() {
        0 => (lift_single(stage), vec![]),
        1 => (roots.remove(0), vec![]),
        _ => {
            // несколько модов в одном архиве: главный — самый большой, остальные с настоящими папками ставим рядом
            roots.sort_by_key(|r| std::cmp::Reverse(count_files(r)));
            let main = roots.remove(0);
            (main, roots.into_iter().filter(|r| has_marker(r, true)).collect())
        }
    };
    let suspicious = !has_marker(&root, false);
    let engine = detect_engine(&root);
    Analysis { kind: Kind::Mod { root, extra }, engine, suspicious }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cfd-mp-{}-{}", name, crate::state::now_ms()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }
    fn touch(base: &Path, rel: &str) {
        let p = base.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, b"x").unwrap();
    }
    fn root_of(a: &Analysis) -> PathBuf {
        match &a.kind {
            Kind::Mod { root, .. } => root.clone(),
            Kind::Standalone { root } => root.clone(),
        }
    }

    #[test]
    fn plain_mod_folder() {
        let d = tmp("plain");
        touch(&d, "MyMod/songs/a/Inst.ogg");
        touch(&d, "MyMod/data/a/a.json");
        touch(&d, "MyMod/weeks/w.json");
        let a = analyze(&d);
        assert!(root_of(&a).ends_with("MyMod"));
        assert_eq!(a.engine, Some("Psych Engine"));
        assert!(!a.suspicious);
    }

    #[test]
    fn mods_folder_inside_archive() {
        // тот самый случай: mods/Мод/... — раньше песни оказывались на уровень глубже
        let d = tmp("nested");
        touch(&d, "mods/Cool Mod/songs/a/Inst.ogg");
        touch(&d, "mods/Cool Mod/data/a/a.json");
        touch(&d, "readme.txt");
        let a = analyze(&d);
        assert!(root_of(&a).ends_with("Cool Mod"), "{:?}", root_of(&a));
    }

    #[test]
    fn deep_nesting_with_wrappers() {
        let d = tmp("deep");
        touch(&d, "Download/Mod v2/mods/Mod/pack.json");
        touch(&d, "Download/Mod v2/mods/Mod/songs/s/Inst.ogg");
        touch(&d, "Download/Mod v2/preview.png");
        let a = analyze(&d);
        assert!(root_of(&a).ends_with("Mod"), "{:?}", root_of(&a));
    }

    #[test]
    fn flat_archive_is_used_as_is() {
        let d = tmp("flat");
        touch(&d, "songs/a/Inst.ogg");
        touch(&d, "weeks/w.json");
        let a = analyze(&d);
        assert_eq!(root_of(&a), d);
    }

    #[test]
    fn codename_mod_detected() {
        let d = tmp("cne");
        touch(&d, "Mod/songs/a/meta.json");
        touch(&d, "Mod/songs/a/charts/hard.json");
        touch(&d, "Mod/data/characters/dad.xml");
        let a = analyze(&d);
        assert_eq!(a.engine, Some("Codename Engine"));
    }

    #[test]
    fn full_game_is_standalone() {
        let d = tmp("game");
        touch(&d, "VsSomething/VsSomething.exe");
        touch(&d, "VsSomething/lime.ndll");
        touch(&d, "VsSomething/assets/songs/x/Inst.ogg");
        let a = analyze(&d);
        assert!(matches!(a.kind, Kind::Standalone { .. }));
        assert!(root_of(&a).ends_with("VsSomething"));
    }

    #[test]
    fn helper_exe_alone_is_not_standalone() {
        let d = tmp("helper");
        touch(&d, "Mod/songs/a/Inst.ogg");
        touch(&d, "Mod/tools/converter.exe");
        let a = analyze(&d);
        assert!(matches!(a.kind, Kind::Mod { .. }));
    }

    #[test]
    fn standalone_psych_detected_by_files() {
        let d = tmp("psych-game");
        touch(&d, "Game/PsychEngine.exe");
        touch(&d, "Game/lime.ndll");
        touch(&d, "Game/assets/shared/x.png");
        touch(&d, "Game/mods/pack.json");
        let a = analyze(&d);
        assert!(matches!(a.kind, Kind::Standalone { .. }));
        assert_eq!(a.engine, Some("Psych Engine"));
    }

    #[test]
    fn standalone_custom_named_psych_detected() {
        let d = tmp("psych-custom");
        touch(&d, "Game/MyGame.exe");
        touch(&d, "Game/lime.ndll");
        touch(&d, "Game/assets/shared/x.png");
        touch(&d, "Game/mods/pack.json");
        let a = analyze(&d);
        assert!(matches!(a.kind, Kind::Standalone { .. }));
        assert_eq!(a.engine, Some("Psych Engine"));
    }

    #[test]
    fn vslice_mod_detected() {
        let d = tmp("vslice-mod");
        touch(&d, "MyMod/_polymod_meta.json");
        touch(&d, "MyMod/data/songs/test/test-metadata.json");
        touch(&d, "MyMod/images/logo.png");
        let a = analyze(&d);
        assert_eq!(a.engine, Some("V-Slice"));
        assert!(matches!(a.kind, Kind::Mod { .. }));
        assert!(root_of(&a).ends_with("MyMod"));
        assert!(!a.suspicious);
    }

    #[test]
    fn vslice_standalone_detected() {
        let d = tmp("vslice-game");
        touch(&d, "Game/Funkin.exe");
        touch(&d, "Game/mods/example/_polymod_meta.json");
        let a = analyze(&d);
        assert!(matches!(a.kind, Kind::Standalone { .. }));
        assert_eq!(a.engine, Some("V-Slice"));
        assert_eq!(detect_game_engine(&root_of(&a)), Some("V-Slice"));
    }

    #[test]
    fn vslice_custom_exe_detected_by_markers() {
        let d = tmp("vslice-custom");
        touch(&d, "Game/MyCoolGame.exe");
        fs::write(d.join("Game/MyCoolGame.exe"), b"....funkin.modding.PolymodHandler....").unwrap();
        assert_eq!(detect_game_engine(&d.join("Game")), Some("V-Slice"));
    }

    #[test]
    fn several_mods_in_one_archive() {
        let d = tmp("multi");
        touch(&d, "mods/Big/songs/a/Inst.ogg");
        touch(&d, "mods/Big/songs/b/Inst.ogg");
        touch(&d, "mods/Big/data/a/a.json");
        touch(&d, "mods/Small/songs/c/Inst.ogg");
        let a = analyze(&d);
        match a.kind {
            Kind::Mod { root, extra } => {
                assert!(root.ends_with("Big"));
                assert_eq!(extra.len(), 1);
            }
            _ => panic!("ожидался обычный мод"),
        }
    }
}
