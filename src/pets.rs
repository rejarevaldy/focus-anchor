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
    pub columns: i32,
    pub claude_layout: bool,
}
pub fn read_manifest(path: &Path, source: &str) -> Result<Pet> {
    if fs::metadata(path)?.len() > 16384 {
        return Err("pet.json is too large".into());
    }
    let value: Value = serde_json::from_slice(&fs::read(path)?)?;
    let folder = path.parent().ok_or("Invalid pet folder")?.canonicalize()?;
    let relative = Path::new(
        value["spritesheetPath"]
            .as_str()
            .or_else(|| value["spritesheet"].as_str())
            .ok_or("The pet manifest must specify a spritesheet")?,
    );
    if relative.is_absolute() {
        return Err("The sprite path must stay inside the package".into());
    }
    let image = folder.join(relative).canonicalize()?;
    if !image.starts_with(&folder) || !image.is_file() || fs::metadata(&image)?.len() > MAX_FILE {
        return Err("Invalid or oversized spritesheet".into());
    }
    let version = value["spriteVersionNumber"].as_i64().unwrap_or(1);
    let rows = match version {
        1 => 9,
        2 => 11,
        _ => return Err("Unsupported sprite version; use v1 or v2".into()),
    };
    let (_, width, height) = Pixbuf::file_info(&image)
        .ok_or("Cannot read the spritesheet. WebP files require webp-pixbuf-loader.")?;
    let (columns, rows) = match (
        value["grid"]["cols"].as_i64(),
        value["grid"]["rows"].as_i64(),
    ) {
        (Some(columns), Some(rows)) => (
            i32::try_from(columns).unwrap_or(0),
            i32::try_from(rows).unwrap_or(0),
        ),
        _ if value["spritesheetPath"].is_null() && width % 9 == 0 && height % 8 == 0 => (9, 8),
        _ => (8, rows),
    };
    if !matches!((columns, rows), (8, 9) | (8, 11) | (9, 8))
        || !(columns..=4096).contains(&width)
        || !(rows..=4096).contains(&height)
        || width % columns != 0
        || height % rows != 0
    {
        return Err("Use a Codex 8×9 / 8×11 or Claude Pet 9×8 spritesheet grid".into());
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
        columns,
        claude_layout: columns == 9 && rows == 8,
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
        let (cw, ch) = (sheet.width() / pet.columns, sheet.height() / pet.rows);
        let height = height.clamp(48, 128);
        let width = (((cw as f64 / ch as f64) * height as f64).round() as i32).clamp(1, 192);
        let mut frames = vec![];
        for row in 0..pet.rows {
            let mut valid = vec![];
            for col in 0..pet.columns {
                let frame = sheet.new_subpixbuf(col * cw, row * ch, cw, ch);
                if visible(&frame) {
                    valid.push(
                        frame
                            .scale_simple(width, height, InterpType::Bilinear)
                            .ok_or("Cannot resize sprite")?,
                    );
                }
            }
            frames.push(valid);
        }
        if frames[0].is_empty() {
            return Err("The package has no visible idle frames".into());
        }
        if pet.claude_layout {
            // Claude Pet: idle, wave, run, failed, review, jump, extra1, extra2.
            // Normalize into the Codex state order used by the native renderer.
            frames = [0, 2, 2, 1, 5, 3, 4, 2, 4]
                .into_iter()
                .map(|row| frames[row].clone())
                .collect();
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
            return Err("Pet packages cannot contain symlinks".into());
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
            return Err("The ZIP contains too many files".into());
        }
        let mut total = 0;
        for i in 0..archive.len() {
            let file = archive.by_index(i)?;
            let relative = file.enclosed_name().ok_or("Unsafe ZIP path")?.to_owned();
            if file.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) {
                return Err("ZIP symlinks are not supported".into());
            }
            total += file.size();
            if file.size() > MAX_FILE || total > 32 * 1024 * 1024 {
                return Err("The pet package is too large".into());
            }
            let path = stage.0.join("unpacked").join(relative);
            if file.is_dir() {
                fs::create_dir_all(&path)?;
            } else {
                fs::create_dir_all(path.parent().ok_or("Invalid ZIP path")?)?;
                let written =
                    std::io::copy(&mut file.take(MAX_FILE + 1), &mut File::create(&path)?)?;
                if written > MAX_FILE {
                    return Err("The pet file is too large".into());
                }
            }
        }
        let mut found = vec![];
        manifests(&stage.0.join("unpacked"), 0, &mut found)?;
        if found.len() != 1 {
            return Err("Choose a ZIP containing exactly one pet.json".into());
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
    value["grid"] = json!({"cols":pet.columns,"rows":pet.rows});
    fs::write(stage.0.join("pet.json"), serde_json::to_vec_pretty(&value)?)?;
    let _ = fs::remove_dir_all(stage.0.join("unpacked"));
    let id = value["id"]
        .as_str()
        .or_else(|| value["slug"].as_str())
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
    fn claude_pack_alias_grid_and_animation_states_survive_import() {
        let source = fixture();
        let mut pixels = vec![0; 9 * 24 * 8 * 26 * 4];
        for row in 0..8 {
            let at = row * 26 * 9 * 24 * 4;
            pixels[at] = (row + 1) as u8 * 20;
            pixels[at + 3] = 255;
        }
        let sheet =
            Pixbuf::from_mut_slice(pixels, Colorspace::Rgb, true, 8, 9 * 24, 8 * 26, 9 * 24 * 4);
        sheet
            .savev(source.0.join("sprite.png"), "png", &[])
            .unwrap();
        fs::write(source.0.join("pet.json"), json!({"name":"Claude fixture","slug":"claude-fixture","spritesheet":"sprite.png","grid":{"cols":9,"rows":8}}).to_string()).unwrap();
        let pet = read_manifest(&source.0.join("pet.json"), "Claude").unwrap();
        assert!(pet.claude_layout);
        let sprite = Sprite::load(&pet, 72).unwrap();
        assert_eq!(sprite.frames.len(), 9);
        assert_eq!(sprite.frames[7][0], sprite.frames[1][0]);
        assert_ne!(sprite.frames[7][0], sprite.frames[0][0]);
        let destination = fixture();
        let imported = import(&source.0, &destination.0).unwrap();
        assert_eq!(imported.columns, 9);
        assert_eq!(imported.rows, 8);
        assert!(imported.claude_layout);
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
