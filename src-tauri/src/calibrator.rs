//! Калибровщик скинов: отдаёт фронтенду кадры/анимации встроенных скинов
//! и сохраняет выставленные вручную смещения в data/skin_calibration.json.
//! Ничего в игре/состоянии лаунчера не меняет.
use crate::skins;
use crate::state::AppState;
use regex::Regex;
use serde::Serialize;
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use tauri::State;

#[derive(Serialize)]
pub struct CalSkin {
    id: String,
    name: String,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct CalFrame {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    frame_x: f64,
    frame_y: f64,
    frame_w: f64,
    frame_h: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalAnim {
    name: String,
    source: String,
    fps: f64,
    #[serde(rename = "loop")]
    looping: bool,
    x: f64,
    y: f64,
    frames: Vec<CalFrame>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalSkinData {
    id: String,
    name: String,
    sprite: String,
    image: String,
    scale: f64,
    flip_x: bool,
    anims: Vec<CalAnim>,
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let re = Regex::new(&format!(r#"\b{}\s*=\s*"([^"]*)""#, regex::escape(name))).ok()?;
    re.captures(tag).map(|c| c[1].to_string())
}
fn num_attr(tag: &str, name: &str, def: f64) -> f64 {
    attr(tag, name).and_then(|s| s.trim().parse::<f64>().ok()).unwrap_or(def)
}
fn bool_attr(tag: &str, name: &str, def: bool) -> bool {
    attr(tag, name).map(|s| s.eq_ignore_ascii_case("true")).unwrap_or(def)
}

fn parse_frames(xml: &str) -> Vec<(String, CalFrame)> {
    let re = Regex::new(r"(?s)<SubTexture\b([^>]*)>").unwrap();
    let mut out = vec![];
    for c in re.captures_iter(xml) {
        let t = &c[1];
        let Some(name) = attr(t, "name") else { continue };
        let w = num_attr(t, "width", 0.0);
        let h = num_attr(t, "height", 0.0);
        out.push((
            name,
            CalFrame {
                x: num_attr(t, "x", 0.0),
                y: num_attr(t, "y", 0.0),
                w,
                h,
                frame_x: num_attr(t, "frameX", 0.0),
                frame_y: num_attr(t, "frameY", 0.0),
                frame_w: num_attr(t, "frameWidth", w),
                frame_h: num_attr(t, "frameHeight", h),
            },
        ));
    }
    out
}

fn frames_for(frames: &[(String, CalFrame)], source: &str) -> Vec<CalFrame> {
    let mut found: Vec<(u64, CalFrame)> = vec![];
    for (n, f) in frames {
        if let Some(rest) = n.strip_prefix(source) {
            if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
                if let Ok(idx) = rest.parse::<u64>() {
                    found.push((idx, f.clone()));
                }
            }
        }
    }
    found.sort_by_key(|x| x.0);
    found.into_iter().map(|x| x.1).collect()
}

fn parse_anims(b: &skins::Builtin) -> Vec<CalAnim> {
    let frames = parse_frames(b.sprite_xml);
    let re = Regex::new(r"(?s)<anim\b([^>]*)/?>").unwrap();
    let mut out = vec![];
    for c in re.captures_iter(b.cne_xml) {
        let t = &c[1];
        let Some(name) = attr(t, "name") else { continue };
        let Some(source) = attr(t, "anim") else { continue };
        let fs = frames_for(&frames, &source);
        if fs.is_empty() {
            continue;
        }
        out.push(CalAnim {
            name,
            source,
            fps: num_attr(t, "fps", 24.0),
            looping: bool_attr(t, "loop", false),
            x: num_attr(t, "x", 0.0),
            y: num_attr(t, "y", 0.0),
            frames: fs,
        });
    }
    out
}

fn b64_encode(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    let mut i = 0;
    while i < data.len() {
        let a = data[i] as u32;
        let b = if i + 1 < data.len() { data[i + 1] as u32 } else { 0 };
        let c = if i + 2 < data.len() { data[i + 2] as u32 } else { 0 };
        let n = (a << 16) | (b << 8) | c;
        out.push(T[((n >> 18) & 63) as usize] as char);
        out.push(T[((n >> 12) & 63) as usize] as char);
        out.push(if i + 1 < data.len() { T[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if i + 2 < data.len() { T[(n & 63) as usize] as char } else { '=' });
        i += 3;
    }
    out
}

#[tauri::command]
pub fn calibrator_skins() -> Vec<CalSkin> {
    skins::BUILTINS
        .iter()
        .map(|b| CalSkin { id: b.id.into(), name: b.name.into() })
        .collect()
}

#[tauri::command]
pub fn calibrator_skin(id: String) -> Result<CalSkinData, String> {
    let b = skins::builtin(&id).ok_or("Скин не найден")?;
    let img = b64_encode(b.sprite_png);
    let mut scale = 1.0;
    let mut flip_x = false;
    if let Ok(j) = serde_json::from_str::<Value>(b.psych_json) {
        scale = j["scale"].as_f64().unwrap_or(1.0);
        flip_x = j["flip_x"].as_bool().unwrap_or(false);
    }
    Ok(CalSkinData {
        id: b.id.into(),
        name: b.name.into(),
        sprite: b.sprite.into(),
        image: format!("data:image/png;base64,{img}"),
        scale,
        flip_x,
        anims: parse_anims(b),
    })
}

fn cal_file(st: &AppState) -> PathBuf {
    st.data.join("skin_calibration.json")
}

#[tauri::command]
pub fn calibrator_load(st: State<'_, AppState>) -> Value {
    fs::read_to_string(cal_file(&st))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .unwrap_or_else(|| json!({}))
}

#[tauri::command]
pub fn calibrator_save(st: State<'_, AppState>, id: String, data: Value) -> Result<String, String> {
    if skins::builtin(&id).is_none() {
        return Err("Скин не найден".into());
    }
    let path = cal_file(&st);
    let mut root: Value = fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .filter(|v| v.is_object())
        .unwrap_or_else(|| json!({}));
    let obj = root.as_object_mut().ok_or("Повреждён файл калибровки")?;
    obj.insert(
        id,
        json!({
            "updated": crate::state::now_ms(),
            "animations": data,
        }),
    );
    if let Some(p) = path.parent() {
        let _ = fs::create_dir_all(p);
    }
    fs::write(&path, serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().into_owned())
}
