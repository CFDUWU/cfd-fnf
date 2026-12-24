//! Каталог модов на GameBanana: поиск, версии, установка, проверка совместимости.
use crate::state::{lock, Compat};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const GB: &str = "https://gamebanana.com/apiv11";
const GAME: u32 = 8694; // Friday Night Funkin' на GameBanana
pub const UA: &str = "CFD-FNF-Launcher/0.8";

fn cache() -> &'static Mutex<HashMap<String, (Instant, Value)>> {
    static C: OnceLock<Mutex<HashMap<String, (Instant, Value)>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Кэш на 5 минут — меньше запросов и быстрее листание
async fn get_json(url: &str) -> Result<Value, String> {
    if let Some((t, v)) = lock(cache()).get(url) {
        if t.elapsed() < Duration::from_secs(300) {
            return Ok(v.clone());
        }
    }
    let r = crate::http::client()
        .get(url)
        .header("User-Agent", UA)
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| format!("Нет связи с GameBanana: {e}"))?;
    if !r.status().is_success() {
        return Err(format!("GameBanana вернул ошибку {}", r.status().as_u16()));
    }
    let d: Value = r.json().await.map_err(|e| format!("GameBanana вернул не JSON: {e}"))?;
    let mut c = lock(cache());
    c.insert(url.to_string(), (Instant::now(), d.clone()));
    if c.len() > 100 {
        if let Some(old) = c.iter().min_by_key(|(_, (t, _))| *t).map(|(k, _)| k.clone()) {
            c.remove(&old);
        }
    }
    Ok(d)
}

#[derive(Serialize)]
pub struct ModRec {
    id: i64,
    name: String,
    author: String,
    likes: i64,
    img: Option<String>,
    views: i64,
    downloads: i64,
    date: i64,
}

fn rec(r: &Value, downloads: i64) -> ModRec {
    let im = &r["_aPreviewMedia"]["_aImages"][0];
    let file = im["_sFile220"].as_str().or(im["_sFile"].as_str());
    let base = im["_sBaseUrl"].as_str();
    ModRec {
        id: r["_idRow"].as_i64().unwrap_or(0),
        name: r["_sName"].as_str().unwrap_or("").into(),
        author: r["_aSubmitter"]["_sName"].as_str().unwrap_or("").into(),
        likes: r["_nLikeCount"].as_i64().unwrap_or(0),
        img: match (base, file) {
            (Some(b), Some(f)) => Some(format!("{b}/{f}")),
            _ => None,
        },
        views: r["_nViewCount"].as_i64().unwrap_or(0),
        downloads,
        date: r["_tsDateAdded"].as_i64().unwrap_or(0),
    }
}

#[derive(Deserialize)]
pub struct BrowseArgs {
    #[serde(default)]
    pub q: String,
    #[serde(default)]
    pub page: Option<u32>,
    /// new — самые новые, downloads — больше всего загрузок, views — больше всего просмотров
    #[serde(default)]
    pub sort: String,
}

fn sort_of(s: &str) -> &'static str {
    match s {
        "new" => "Generic_Newest",
        "views" => "Generic_MostViewed",
        _ => "Generic_MostDownloaded",
    }
}

/// Число загрузок мода (в результатах поиска GameBanana его нет — берём из профиля с кэшем)
async fn downloads_of(id: i64) -> i64 {
    static C: OnceLock<Mutex<HashMap<i64, (Instant, i64)>>> = OnceLock::new();
    let c = C.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some((t, v)) = lock(c).get(&id) {
        if t.elapsed() < Duration::from_secs(600) {
            return *v;
        }
    }
    let url = format!("{GB}/Mod/{id}/ProfilePage");
    let n = get_json(&url).await.ok().and_then(|d| d["_nDownloadCount"].as_i64()).unwrap_or(0);
    lock(c).insert(id, (Instant::now(), n));
    n
}

