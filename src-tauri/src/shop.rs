//! Магазин: кейсы со скинами и музыкой, выкуп предметов.
use crate::skins;
use crate::state::{new_id, State, Track};
use rand::RngExt;
use serde::Serialize;
use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const SKIN_CASE: i64 = 200;
pub const MUSIC_CASE: i64 = 150;
pub const DUPE: i64 = 50;
pub const SKIN: i64 = 500;
pub const MUSIC: i64 = 400;

pub struct Tier {
    pub id: &'static str,
    pub name: &'static str,
    pub w: f64,
    pub col: &'static str,
}
// Редкости: шансы как в CS2 (сумма 100). Редкость предмета определяется его названием и всегда одна и та же.
pub const TIERS: [Tier; 5] = [
    Tier { id: "common", name: "Обычный", w: 79.9, col: "#5e98d9" },
    Tier { id: "rare", name: "Редкий", w: 16.0, col: "#8847ff" },
    Tier { id: "epic", name: "Эпический", w: 3.2, col: "#d32ce6" },
    Tier { id: "legend", name: "Легендарный", w: 0.64, col: "#eb4b4b" },
    Tier { id: "mythic", name: "Мифический", w: 0.26, col: "#ffd700" },
];

fn rarity_of(key: &str) -> &'static str {
    let h = Sha1::digest(key.as_bytes());
    let v = u16::from_be_bytes([h[0], h[1]]) as f64 / 65536.0 * 100.0;
    let mut a = 0.0;
    for t in &TIERS {
        a += t.w;
        if v < a {
            return t.id;
        }
    }
    "common"
}

fn base_char(ch: &str) -> bool {
    ch.eq_ignore_ascii_case("bf") || ch.eq_ignore_ascii_case("boyfriend") // стандартные BF не считаются скинами
}
pub fn skin_free(s: &State, key: &str, ch: &str) -> bool {
    base_char(ch) || s.unlocks.skins.iter().any(|k| k == key)
}

#[derive(Clone)]
pub struct Item {
    pub key: String,
    pub name: String,
    pub sub: String,
    pub kind: &'static str, // skin | song | upload
    pub rarity: &'static str,
    pub id: Option<String>,
    pub src: Option<PathBuf>,
}

#[derive(Serialize, Clone)]
pub struct PubItem {
    key: String,
    name: String,
    sub: String,
    kind: String,
    rarity: String,
}
impl From<&Item> for PubItem {
    fn from(i: &Item) -> Self {
        PubItem { key: i.key.clone(), name: i.name.clone(), sub: i.sub.clone(), kind: i.kind.into(), rarity: i.rarity.into() }
    }
}

fn skin_pool(s: &State, restore: bool) -> Vec<Item> {
    let mut seen: Vec<Item> = vec![];
    // встроенные скины лаунчера доступны всегда
    for b in skins::BUILTINS {
        let key = format!("builtin|{}", b.id);
        seen.push(Item {
            rarity: rarity_of(&key),
            key,
            name: b.name.to_string(),
            sub: "Встроенный скин".into(),
            kind: "skin",
            id: None,
            src: None,
        });
    }
    for i in &s.instances {
        if restore {
            for m in &i.mods {
                skins::restore(i, m); // чтобы видеть все персонажи без подмены
            }
        }
        for x in skins::list(i) {
            if base_char(&x.char_id) {
                continue;
            }
            let Some(m) = i.mods.iter().find(|y| y.folder == x.mod_folder) else { continue };
            let key = format!("{}|{}", m.mod_id, x.char_id);
            if !seen.iter().any(|it| it.key == key) {
                seen.push(Item { rarity: rarity_of(&key), key, name: x.char_id, sub: x.mod_name, kind: "skin", id: None, src: None });
            }
        }
    }
    seen
}

