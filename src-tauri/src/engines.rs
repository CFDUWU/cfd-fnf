//! Движки: поиск релиза на GitHub, выбор версии, установка, поиск исполняемого файла.
use regex::Regex;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const REPOS: &[(&str, &str)] = &[
    ("Psych Engine", "ShadowMario/FNF-PsychEngine"),
    ("Codename Engine", "FNF-CNE-Devs/CodenameEngine"),
    ("V-Slice", "FunkinCrew/Funkin"),
    ("Kade Engine", "KadeDev/Kade-Engine"),
    ("Forever Engine", "Yoshubs/Forever-Engine"),
    ("Leather Engine", "Leather128/LeatherEngine"),
];
pub const GH_UA: &str = "CFD-FNF-Launcher";
/// «Движок» сборки, в которую мод поставил собственную игру (отдельный exe)
pub const CUSTOM: &str = "Своя игра (из мода)";

pub fn repo_of(engine: &str) -> Option<&'static str> {
    // старое название V-Slice (до переименования движка в лаунчере)
    if engine == "FNF Vanilla" {
        return Some("FunkinCrew/Funkin");
    }
    REPOS.iter().find(|(n, _)| *n == engine).map(|(_, r)| *r)
}

/// Какую версию движка ставить
#[derive(Clone, Debug)]
pub enum Ver {
    /// последний стабильный релиз
    Latest,
    /// конкретный тег релиза
    Tag(String),
    /// релиз, актуальный на указанную дату (unix, сек) — для старых модов
    AsOf(i64),
}
impl Ver {
    pub fn parse(s: &str, mod_date: Option<i64>) -> Ver {
        match s.trim() {
            "" | "latest" => Ver::Latest,
            "auto" => match mod_date.filter(|d| *d > 0) {
                Some(d) => Ver::AsOf(d),
                None => Ver::Latest,
            },
            t => Ver::Tag(t.to_string()),
        }
    }
}

fn rx(cell: &'static OnceLock<Regex>, p: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(p).unwrap())
}
fn plat() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    let p = if cfg!(target_os = "windows") {
        r"(^|[^a-z])win(dows|32|64)?([^a-z]|$)"
    } else if cfg!(target_os = "macos") {
        r"mac|osx"
    } else {
        r"linux"
    };
    rx(&R, p)
}
fn re_archive() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    rx(&R, r"(?i)\.(zip|7z|rar|tar\.gz|tgz)$")
}
fn re_bad() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    rx(&R, r"(?i)debug|source|src|android|html5|ios|switch|itch|mobile|apk")
}
fn re_64() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    rx(&R, r"(^|[^0-9])64([^0-9]|$)|x86[_-]?64|amd64")
}
fn re_32() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    rx(&R, r"(^|[^0-9])32([^0-9]|$)|x86|i[36]86|ia32")
}
fn re_arm() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    rx(&R, r"arm|aarch")
}

/// Подходит ли архив нашей системе и насколько. None — не подходит совсем.
/// Раньше брался просто первый подошедший по системе архив, и на Windows им мог оказаться 32-битный
/// (у Psych рядом лежат Windows32 и Windows64) — отсюда ошибка с lime.ndll при запуске.
fn score_asset(name: &str) -> Option<i32> {
    let n = name.to_lowercase();
    if !re_archive().is_match(&n) || !plat().is_match(&n) || re_bad().is_match(&n) {
        return None;
    }
    let mut s = 0;
    if cfg!(any(target_os = "windows", target_os = "linux")) {
        let is64 = re_64().is_match(&n);
        if is64 {
            s += 20;
        } else if re_32().is_match(&n) {
            s -= 50;
        }
        if re_arm().is_match(&n) {
            s -= 30;
        }
    }
    if n.ends_with(".zip") {
        s += 2;
    }
    Some(s)
}

fn gh_err(status: u16, repo: &str) -> String {
    if status == 403 || status == 429 {
        format!("GitHub временно ограничил запросы ({status}). Подожди несколько минут и повтори ({repo})")
    } else {
        format!("GitHub вернул {status} для {repo}")
    }
}

