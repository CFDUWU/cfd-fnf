//! Редактор песен: проекты, экспорт в Psych / Codename.
use crate::state::{new_id, now_ms, Instance};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use tokio::process::Command;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Note {
    pub t: i64,
    pub lane: i64,
    #[serde(default)]
    pub len: i64,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct BpmChange {
    pub step: i64,
    pub bpm: f64,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub bpm: f64,
    pub speed: f64,
    pub notes: Vec<Note>,
    #[serde(default, rename = "bpmChanges")]
    pub bpm_changes: Vec<BpmChange>,
    pub inst: Option<String>,
    pub voices: Option<String>,
    pub created: i64,
}

fn id_ok(id: &str) -> bool {
    (4..=16).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}
fn pdir(root: &Path, id: &str) -> Result<PathBuf, String> {
    if !id_ok(id) {
        return Err("Неверный id песни".into());
    }
    Ok(root.join(id))
}
fn read_p(root: &Path, id: &str) -> Result<Project, String> {
    let t = fs::read_to_string(pdir(root, id)?.join("project.json")).map_err(|e| format!("Песня не найдена: {e}"))?;
    serde_json::from_str(&t).map_err(|e| format!("Проект повреждён: {e}"))
}
fn write_p(root: &Path, p: &Project) -> Result<Project, String> {
    let d = pdir(root, &p.id)?;
    fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    fs::write(d.join("project.json"), serde_json::to_string(p).unwrap()).map_err(|e| e.to_string())?;
    Ok(p.clone())
}
fn num(v: &Value, lo: f64, hi: f64, d: f64) -> f64 {
    let x = v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok())).filter(|x| x.is_finite()).unwrap_or(d);
    x.clamp(lo, hi)
}
fn int(v: &Value) -> i64 {
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok())).filter(|x| x.is_finite()).map(|x| x.floor() as i64).unwrap_or(0)
}

// BPM-метки: { step, bpm } с шагом, кратным 16 (начало такта). Базовый BPM — с шага 0.
fn changes(p: &Project) -> Vec<BpmChange> {
    let mut l = vec![BpmChange { step: 0, bpm: p.bpm }];
    l.extend(p.bpm_changes.iter().cloned());
    l.sort_by_key(|x| x.step);
    l
}
fn bpm_at(p: &Project, step: i64) -> f64 {
    changes(p).into_iter().filter(|x| x.step <= step).last().map(|x| x.bpm).unwrap_or(p.bpm)
}
fn step_to_ms(p: &Project, step: i64) -> f64 {
    let l = changes(p);
    let mut ms = 0.0;
    for (i, c) in l.iter().enumerate() {
        let from = c.step;
        if step <= from {
            break;
        }
        let to = l.get(i + 1).map(|n| n.step).unwrap_or(i64::MAX);
        ms += (step.min(to) - from) as f64 * 15000.0 / c.bpm;
    }
    ms
}
fn r(x: f64) -> i64 {
    x.round() as i64
}

#[derive(Serialize)]
pub struct Summary {
    id: String,
    name: String,
    bpm: f64,
    notes: usize,
    t: i64,
}

pub fn list(root: &Path) -> Vec<Summary> {
    let Ok(rd) = fs::read_dir(root) else { return vec![] };
    let mut v: Vec<Summary> = rd
        .flatten()
        .filter_map(|e| {
            let id = e.file_name().to_string_lossy().to_string();
            if !id_ok(&id) {
                return None;
            }
            let p = read_p(root, &id).ok()?;
            Some(Summary { id, name: p.name, bpm: p.bpm, notes: p.notes.len(), t: p.created })
        })
        .collect();
    v.sort_by(|a, b| b.t.cmp(&a.t));
    v
}