pub async fn browse(a: BrowseArgs) -> Result<Vec<ModRec>, String> {
    let page = a.page.unwrap_or(1).max(1);
    let q = a.q.trim();
    let sort = match a.sort.trim() {
        "new" => "new",
        "views" => "views",
        _ => "downloads",
    };
    if q.is_empty() {
        // у индекса модов сортировка работает на стороне GameBanana
        let url = format!(
            "{GB}/Mod/Index?_nPage={page}&_nPerpage=20&_aFilters[Generic_Game]={GAME}&_sSort={}",
            sort_of(sort)
        );
        let d = get_json(&url).await?;
        return Ok(d["_aRecords"]
            .as_array()
            .map(|a| a.iter().map(|r| rec(r, r["_nDownloadCount"].as_i64().unwrap_or(0))).collect())
            .unwrap_or_default());
    }
    let url = format!(
        "{GB}/Util/Search/Results?_sModelName=Mod&_idGameRow={GAME}&_sSearchString={}&_nPage={page}&_nPerpage=20",
        urlencoding::encode(q)
    );
    let d = get_json(&url).await?;
    let mut out: Vec<ModRec> = d["_aRecords"]
        .as_array()
        .map(|a| a.iter().map(|r| rec(r, r["_nDownloadCount"].as_i64().unwrap_or(0))).collect())
        .unwrap_or_default();
    match sort {
        "new" => out.sort_by(|a, b| b.date.cmp(&a.date).then(b.views.cmp(&a.views))),
        "views" => out.sort_by(|a, b| b.views.cmp(&a.views).then(b.date.cmp(&a.date))),
        _ => {
            // поиск GameBanana не отдаёт число загрузок и не сортирует — дозапрашиваем профили
            let counts = futures_util::future::join_all(out.iter().map(|m| downloads_of(m.id))).await;
            for (m, c) in out.iter_mut().zip(counts) {
                m.downloads = c;
            }
            out.sort_by(|a, b| b.downloads.cmp(&a.downloads).then(b.views.cmp(&a.views)));
        }
    }
    Ok(out)
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ModFile {
    #[serde(default)]
    pub id: i64,
    pub file: String,
    pub url: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub date: i64,
}

#[derive(Serialize)]
pub struct Details {
    id: i64,
    name: String,
    pub files: Vec<ModFile>,
}

/// Файлы мода = его версии. Новые — первыми.
pub async fn details(id: i64) -> Result<Details, String> {
    let d = get_json(&format!("{GB}/Mod/{id}/ProfilePage")).await?;
    let mut files: Vec<ModFile> = d["_aFiles"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|f| ModFile {
                    id: f["_idRow"].as_i64().unwrap_or(0),
                    file: f["_sFile"].as_str().unwrap_or("").into(),
                    url: f["_sDownloadUrl"].as_str().unwrap_or("").into(),
                    size: f["_nFilesize"].as_u64().unwrap_or(0),
                    date: f["_tsDateAdded"].as_i64().unwrap_or(0),
                })
                .collect()
        })
        .unwrap_or_default();
    files.sort_by(|a, b| b.date.cmp(&a.date));
    Ok(Details { id, name: d["_sName"].as_str().unwrap_or("").into(), files })
}

/// Проверка совместимости со скинами и мультиплеером (чтобы не было вылетов)
pub fn scan(dir: &Path) -> Compat {
    fn walk(base: &Path, d: &Path, out: &mut Vec<String>) {
        let Ok(rd) = fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(base, &p, out);
            } else if let Ok(rel) = p.strip_prefix(base) {
                out.push(rel.to_string_lossy().replace('\\', "/").to_lowercase());
            }
        }
    }
    let mut files = Vec::new();
    walk(dir, dir, &mut files);
    let mut c = Compat { skins: true, multi: true, why: vec![] };
    let bin = regex::Regex::new(r"\.(exe|dll|so|dylib|apk)$").unwrap();
    let bf = regex::Regex::new(r"(^|/)characters/(bf|boyfriend)[^/]*\.json$").unwrap();
    if files.iter().any(|x| bin.is_match(x)) {
        c.skins = false;
        c.multi = false;
        c.why.push("Мод — отдельная сборка со своим движком".into());
    }
    if files.iter().any(|x| x.starts_with("source/") || x == "project.xml") {
        c.skins = false;
        c.multi = false;
        c.why.push("Мод содержит исходный код движка".into());
    }
    if files.iter().any(|x| bf.is_match(x)) {
        c.skins = false;
        c.why.push("Мод заменяет BF — скины могут конфликтовать".into());
    }
    if files.iter().any(|x| x == "_polymod_meta.json" || x.ends_with("/_polymod_meta.json")) {
        c.skins = false;
        c.multi = false;
        c.why.push("Движок V-Slice — скины и мультиплеер пока не поддерживаются".into());
    }
    c
}

pub fn slug(s: &str) -> String {
    let re = regex::Regex::new(r"[^\w.-]+").unwrap();
    let r: String = re.replace_all(s, "_").chars().take(60).collect();
    if r.is_empty() { "mod".into() } else { r }
}