pub async fn github_releases(repo: &str, n: u8) -> Result<Vec<Value>, String> {
    let r = crate::http::client()
        .get(format!("https://api.github.com/repos/{repo}/releases?per_page={n}"))
        .header("User-Agent", GH_UA)
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| format!("Нет связи с GitHub: {e}"))?;
    if !r.status().is_success() {
        return Err(gh_err(r.status().as_u16(), repo));
    }
    r.json::<Vec<Value>>().await.map_err(|e| e.to_string())
}

/// Список релизов с кэшем на 10 минут: у GitHub лимит 60 запросов в час без токена
async fn releases_cached(repo: &str) -> Result<Vec<Value>, String> {
    static C: OnceLock<Mutex<HashMap<String, (Instant, Vec<Value>)>>> = OnceLock::new();
    let c = C.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some((t, v)) = crate::state::lock(c).get(repo) {
        if t.elapsed() < Duration::from_secs(600) {
            return Ok(v.clone());
        }
    }
    let v = github_releases(repo, 50).await?;
    crate::state::lock(c).insert(repo.to_string(), (Instant::now(), v.clone()));
    Ok(v)
}

struct Rel {
    tag: String,
    published: i64,
    pre: bool,
    url: String,
    name: String,
}

/// Лучший архив релиза для нашей системы
fn rel_of(r: &Value) -> Option<Rel> {
    if r["draft"].as_bool().unwrap_or(false) {
        return None;
    }
    let mut best: Option<(i32, &Value)> = None;
    for a in r["assets"].as_array().into_iter().flatten() {
        let Some(sc) = a["name"].as_str().and_then(score_asset) else { continue };
        if best.map(|b| sc > b.0).unwrap_or(true) {
            best = Some((sc, a));
        }
    }
    let a = best?.1;
    Some(Rel {
        tag: r["tag_name"].as_str().unwrap_or("").into(),
        published: r["published_at"].as_str().and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok()).map(|d| d.timestamp()).unwrap_or(0),
        pre: r["prerelease"].as_bool().unwrap_or(false),
        url: a["browser_download_url"].as_str().unwrap_or("").into(),
        name: a["name"].as_str().unwrap_or("").into(),
    })
}

#[derive(Serialize)]
pub struct EngineVer {
    pub tag: String,
    pub date: i64,
    pub prerelease: bool,
}

/// Версии движка, для которых есть сборка под эту систему (новые — первыми)
pub async fn versions(engine: &str) -> Result<Vec<EngineVer>, String> {
    let repo = repo_of(engine).ok_or_else(|| format!("Неизвестный движок: {engine}"))?;
    Ok(releases_cached(repo)
        .await?
        .iter()
        .filter_map(rel_of)
        .map(|r| EngineVer { tag: r.tag, date: r.published, prerelease: r.pre })
        .collect())
}

async fn pick(repo: &str, ver: &Ver) -> Result<Rel, String> {
    let all: Vec<Rel> = releases_cached(repo).await?.iter().filter_map(rel_of).collect();
    choose(all, repo, ver)
}

/// Выбор релиза из списка (новые — первыми)
fn choose(all: Vec<Rel>, repo: &str, ver: &Ver) -> Result<Rel, String> {
    let none = || format!("У {repo} не найден готовый билд для вашей системы");
    let i = match ver {
        Ver::Tag(t) => {
            let t = t.trim();
            all.iter().position(|r| r.tag.eq_ignore_ascii_case(t)).ok_or_else(|| format!("У {repo} нет версии {t} с билдом для вашей системы"))?
        }
        // последний стабильный; если стабильных нет — самый свежий вообще
        Ver::Latest => all.iter().position(|r| !r.pre).or(if all.is_empty() { None } else { Some(0) }).ok_or_else(none)?,
        // самый свежий стабильный релиз, вышедший не позже даты мода (+2 дня запаса);
        // мод старше всех известных релизов — берём самый старый
        Ver::AsOf(ts) => all
            .iter()
            .position(|r| !r.pre && r.published <= ts + 2 * 86400)
            .or_else(|| all.iter().rposition(|r| !r.pre))
            .or_else(|| all.len().checked_sub(1))
            .ok_or_else(none)?,
    };
    Ok(all.into_iter().nth(i).unwrap())
}