#[derive(Deserialize)]
pub struct CreateArgs {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub bpm: Value,
}
pub fn create(root: &Path, a: CreateArgs) -> Result<Project, String> {
    let name: String = a.name.trim().chars().take(60).collect();
    let p = Project {
        id: new_id(),
        name: if name.is_empty() { "Новая песня".into() } else { name },
        bpm: num(&a.bpm, 30.0, 400.0, 120.0),
        speed: 2.0,
        notes: vec![],
        bpm_changes: vec![],
        inst: None,
        voices: None,
        created: now_ms(),
    };
    write_p(root, &p)
}
pub fn get(root: &Path, id: &str) -> Result<Project, String> {
    read_p(root, id)
}

pub fn save(root: &Path, p: &Value) -> Result<bool, String> {
    let id = p["id"].as_str().ok_or("Нет id")?;
    let old = read_p(root, id)?; // имена аудио-файлов берём только с диска
    let notes: Vec<Note> = p["notes"]
        .as_array()
        .map(|a| a.iter().take(50000).map(|n| Note { t: int(&n["t"]), lane: int(&n["lane"]), len: int(&n["len"]) }).collect())
        .unwrap_or_default();
    let notes = notes.into_iter().filter(|n| n.t >= 0 && n.t < 200000 && (0..8).contains(&n.lane) && n.len >= 0 && n.len < 5000).collect();
    let mut seen: std::collections::BTreeMap<i64, f64> = Default::default();
    for x in p["bpmChanges"].as_array().map(|a| a.iter().take(500).collect::<Vec<_>>()).unwrap_or_default() {
        let step = int(&x["step"]);
        if step > 0 && step % 16 == 0 && step < 200000 {
            seen.insert(step, num(&x["bpm"], 30.0, 400.0, 120.0));
        }
    }
    let name: String = p["name"].as_str().map(|s| s.to_string()).filter(|s| !s.is_empty()).unwrap_or(old.name.clone()).chars().take(60).collect();
    let np = Project {
        bpm_changes: seen.into_iter().map(|(step, bpm)| BpmChange { step, bpm }).collect(),
        name,
        bpm: num(&p["bpm"], 30.0, 400.0, old.bpm),
        speed: num(&p["speed"], 0.5, 10.0, old.speed),
        notes,
        ..old
    };
    write_p(root, &np)?;
    Ok(true)
}

pub fn del(root: &Path, id: &str) -> Result<bool, String> {
    let _ = fs::remove_dir_all(pdir(root, id)?);
    Ok(true)
}

pub fn set_audio(root: &Path, id: &str, kind: &str, src: &Path) -> Result<Project, String> {
    if !["inst", "voices"].contains(&kind) {
        return Err("Неверный тип аудио".into());
    }
    let mut p = read_p(root, id)?;
    let d = pdir(root, id)?;
    let old = if kind == "inst" { &p.inst } else { &p.voices };
    if let Some(o) = old {
        let _ = fs::remove_file(d.join(o));
    }
    let ext = src.extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase())).unwrap_or_default();
    let file = format!("{kind}{ext}");
    fs::copy(src, d.join(&file)).map_err(|e| e.to_string())?;
    if kind == "inst" { p.inst = Some(file) } else { p.voices = Some(file) }
    write_p(root, &p)
}

pub fn audio_path(root: &Path, id: &str, kind: &str) -> Result<Option<PathBuf>, String> {
    let p = read_p(root, id)?;
    let f = match kind {
        "inst" => p.inst,
        "voices" => p.voices,
        _ => None,
    };
    Ok(f.map(|f| pdir(root, id).unwrap().join(f)))
}

/* ---------- Экспорт ---------- */
fn ascii_name(n: &str, id: &str) -> String {
    // как normalize('NFKD') + удаление всего, кроме [\w\s-]: оставляем только ASCII-буквы/цифры/_/пробел/-
    let s: String = n.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-' || c.is_whitespace()).collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.is_empty() { format!("song {}", &id[id.len().saturating_sub(4)..]) } else { s }
}
fn folder_of(n: &str) -> String {
    n.to_lowercase().split_whitespace().collect::<Vec<_>>().join("-")
}

