"""GUI-free discovery of Codex pet packages (~/.codex/pets/<id>/pet.json + spritesheet)."""

from __future__ import annotations

import json
from dataclasses import dataclass
from pathlib import Path
from typing import Optional

from .paths import pets_dir

# Codex atlas row map: v1 = 8x9 (1536x1872), v2 = 8x11 (1536x2288)
ATLAS_COLS = 8
ATLAS_ROWS_V1 = 9
ATLAS_ROWS_V2 = 11

STATE_TO_ROW: dict[str, int] = {
    "idle": 0,
    "running-right": 1,
    "running-left": 2,
    "waving": 3,
    "jumping": 4,
    "failed": 5,
    "waiting": 6,
    "running": 7,
    "review": 8,
}


@dataclass(frozen=True)
class PetPackage:
    id: str
    display_name: str
    description: str
    spritesheet_path: Path
    sprite_version: int = 2


def default_pets_dir() -> Path:
    return pets_dir()


def discover_pets(base_dir: Optional[Path] = None) -> list[PetPackage]:
    base = base_dir or default_pets_dir()
    if not base.is_dir():
        return []
    found: list[PetPackage] = []
    for child in sorted(base.iterdir()):
        manifest = child / "pet.json"
        if not child.is_dir() or not manifest.is_file():
            continue
        try:
            meta = json.loads(manifest.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            continue
        sprite_path = child / (meta.get("spritesheetPath") or "spritesheet.webp")
        if not sprite_path.is_file():
            continue
        try:
            version = int(meta.get("spriteVersionNumber") or 1)
        except (TypeError, ValueError):
            version = 1
        found.append(
            PetPackage(
                id=str(meta.get("id") or child.name),
                display_name=str(meta.get("displayName") or child.name),
                description=str(meta.get("description") or ""),
                spritesheet_path=sprite_path,
                sprite_version=version,
            )
        )
    return found