pub async fn install(app: &crate::state::AppState, engine: &str, ver: &Ver, dir: &Path) -> Result<String, String> {
    let repo = repo_of(engine).ok_or_else(|| format!("Неизвестный движок: {engine}"))?;
    app.downloads.stage(&format!("Ищем сборку движка {engine}…"));
    let a = pick(repo, ver).await?;
    let cached: PathBuf = app.engines_dir().join(format!("{}-{}-{}", repo.replace('/', "_"), a.tag, a.name.replace(['/', '\\'], "_")));
    if !cached.exists() {
        app.downloads.stage(&format!("Скачиваем движок {engine} {}…", a.tag));
        app.downloads.download(&a.url, &cached, &format!("Движок: {engine} {}", a.tag), &[("User-Agent", GH_UA)]).await?;
    }
    app.downloads.stage(&format!("Распаковываем движок {engine} {}…", a.tag));
    if let Err(e) = crate::extract::extract(&cached, dir, &a.name).await {
        let _ = fs::remove_file(&cached); // битый архив в кэше не должен ломать все следующие попытки
        return Err(format!("Не удалось распаковать движок ({}): {e}. Файл удалён из кэша — попробуй ещё раз.", a.name));
    }
    if find_exe(dir).is_none() {
        let _ = fs::remove_file(&cached);
        return Err(format!(
            "Движок скачан и распакован, но запускаемый файл не найден. В папке: {}. Сообщи название сборки ({}) — подправим поиск.",
            list_top(dir),
            a.name
        ));
    }
    Ok(a.tag)
}

fn list_top(dir: &Path) -> String {
    let mut v: Vec<String> = fs::read_dir(dir).map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect()).unwrap_or_default();
    v.sort();
    v.truncate(15);
    if v.is_empty() { "пусто".into() } else { v.join(", ") }
}

#[cfg(unix)]
fn is_exec(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(p).map(|m| m.permissions().mode() & 0o111 != 0).unwrap_or(false)
}
#[cfg(not(unix))]
fn is_exec(_: &Path) -> bool {
    false
}