fn build_psych(p: &Project, name: &str) -> Value {
    let last = p.notes.iter().map(|n| n.t + n.len).max().unwrap_or(0).max(0);
    let mut sections = vec![];
    let mut prev = p.bpm;
    for s in 0..=(last / 16) {
        let mut in_sec: Vec<&Note> = p.notes.iter().filter(|n| n.t / 16 == s).collect();
        in_sec.sort_by_key(|n| n.t);
        let pl = in_sec.iter().filter(|n| n.lane >= 4).count();
        let must = pl >= in_sec.len() - pl; // камера на того, у кого больше нот
        let bpm = bpm_at(p, s * 16);
        let notes: Vec<Value> = in_sec
            .iter()
            .map(|n| {
                let lane = if (n.lane >= 4) == must { n.lane % 4 } else { n.lane % 4 + 4 };
                json!([r(step_to_ms(p, n.t)), lane, r(step_to_ms(p, n.t + n.len)) - r(step_to_ms(p, n.t))])
            })
            .collect();
        sections.push(json!({
            "sectionNotes": notes, "sectionBeats": 4, "lengthInSteps": 16, "mustHitSection": must, "gfSection": false,
            "bpm": bpm, "changeBPM": bpm != prev, "altAnim": false, "typeOfSection": 0
        }));
        prev = bpm;
    }
    json!({ "song": { "song": name, "notes": sections, "events": [], "bpm": p.bpm, "needsVoices": p.voices.is_some(),
        "player1": "bf", "player2": "dad", "gfVersion": "gf", "speed": p.speed, "stage": "stage", "validScore": true } })
}

fn build_cne(p: &Project, folder: &str) -> Value {
    let side = |v: bool| -> Vec<Value> {
        let mut ns: Vec<&Note> = p.notes.iter().filter(|n| (n.lane >= 4) == v).collect();
        ns.sort_by_key(|n| n.t);
        ns.iter()
            .map(|n| json!({ "time": r(step_to_ms(p, n.t)), "id": n.lane % 4, "sLen": r(step_to_ms(p, n.t + n.len)) - r(step_to_ms(p, n.t)), "type": 0 }))
            .collect()
    };
    json!({
        "strumLines": [
            { "characters": ["dad"], "type": 0, "notes": side(false), "position": "dad", "visible": true },
            { "characters": ["bf"], "type": 1, "notes": side(true), "position": "boyfriend", "visible": true },
            { "characters": ["gf"], "type": 2, "notes": [], "position": "girlfriend", "visible": false }
        ],
        "events": p.bpm_changes.iter().map(|c| json!({ "time": r(step_to_ms(p, c.step)), "name": "BPM Change", "params": [c.bpm] })).collect::<Vec<_>>(),
        "meta": { "name": folder }, "stage": "stage", "scrollSpeed": p.speed, "codenameChart": true, "noteTypes": [], "fromMods": true
    })
}