fn find_audio_in(base: &Path, song: &str) -> Option<PathBuf> {
    if song.is_empty() || song.contains(['/', '\\']) || song.contains("..") {
        return None;
    }
    let names = [song.to_string(), song.to_lowercase(), song.to_lowercase().split_whitespace().collect::<Vec<_>>().join("-")];
    for n in &names {
        for sub in ["", "song"] {
            for f in ["Inst.ogg", "Inst.mp3", "Inst.wav"] {
                let p = base.join(n).join(sub).join(f);
                if p.exists() {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// Музыка: пройденные песни, у которых нашёлся инструментал (в папке мода или в базовых песнях сборки), + закрытые загруженные треки
fn music_pool(s: &State) -> Vec<Item> {
    let mut out: Vec<Item> = vec![];
    for e in s.stats.songs.values() {
        let Some(i) = e.inst.as_deref().and_then(|id| s.inst(id)) else { continue };
        // у песен мода — его папка; у базовых песен и отдельных игр — assets/songs и mods/songs
        let (key, bases) = match e.folder.as_deref().and_then(|f| i.mods.iter().find(|m| m.folder == f)) {
            Some(m) => (
                format!("song:{}|{}", m.mod_id, e.song.to_lowercase()),
                vec![i.dir().join("mods").join(&m.folder).join("songs")],
            ),
            None => (
                format!("song:{}|{}", i.id, e.song.to_lowercase()),
                vec![i.dir().join("assets").join("songs"), i.dir().join("mods").join("songs")],
            ),
        };
        if out.iter().any(|it| it.key == key) {
            continue;
        }
        if let Some(src) = bases.iter().find_map(|b| find_audio_in(b, &e.song)) {
            out.push(Item { rarity: rarity_of(&key), key, name: e.song.clone(), sub: e.mod_name.clone(), kind: "song", id: None, src: Some(src) });
        }
    }
    for t in &s.music {
        if !t.unlocked && t.source == "upload" {
            let key = format!("up:{}", t.id);
            out.retain(|it| it.key != key);
            out.push(Item { rarity: rarity_of(&key), key, name: t.title.clone(), sub: "Загруженный трек".into(), kind: "upload", id: Some(t.id.clone()), src: None });
        }
    }
    out
}

fn is_owned(s: &State, it: &Item) -> bool {
    match it.kind {
        "skin" => s.unlocks.skins.contains(&it.key),
        "song" => s.music.iter().any(|t| t.unlocked && t.key.as_deref() == Some(&it.key)),
        _ => false,
    }
}

/// Выдаёт предмет. Возвращает false, если он уже был (дубликат).
fn award(s: &mut State, it: &Item, music_dir: &Path) -> Result<bool, String> {
    match it.kind {
        "skin" => {
            if s.unlocks.skins.contains(&it.key) {
                return Ok(false);
            }
            s.unlocks.skins.push(it.key.clone());
            Ok(true)
        }
        "upload" => {
            let t = s.music.iter_mut().find(|x| Some(&x.id) == it.id.as_ref());
            match t {
                Some(t) if !t.unlocked => {
                    t.unlocked = true;
                    Ok(true)
                }
                _ => Ok(false),
            }
        }
        _ => {
            if is_owned(s, it) {
                return Ok(false);
            }
            let src = it.src.as_ref().ok_or("Нет файла")?;
            fs::create_dir_all(music_dir).map_err(|e| e.to_string())?;
            let id = new_id();
            let ext = src.extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase())).unwrap_or_default();
            fs::copy(src, music_dir.join(format!("{id}{ext}"))).map_err(|e| e.to_string())?; // копия остаётся, даже если мод потом удалят
            s.music.push(Track { id: id.clone(), title: it.name.chars().take(80).collect(), file: format!("{id}{ext}"), source: "case".into(), unlocked: true, key: Some(it.key.clone()) });
            Ok(true)
        }
    }
}

fn pick_one<'a>(pool: &'a [Item]) -> &'a Item {
    let mut by: HashMap<&str, Vec<&Item>> = HashMap::new();
    for it in pool {
        by.entry(it.rarity).or_default().push(it);
    }
    let tiers: Vec<&Tier> = TIERS.iter().filter(|t| by.contains_key(t.id)).collect();
    let total: f64 = tiers.iter().map(|t| t.w).sum();
    let mut rng = rand::rng();
    let mut r = rng.random_range(0..1_000_000u32) as f64 / 1e6 * total;
    for t in &tiers {
        r -= t.w;
        if r < 0.0 {
            let v = &by[t.id];
            return v[rng.random_range(0..v.len())];
        }
    }
    let v = &by[tiers.last().unwrap().id];
    v[rng.random_range(0..v.len())]
}

fn pool_of(s: &State, kind: &str, restore: bool) -> Vec<Item> {
    if kind == "skin" { skin_pool(s, restore) } else { music_pool(s) }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenResult {
    win: PubItem,
    dupe: bool,
    reel: Vec<PubItem>,
    win_index: usize,
    price: i64,
}

pub fn open(s: &mut State, kind: &str, music_dir: &Path, restore: bool) -> Result<OpenResult, String> {
    let price = if kind == "skin" { SKIN_CASE } else { MUSIC_CASE };
    let have = s.coins();
    if have < price {
        return Err(format!("Не хватает коинов: нужно {price}, у тебя {have}"));
    }
    let pool = pool_of(s, kind, restore);
    if pool.is_empty() {
        return Err(if kind == "skin" {
            "В кейсе пока нет скинов: установи моды с новыми BF.".into()
        } else {
            "В кейсе пока нет музыки: пройди песню в сборке на Psych или Codename (инструментал должен лежать в папке игры или мода).".into()
        });
    }
    let win = pick_one(&pool).clone();
    s.wallet.spent += price;
    let fresh = award(s, &win, music_dir)?;
    if !fresh {
        s.wallet.bonus += DUPE; // компенсация за дубликат
    }
    let reel = (0..50).map(|k| if k == 40 { PubItem::from(&win) } else { PubItem::from(pick_one(&pool)) }).collect();
    Ok(OpenResult { win: PubItem::from(&win), dupe: !fresh, reel, win_index: 40, price })
}

pub fn buy(s: &mut State, kind: &str, key: &str, music_dir: &Path, restore: bool) -> Result<(), String> {
    let it = pool_of(s, kind, restore).into_iter().find(|x| x.key == key).ok_or("Предмет не найден")?;
    if is_owned(s, &it) {
        return Err("Этот предмет уже есть".into());
    }
    let price = if kind == "skin" { SKIN } else { MUSIC };
    let have = s.coins();
    if have < price {
        return Err(format!("Не хватает коинов: нужно {price}, у тебя {have}"));
    }
    s.wallet.spent += price;
    award(s, &it, music_dir)?;
    Ok(())
}

#[derive(Serialize)]
pub struct ShopItemView {
    #[serde(flatten)]
    item: PubItem,
    owned: bool,
}
#[derive(Serialize)]
pub struct Prices {
    #[serde(rename = "skinCase")]
    skin_case: i64,
    #[serde(rename = "musicCase")]
    music_case: i64,
    dupe: i64,
    skin: i64,
    music: i64,
}
#[derive(Serialize)]
pub struct TierView {
    id: &'static str,
    name: &'static str,
    col: &'static str,
}
#[derive(Serialize)]
pub struct Catalog {
    skins: Vec<ShopItemView>,
    music: Vec<ShopItemView>,
    prices: Prices,
    coins: i64,
    tiers: Vec<TierView>,
}

pub fn catalog(s: &State, restore: bool) -> Catalog {
    let view = |pool: Vec<Item>| -> Vec<ShopItemView> { pool.iter().map(|it| ShopItemView { item: it.into(), owned: is_owned(s, it) }).collect() };
    Catalog {
        skins: view(skin_pool(s, restore)),
        music: view(music_pool(s)),
        prices: Prices { skin_case: SKIN_CASE, music_case: MUSIC_CASE, dupe: DUPE, skin: SKIN, music: MUSIC },
        coins: s.coins(),
        tiers: TIERS.iter().map(|t| TierView { id: t.id, name: t.name, col: t.col }).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_skins_in_case_pool() {
        let mut s = State::default();
        let cat = catalog(&s, false);
        assert_eq!(cat.skins.len(), skins::BUILTINS.len());
        assert!(cat.skins.iter().any(|x| x.item.key == "builtin|impostor-red"));
        assert!(cat.skins.iter().any(|x| x.item.key == "builtin|kapi"));
        assert!(cat.skins.iter().any(|x| x.item.key == "builtin|stickman"));
        // открываем кейс: должно выпасть что-то из встроенных скинов и разблокироваться
        s.stats.points = 100_000_000;
        let dir = std::env::temp_dir().join(format!("cfd-shop-{}", new_id()));
        let mut unlocked = 0;
        for _ in 0..20 {
            let r = open(&mut s, "skin", &dir, false).unwrap();
            assert!(r.win.key.starts_with("builtin|"));
            unlocked += 1;
        }
        assert!(unlocked == 20);
        assert!(!s.unlocks.skins.is_empty());
        let key = s.unlocks.skins[0].clone();
        let ch = key.trim_start_matches("builtin|");
        assert!(skin_free(&s, &key, ch));
        let _ = fs::remove_dir_all(&dir);
    }
}