pub struct Installed {
    pub folder: String,
    pub compat: Compat,
}

/// Мод, скачанный и распакованный во временную папку, но ещё не положенный в сборку
pub struct Staged {
    dir: PathBuf,
    pub analysis: crate::modpack::Analysis,
}

/// Скачивает мод и распаковывает его «как есть». Куда его класть и под какой движок — решает вызывающий.
pub async fn download_and_stage(app: &crate::state::AppState, name: &str, file: &ModFile) -> Result<Staged, String> {
    if !file.url.starts_with("https://") {
        return Err("Некорректная ссылка на файл мода".into());
    }
    let stamp = crate::state::now_ms();
    let tmp: PathBuf = std::env::temp_dir().join(format!("cfd-{}-{}", stamp, slug(&file.file)));
    let dir: PathBuf = std::env::temp_dir().join(format!("cfd-stage-{}-{}", stamp, slug(name)));
    app.downloads.download(&file.url, &tmp, &format!("{name} — {}", file.file), &[("User-Agent", UA)]).await?;
    app.downloads.stage(&format!("Распаковываем мод {name}…"));
    let r = match fs::create_dir_all(&dir) {
        Ok(()) => crate::extract::unpack(&tmp, &dir, &file.file).await,
        Err(e) => Err(e.to_string()),
    };
    let _ = fs::remove_file(&tmp);
    if let Err(e) = r {
        let _ = fs::remove_dir_all(&dir);
        return Err(format!("Не удалось распаковать: {e}"));
    }
    let analysis = crate::modpack::analyze(&dir);
    Ok(Staged { dir, analysis })
}

pub fn discard(st: &Staged) {
    let _ = fs::remove_dir_all(&st.dir);
}

/// Распаковывает выбранный пользователем архив в временную папку и разбирает мод
pub async fn stage_archive(archive: &Path, file_name: &str) -> Result<Staged, String> {
    let stamp = crate::state::now_ms();
    let dir: PathBuf = std::env::temp_dir().join(format!("cfd-stage-{}-{}", stamp, slug(file_name)));
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    if let Err(e) = crate::extract::unpack(archive, &dir, file_name).await {
        let _ = fs::remove_dir_all(&dir);
        return Err(format!("Не удалось распаковать: {e}"));
    }
    let analysis = crate::modpack::analyze(&dir);
    Ok(Staged { dir, analysis })
}

/// Копирует выбранную пользователем папку во временную и разбирает мод
pub async fn stage_folder(src: &Path, name: &str) -> Result<Staged, String> {
    let stamp = crate::state::now_ms();
    let dir: PathBuf = std::env::temp_dir().join(format!("cfd-stage-{}-{}", stamp, slug(name)));
    let (s, d) = (src.to_path_buf(), dir.clone());
    let r = tokio::task::spawn_blocking(move || crate::extract::copy_dir(&s, &d))
        .await
        .map_err(|e| e.to_string())?;
    if let Err(e) = r {
        let _ = fs::remove_dir_all(&dir);
        return Err(format!("Не удалось скопировать папку: {e}"));
    }
    let analysis = crate::modpack::analyze(&dir);
    Ok(Staged { dir, analysis })
}

/// Кладёт обычный мод в `mods/<папка>` сборки
pub fn place_mod(inst_dir: &Path, folder: &str, root: &Path, extra: &[PathBuf]) -> Result<Installed, String> {
    let mods = inst_dir.join("mods");
    let dest = mods.join(folder);
    let _ = fs::remove_dir_all(&dest); // замена версии
    if let Err(e) = crate::extract::move_dir(root, &dest) {
        let _ = fs::remove_dir_all(&dest);
        return Err(format!("Не удалось установить мод: {e}"));
    }
    // другие моды из того же архива кладём рядом, под своими именами
    for x in extra {
        let base = x.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "mod".into());
        let mut to = mods.join(&base);
        let mut k = 2;
        while to.exists() {
            to = mods.join(format!("{base}-{k}"));
            k += 1;
        }
        let _ = crate::extract::move_dir(x, &to);
    }
    Ok(Installed { folder: folder.to_string(), compat: scan(&dest) })
}

/// Отдельная игра: распаковываем прямо в папку сборки
pub fn place_standalone(inst_dir: &Path, root: &Path) -> Result<(), String> {
    crate::extract::copy_dir(root, inst_dir).map_err(|e| format!("Не удалось установить игру: {e}"))
}