pub fn find_exe(dir: &Path) -> Option<PathBuf> {
    find_exe_d(dir, 0)
}
fn find_exe_d(dir: &Path, depth: u8) -> Option<PathBuf> {
    if depth > 3 {
        return None;
    }
    let entries: Vec<_> = fs::read_dir(dir).ok()?.flatten().collect();
    let skip = Regex::new(r"(?i)unins|crash|redist|update|vc_redist|dxsetup|setup|ffmpeg|7z").unwrap();
    let mut cands: Vec<PathBuf> = vec![];
    for e in &entries {
        let p = e.path();
        if !p.is_file() {
            continue;
        }
        let name = e.file_name().to_string_lossy().to_string();
        let ok = if cfg!(target_os = "windows") {
            name.to_lowercase().ends_with(".exe") && !skip.is_match(&name)
        } else if cfg!(target_os = "linux") {
            p.extension().is_none() && is_exec(&p) && !skip.is_match(&name)
        } else {
            false
        };
        if ok {
            cands.push(p);
        }
    }
    // если в папке несколько exe — берём самый крупный (сама игра больше любых вспомогательных)
    cands.sort_by_key(|p| std::cmp::Reverse(fs::metadata(p).map(|m| m.len()).unwrap_or(0)));
    if let Some(p) = cands.into_iter().next() {
        return Some(p);
    }
    for e in &entries {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_lowercase();
        if p.is_dir() && !["mods", "assets", "plugins", "__macosx", "cfd_backup"].contains(&name.as_str()) {
            if let Some(f) = find_exe_d(&p, depth + 1) {
                return Some(f);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vslice_repo_and_old_alias() {
        assert_eq!(repo_of("V-Slice"), Some("FunkinCrew/Funkin"));
        assert_eq!(repo_of("FNF Vanilla"), Some("FunkinCrew/Funkin"));
        assert_eq!(repo_of("Неизвестный"), None);
    }

    #[test]
    fn arch_regexes_tell_32_from_64() {
        for n in ["psychengine-windows64.zip", "psychengine-win64.zip", "app_x64.zip", "app-x86_64.zip", "app-amd64.zip", "windows 64.zip"] {
            assert!(re_64().is_match(n), "{n} должен быть 64-бит");
        }
        for n in ["psychengine-windows32.zip", "psychengine-win32.zip", "app-x86.zip", "windows 32.zip", "app-i386.zip"] {
            assert!(!re_64().is_match(n) && re_32().is_match(n), "{n} должен быть 32-бит");
        }
        assert!(!re_32().is_match("psychengine-windows.zip") && !re_64().is_match("psychengine-windows.zip"));
    }

    fn release(tag: &str, date: &str, pre: bool, assets: &[&str]) -> Value {
        serde_json::json!({
            "tag_name": tag, "published_at": date, "prerelease": pre, "draft": false,
            "assets": assets.iter().map(|n| serde_json::json!({ "name": n, "browser_download_url": format!("https://x/{n}") })).collect::<Vec<_>>()
        })
    }

    // На CI/Linux проверяем ту же логику на Linux-именах: 64-бит должен выигрывать у 32-бит, даже если лежит позже в списке
    #[cfg(target_os = "linux")]
    #[test]
    fn prefers_64bit_even_when_32bit_is_listed_first() {
        let r = release("1.0.4", "2025-03-24T18:03:00Z", false, &["PsychEngine-Linux32.zip", "PsychEngine-Linux64.zip", "PsychEngine-Linux-arm64.zip", "Source code.zip"]);
        assert_eq!(rel_of(&r).unwrap().name, "PsychEngine-Linux64.zip");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn uses_32bit_only_if_nothing_else() {
        let r = release("0.5.2", "2021-12-01T00:00:00Z", false, &["PsychEngine-Linux32.zip"]);
        assert_eq!(rel_of(&r).unwrap().name, "PsychEngine-Linux32.zip");
    }

    #[cfg(target_os = "linux")]
    fn sample() -> Vec<Rel> {
        [
            release("1.0.4", "2025-03-24T00:00:00Z", false, &["x-Linux64.zip"]),
            release("1.1.0-pre", "2025-02-01T00:00:00Z", true, &["x-Linux64.zip"]),
            release("0.7.3", "2024-01-05T00:00:00Z", false, &["x-Linux64.zip"]),
            release("0.6.3", "2022-09-20T00:00:00Z", false, &["x-Linux64.zip"]),
            release("0.6.0", "2022-01-10T00:00:00Z", false, &["x-Linux64.zip"]),
        ]
        .iter()
        .filter_map(rel_of)
        .collect()
    }

    fn ts(d: &str) -> i64 {
        chrono::DateTime::parse_from_rfc3339(&format!("{d}T00:00:00Z")).unwrap().timestamp()
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn version_choice() {
        let tag = |v: Ver| choose(sample(), "r", &v).unwrap().tag;
        assert_eq!(tag(Ver::Latest), "1.0.4");
        assert_eq!(tag(Ver::Tag("0.7.3".into())), "0.7.3");
        assert_eq!(tag(Ver::AsOf(ts("2022-10-15"))), "0.6.3"); // мод 2022 года → движок 0.6.3
        assert_eq!(tag(Ver::AsOf(ts("2024-06-01"))), "0.7.3");
        assert_eq!(tag(Ver::AsOf(ts("2026-01-01"))), "1.0.4");
        assert_eq!(tag(Ver::AsOf(ts("2019-01-01"))), "0.6.0"); // старше всех релизов → самый старый
        assert!(choose(sample(), "r", &Ver::Tag("9.9".into())).is_err());
    }
}
