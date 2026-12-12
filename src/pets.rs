use crate::store::{self, Result};
#[cfg(test)]
use gtk::gdk_pixbuf::Colorspace;
use gtk::gdk_pixbuf::{InterpType, Pixbuf};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
const MAX_FILE: u64 = 16 * 1024 * 1024;
#[derive(Clone, Debug)]
pub struct Pet {
    pub manifest: PathBuf,
    pub name: String,
    pub source: String,
    pub image: PathBuf,
    pub rows: i32,
}
pub fn read_manifest(path: &Path, source: &str) -> Result<Pet> {
    if fs::metadata(path)?.len() > 16384 {
        return Err("pet.json terlalu besar".into());
    }
    let value: Value = serde_json::from_slice(&fs::read(path)?)?;
    let folder = path
        .parent()
        .ok_or("Folder pet tidak valid")?
        .canonicalize()?;
    let relative = Path::new(
        value["spritesheetPath"]
            .as_str()
            .ok_or("Paket harus berisi spritesheetPath")?,
    );
    if relative.is_absolute() {
        return Err("Path sprite harus berada di dalam paket".into());
    }
    let image = folder.join(relative).canonicalize()?;
    if !image.starts_with(&folder) || !image.is_file() || fs::metadata(&image)?.len() > MAX_FILE {
        return Err("Sprite tidak valid atau terlalu besar".into());
    }
    let version = value["spriteVersionNumber"].as_i64().unwrap_or(1);
    let rows = match version {
        1 => 9,
        2 => 11,
        _ => return Err("Versi sprite belum didukung; gunakan paket v1 atau v2".into()),
    };
    let (_, width, height) = Pixbuf::file_info(&image).ok_or("Gambar sprite tidak bisa dibaca")?;
    if !(8..=4096).contains(&width)
        || !(rows..=4096).contains(&height)
        || width % 8 != 0
        || height % rows != 0
    {
        return Err("Atlas pet harus berupa grid 8×9 (v1) atau 8×11 (v2)".into());
    }
    Ok(Pet {
        manifest: path.canonicalize()?,
        name: value["displayName"]
            .as_str()
            .or_else(|| value["name"].as_str())
            .unwrap_or("Pet")
            .chars()
            .take(100)
            .collect(),
        source: source.into(),
        image,
        rows,
    })
}
pub fn discover() -> Vec<Pet> {
    let user = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let roots = [
        (store::data_dir().join("pets"), "Imported"),
        (
            std::env::var_os("CODEX_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| user.join(".codex"))
                .join("pets"),
            "Codex",
        ),
        (
            std::env::var_os("CLAUDE_PET_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| user.join(".claude-pet"))
                .join("pets"),
            "Claude",
        ),
        (user.join(".codepet/pets"), "Claude"),
        (user.join(".claude/pets"), "Claude"),
    ];
    let mut found = vec![];
    let mut seen = HashSet::new();
    for (root, source) in roots {
        if let Ok(entries) = fs::read_dir(root) {
            for entry in entries.flatten().take(128) {
                if let Ok(pet) = read_manifest(&entry.path().join("pet.json"), source)
                    && seen.insert(pet.manifest.clone())
                {
                    found.push(pet);
                }
            }
        }
    }
    found.sort_by(|a, b| a.name.cmp(&b.name).then(a.source.cmp(&b.source)));
    found
}
pub struct Sprite {
    pub frames: Vec<Vec<Pixbuf>>,
    pub width: i32,
    pub height: i32,
}
fn visible(pixbuf: &Pixbuf) -> bool {
    if !pixbuf.has_alpha() {
        return true;
    }
    let bytes = pixbuf.read_pixel_bytes();
    let pixels = bytes.as_ref();
    let channels = pixbuf.n_channels() as usize;
    let stride = pixbuf.rowstride() as usize;
    let width = pixbuf.width() as usize;
    (0..pixbuf.height() as usize).any(|y| {
        (0..width).any(|x| {
            pixels
                .get(y * stride + x * channels + channels - 1)
                .is_some_and(|alpha| *alpha > 0)
        })
    })
}
impl Sprite {
    pub fn load(pet: &Pet, height: i32) -> Result<Self> {
        let sheet = Pixbuf::from_file(&pet.image)?;
        let (cw, ch) = (sheet.width() / 8, sheet.height() / pet.rows);
        let height = height.clamp(48, 128);
        let width = ((cw as f64 / ch as f64) * height as f64).round() as i32;
        let mut frames = vec![];
        for row in 0..pet.rows {
            let mut valid = vec![];
            for col in 0..8 {
                let frame = sheet.new_subpixbuf(col * cw, row * ch, cw, ch);
                if visible(&frame) {
                    valid.push(
                        frame
                            .scale_simple(width, height, InterpType::Bilinear)
                            .ok_or("Sprite gagal di-resize")?,
                    );
                }
            }
            frames.push(valid);
        }
        if frames[0].is_empty() {
            return Err("Paket tidak memiliki frame idle yang terlihat".into());
        }
        Ok(Self {
            frames,
            width,
            height,
        })
    }
    pub fn frame(&self, row: usize, index: usize) -> &Pixbuf {
        let row = self
            .frames
            .get(row)
            .filter(|v| !v.is_empty())
            .unwrap_or(&self.frames[0]);
        &row[index % row.len()]
    }
}
struct Stage(PathBuf);
impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn manifests(root: &Path, depth: u8, result: &mut Vec<PathBuf>) -> Result<()> {
    if depth > 3 {
        return Ok(());
    }
    for entry in fs::read_dir(root)?.take(128) {
        let entry = entry?;
        if entry.file_type()?.is_symlink() {
            return Err("Paket tidak boleh mengandung symlink".into());
        }
        let path = entry.path();
        if path.is_dir() {
            manifests(&path, depth + 1, result)?;
        } else if path.file_name().is_some_and(|n| n == "pet.json") {
            result.push(path);
        }
    }
    Ok(())
}
pub fn import(source: &Path, destination: &Path) -> Result<Pet> {
    fs::create_dir_all(destination)?;
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let stage = Stage(destination.join(format!(".import-{}-{stamp}", std::process::id())));
    fs::create_dir(&stage.0)?;
    let manifest = if source
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("zip"))
    {
        let mut archive = zip::ZipArchive::new(File::open(source)?)?;
        if archive.len() > 64 {
            return Err("Paket ZIP berisi terlalu banyak file".into());
        }
        let mut total = 0;
        for i in 0..archive.len() {
            let file = archive.by_index(i)?;
            let relative = file
                .enclosed_name()
                .ok_or("Path ZIP tidak aman")?
                .to_owned();
            if file.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) {
                return Err("Symlink di dalam ZIP tidak didukung".into());
            }
            total += file.size();
            if file.size() > MAX_FILE || total > 32 * 1024 * 1024 {
                return Err("Paket pet terlalu besar".into());
            }
            let path = stage.0.join("unpacked").join(relative);
            if file.is_dir() {
                fs::create_dir_all(&path)?;
            } else {
                fs::create_dir_all(path.parent().ok_or("Path ZIP tidak valid")?)?;
                let written =
                    std::io::copy(&mut file.take(MAX_FILE + 1), &mut File::create(&path)?)?;
                if written > MAX_FILE {
                    return Err("File pet terlalu besar".into());
                }
            }
        }
        let mut found = vec![];
        manifests(&stage.0.join("unpacked"), 0, &mut found)?;
        if found.len() != 1 {
            return Err("Pilih ZIP dengan tepat satu pet.json".into());
        }
        found.remove(0)
    } else if source.is_dir() {
        source.join("pet.json")
    } else {
        source.to_owned()
    };
    let pet = read_manifest(&manifest, "Imported")?;
    Sprite::load(&pet, 72)?;
    let mut value: Value = serde_json::from_slice(&fs::read(&manifest)?)?;
    let ext = pet
        .image
        .extension()
        .and_then(|e| e.to_str())
        .filter(|e| e.len() < 8)
        .unwrap_or("png");
    let file = format!("spritesheet.{ext}");
    fs::copy(&pet.image, stage.0.join(&file))?;
    value["spritesheetPath"] = json!(file);
    fs::write(stage.0.join("pet.json"), serde_json::to_vec_pretty(&value)?)?;
    let _ = fs::remove_dir_all(stage.0.join("unpacked"));
    let id = value["id"]
        .as_str()
        .unwrap_or("pet")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(40)
        .collect::<String>();
    let final_dir = destination.join(format!("{id}-{stamp}"));
    fs::rename(&stage.0, &final_dir)?;
    read_manifest(&final_dir.join("pet.json"), "Imported")
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    fn fixture() -> Stage {
        let dir = Stage(std::env::temp_dir().join(format!(
                "achor-pet-test-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            )));
        fs::create_dir_all(&dir.0).unwrap();
        dir
    }
    fn package(root: &Path) -> PathBuf {
        let mut bytes = vec![0; 8 * 24 * 9 * 26 * 4];
        for row in 0..9 {
            let at = (row * 26 * 8 * 24) * 4;
            bytes[at + 3] = 255;
        }
        let sheet =
            Pixbuf::from_mut_slice(bytes, Colorspace::Rgb, true, 8, 8 * 24, 9 * 26, 8 * 24 * 4);
        sheet.savev(root.join("sprite.png"), "png", &[]).unwrap();
        fs::write(root.join("pet.json"),json!({"id":"test","displayName":"Test","spriteVersionNumber":1,"spritesheetPath":"sprite.png"}).to_string()).unwrap();
        root.join("pet.json")
    }
    #[test]
    fn invisible_frames_are_filtered_and_import_is_independent() {
        let source = fixture();
        let manifest = package(&source.0);
        let pet = read_manifest(&manifest, "Test").unwrap();
        let sprite = Sprite::load(&pet, 72).unwrap();
        assert!(sprite.frames.iter().all(|row| row.len() == 1));
        assert_eq!(sprite.frame(4, 99).height(), 72);
        let dest = fixture();
        let imported = import(&manifest, &dest.0).unwrap();
        fs::remove_dir_all(&source.0).unwrap();
        assert!(Sprite::load(&imported, 72).is_ok());
    }
    #[test]
    fn manifest_path_escape_is_rejected() {
        let source = fixture();
        let outside = fixture();
        let _ = package(&outside.0);
        fs::write(
            source.0.join("pet.json"),
            json!({"spritesheetPath":outside.0.join("sprite.png")}).to_string(),
        )
        .unwrap();
        assert!(read_manifest(&source.0.join("pet.json"), "Test").is_err());
    }
    #[test]
    fn zip_traversal_is_rejected() {
        let source = fixture();
        let archive = source.0.join("bad.zip");
        let mut writer = zip::ZipWriter::new(File::create(&archive).unwrap());
        writer
            .start_file("../escape", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"invalid").unwrap();
        writer.finish().unwrap();
        let dest = fixture();
        assert!(import(&archive, &dest.0).is_err());
        assert!(fs::read_dir(&dest.0).unwrap().next().is_none());
    }
}
