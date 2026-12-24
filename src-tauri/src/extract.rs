//! Распаковка zip / 7z / rar / tar.gz: во временную папку, поднимаем единственную вложенную папку и вливаем в dest.
use std::fs;
use std::path::{Path, PathBuf};

pub async fn extract(archive: &Path, dest: &Path, name: &str) -> Result<(), String> {
    let (a, d, n) = (archive.to_path_buf(), dest.to_path_buf(), name.to_lowercase());
    tokio::task::spawn_blocking(move || extract_sync(&a, &d, &n))
        .await
        .map_err(|e| e.to_string())?
}

/// Распаковывает архив как есть в уже созданную папку `to` (без «подъёма» вложенной папки)
pub async fn unpack(archive: &Path, to: &Path, name: &str) -> Result<(), String> {
    let (a, d, n) = (archive.to_path_buf(), to.to_path_buf(), name.to_lowercase());
    tokio::task::spawn_blocking(move || unpack_sync(&a, &d, &n)).await.map_err(|e| e.to_string())?
}

fn unpack_sync(archive: &Path, tmp: &Path, name: &str) -> Result<(), String> {
    if name.ends_with(".zip") {
        let f = fs::File::open(archive).map_err(|e| e.to_string())?;
        let mut z = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
        z.extract(tmp).map_err(|e| e.to_string())?;
    } else if name.ends_with(".7z") {
        sevenz_rust2::decompress_file(archive, tmp).map_err(|e| e.to_string())?;
    } else if name.ends_with(".rar") {
        unrar_all(archive, tmp)?;
    } else if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        let f = fs::File::open(archive).map_err(|e| e.to_string())?;
        tar::Archive::new(flate2::read::GzDecoder::new(f)).unpack(tmp).map_err(|e| e.to_string())?;
    } else {
        let ext = Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or("");
        return Err(format!("Неподдерживаемый формат: .{ext}"));
    }
    Ok(())
}

fn extract_sync(archive: &Path, dest: &Path, name: &str) -> Result<(), String> {
    let stamp = crate::state::now_ms();
    let tmp = PathBuf::from(format!("{}.x{}", dest.display(), stamp));
    fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let r = (|| -> Result<(), String> {
        unpack_sync(archive, &tmp, name)?;
        let mut root = tmp.clone();
        let top: Vec<_> = fs::read_dir(&tmp).map_err(|e| e.to_string())?.filter_map(|e| e.ok()).collect();
        if top.len() == 1 && top[0].path().is_dir() {
            root = top[0].path();
        }
        fs::create_dir_all(dest).map_err(|e| e.to_string())?;
        copy_dir(&root, dest)
    })();
    let _ = fs::remove_dir_all(&tmp);
    r
}

/// Переносит папку: сначала пробуем переименовать (мгновенно), если другой диск — копируем
pub fn move_dir(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(p) = to.parent() {
        fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    if !to.exists() && fs::rename(from, to).is_ok() {
        return Ok(());
    }
    copy_dir(from, to)
}

fn unrar_all(archive: &Path, to: &Path) -> Result<(), String> {
    let mut ar = unrar::Archive::new(archive).open_for_processing().map_err(|e| e.to_string())?;
    while let Some(header) = ar.read_header().map_err(|e| e.to_string())? {
        ar = if header.entry().is_file() {
            header.extract_with_base(to).map_err(|e| e.to_string())?
        } else {
            header.skip().map_err(|e| e.to_string())?
        };
    }
    Ok(())
}

pub fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| e.to_string())?;
    for e in fs::read_dir(from).map_err(|e| e.to_string())? {
        let e = e.map_err(|e| e.to_string())?;
        let (src, dst) = (e.path(), to.join(e.file_name()));
        if e.file_type().map_err(|e| e.to_string())?.is_dir() {
            copy_dir(&src, &dst)?;
        } else {
            fs::copy(&src, &dst).map_err(|er| format!("{}: {er}", dst.display()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cfd-test-{}-{}", name, crate::state::now_ms()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn zip_with_single_top_folder_is_flattened() {
        let d = tmp("zip");
        let zp = d.join("engine.zip");
        {
            let f = fs::File::create(&zp).unwrap();
            let mut z = zip::ZipWriter::new(f);
            let o = zip::write::SimpleFileOptions::default().unix_permissions(0o755);
            z.start_file("PsychEngine/PsychEngine", o).unwrap();
            z.write_all(&vec![1u8; 2048]).unwrap();
            z.start_file("PsychEngine/assets/x.txt", o).unwrap();
            z.write_all(b"hi").unwrap();
            z.finish().unwrap();
        }
        let dest = d.join("inst");
        extract_sync(&zp, &dest, "engine.zip").unwrap();
        assert!(dest.join("assets/x.txt").exists(), "верхняя папка должна быть поднята");
        #[cfg(target_os = "linux")]
        assert!(crate::engines::find_exe(&dest).is_some(), "исполняемый файл должен находиться");
    }

    #[test]
    fn targz_extracts() {
        let d = tmp("tgz");
        let tp = d.join("e.tar.gz");
        {
            let f = fs::File::create(&tp).unwrap();
            let enc = flate2::write::GzEncoder::new(f, flate2::Compression::fast());
            let mut b = tar::Builder::new(enc);
            let mut h = tar::Header::new_gnu();
            h.set_size(3);
            h.set_mode(0o755);
            h.set_cksum();
            b.append_data(&mut h, "Game/run", &b"abc"[..]).unwrap();
            b.into_inner().unwrap().finish().unwrap();
        }
        let dest = d.join("inst");
        extract_sync(&tp, &dest, "e.tar.gz").unwrap();
        assert!(dest.join("run").exists());
    }

    #[test]
    fn bad_archive_reports_error() {
        let d = tmp("bad");
        let p = d.join("x.zip");
        fs::write(&p, b"<html>not a zip</html>").unwrap();
        assert!(extract_sync(&p, &d.join("o"), "x.zip").is_err());
    }
}