/// ffmpeg ищем рядом с данными лаунчера (data/bin/ffmpeg) или в PATH
async fn find_ffmpeg(data: &Path) -> Option<PathBuf> {
    let local = data.join("bin").join(if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" });
    if local.exists() {
        return Some(local);
    }
    let name = PathBuf::from("ffmpeg");
    let ok = Command::new(&name).arg("-version").stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().await.map(|s| s.success()).unwrap_or(false);
    ok.then_some(name)
}

async fn to_ogg(data: &Path, src: &Path, dest: &Path) -> Result<(), String> {
    if src.extension().map(|e| e.eq_ignore_ascii_case("ogg")).unwrap_or(false) {
        fs::copy(src, dest).map_err(|e| e.to_string())?;
        return Ok(());
    }
    let ff = find_ffmpeg(data).await.ok_or("Для конвертации в .ogg нужен ffmpeg (установи его и добавь в PATH) или загрузи файл в формате .ogg")?;
    let mut cmd = Command::new(ff);
    cmd.args(["-y", "-i"]).arg(src).args(["-vn", "-c:a", "libvorbis", "-q:a", "5"]).arg(dest).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    let st = cmd.status().await.map_err(|e| e.to_string())?;
    if st.success() { Ok(()) } else { Err("ffmpeg: не удалось конвертировать аудио".into()) }
}

pub struct Exported {
    pub folder: String,
    pub name: String,
}

pub async fn export_to(data: &Path, root: &Path, id: &str, inst: &Instance) -> Result<Exported, String> {
    let p = read_p(root, id)?;
    let pd = pdir(root, id)?;
    let inst_file = p.inst.clone().ok_or("Сначала загрузи инструментал")?;
    if !["Psych Engine", "Codename Engine"].contains(&inst.engine.as_str()) {
        return Err("Экспорт доступен для Psych Engine и Codename Engine".into());
    }
    let name = ascii_name(&p.name, id);
    let folder = folder_of(&name);
    let mod_folder = format!("cfd-{folder}");
    let mroot = inst.dir().join("mods").join(&mod_folder);
    let mk = |parts: &[&str]| -> Result<PathBuf, String> {
        let mut d = mroot.clone();
        for x in parts {
            d.push(x);
        }
        fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        Ok(d)
    };
    let wj = |file: PathBuf, obj: Value| -> Result<(), String> { fs::write(file, serde_json::to_string_pretty(&obj).unwrap()).map_err(|e| e.to_string()) };
    let audio = |d: PathBuf| {
        let (pd, inst_file, voices) = (pd.clone(), inst_file.clone(), p.voices.clone());
        async move {
            to_ogg(data, &pd.join(&inst_file), &d.join("Inst.ogg")).await?;
            match voices {
                Some(v) => to_ogg(data, &pd.join(v), &d.join("Voices.ogg")).await?,
                None => {
                    let _ = fs::remove_file(d.join("Voices.ogg"));
                }
            }
            Ok::<(), String>(())
        }
    };
    if inst.engine == "Psych Engine" {
        audio(mk(&["songs", &folder])?).await?;
        wj(mk(&["data", &folder])?.join(format!("{folder}.json")), build_psych(&p, &name))?;
        wj(
            mk(&["weeks"])?.join(format!("{folder}.json")),
            json!({
                "songs": [[name, "dad", [165, 0, 255]]], "weekCharacters": ["dad", "bf", "gf"], "weekBackground": "stage", "weekBefore": "tutorial",
                "storyName": p.name, "weekName": p.name, "freeplayColor": [165, 0, 255], "startUnlocked": true, "hideStoryMode": true,
                "hideFreeplay": false, "difficulties": "Normal"
            }),
        )?;
        wj(mroot.join("pack.json"), json!({ "name": p.name, "description": "Создано в CFD-FNF Лаунчере", "restart": false, "runsGlobally": false, "color": [165, 0, 255] }))?;
    } else {
        let sd = mk(&["songs", &folder])?;
        audio(mk(&["songs", &folder, "song"])?).await?;
        wj(mk(&["songs", &folder, "charts"])?.join("normal.json"), build_cne(&p, &folder))?;
        wj(
            sd.join("meta.json"),
            json!({ "name": folder, "displayName": p.name, "bpm": p.bpm, "beatsPerMeasure": 4, "stepsPerBeat": 4, "needsVoices": p.voices.is_some(),
                "icon": "dad", "color": "#A500FF", "difficulties": ["normal"], "coopAllowed": false, "opponentModeAllowed": true }),
        )?;
        wj(sd.join("psych-chart.json"), build_psych(&p, &name))?; // запасной вариант: в Codename есть «Import from… Psych»
    }
    Ok(Exported { folder: mod_folder, name: p.name })
}
