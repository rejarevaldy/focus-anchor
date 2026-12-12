//! Discovery of Codex pet packages (`~/.codex/pets/<id>/pet.json` + spritesheet).
//! The web UI slices the atlas; this module only finds packages and their sheets.

use std::path::{Path, PathBuf};

use serde::Serialize;

/// Codex atlas: v1 = 8x9 cells (1536x1872), v2 = 8x11 cells (1536x2288).
pub const ATLAS_COLS: u32 = 8;
pub const ATLAS_ROWS_V1: u32 = 9;
pub const ATLAS_ROWS_V2: u32 = 11;

pub const STATES: [&str; 9] =
    ["idle", "running-right", "running-left", "waving", "jumping", "failed", "waiting", "running", "review"];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PetPackage {
    pub id: String,
    pub display_name: String,
    pub description: String,
    pub spritesheet_path: PathBuf,
    pub sprite_version: u32,
}

pub fn discover_pets(base: Option<&Path>) -> Vec<PetPackage> {
    let base = base.map(Path::to_path_buf).unwrap_or_else(crate::paths::pets_dir);
    let Ok(entries) = std::fs::read_dir(&base) else { return Vec::new() };
    let mut dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    dirs.sort();
    let mut found = Vec::new();
    for dir in dirs {
        let Ok(raw) = std::fs::read_to_string(dir.join("pet.json")) else { continue };
        let Ok(meta) = serde_json::from_str::<serde_json::Value>(&raw) else { continue };
        let get = |k: &str| meta.get(k).and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(String::from);
        let dir_name = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let sheet = dir.join(get("spritesheetPath").unwrap_or_else(|| "spritesheet.webp".into()));
        if !sheet.is_file() {
            continue;
        }
        let version = meta
            .get("spriteVersionNumber")
            .and_then(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok())))
            .unwrap_or(1) as u32;
        found.push(PetPackage {
            id: get("id").unwrap_or_else(|| dir_name.clone()),
            display_name: get("displayName").unwrap_or(dir_name),
            description: get("description").unwrap_or_default(),
            spritesheet_path: sheet,
            sprite_version: version,
        });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_packages_with_a_spritesheet_only() {
        let dir = tempfile::tempdir().unwrap();
        let good = dir.path().join("blob");
        std::fs::create_dir_all(&good).unwrap();
        std::fs::write(good.join("pet.json"), r#"{"id":"blob","displayName":"Blob","spriteVersionNumber":2}"#).unwrap();
        std::fs::write(good.join("spritesheet.webp"), b"x").unwrap();
        let broken = dir.path().join("nosheet");
        std::fs::create_dir_all(&broken).unwrap();
        std::fs::write(broken.join("pet.json"), "{}").unwrap();

        let pets = discover_pets(Some(dir.path()));
        assert_eq!(pets.len(), 1);
        assert_eq!(pets[0].display_name, "Blob");
        assert_eq!(pets[0].sprite_version, 2);
    }
}
