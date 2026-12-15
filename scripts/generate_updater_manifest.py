#!/usr/bin/env python3
"""Build the static Tauri updater manifest from signed release artifacts."""

from __future__ import annotations

import argparse
import json
from pathlib import Path
from urllib.parse import quote


ARTIFACTS = {
    "linux-x86_64": ("lan-mouse-linux-x86_64", "lan-mouse-linux-x86_64.AppImage"),
    "linux-aarch64": ("lan-mouse-linux-arm64", "lan-mouse-linux-aarch64.AppImage"),
    "windows-x86_64": (
        "lan-mouse-windows-x86_64",
        "lan-mouse-windows-x86_64-setup.exe",
    ),
}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repository", required=True, help="GitHub owner/repository")
    parser.add_argument("--tag", required=True, help="GitHub release tag")
    parser.add_argument("--artifact-root", type=Path, default=Path("."))
    parser.add_argument("--config", type=Path, default=Path("tauri.conf.json"))
    parser.add_argument("--output", type=Path, default=Path("latest.json"))
    args = parser.parse_args()

    version = json.loads(args.config.read_text(encoding="utf-8"))["version"]
    if args.tag.startswith("v") and args.tag[1:] != version:
        raise SystemExit(
            f"Release tag {args.tag} does not match tauri.conf.json version {version}"
        )

    platforms = {}
    for target, (artifact_directory, filename) in ARTIFACTS.items():
        artifact = args.artifact_root / artifact_directory / filename
        signature_path = artifact.with_name(f"{artifact.name}.sig")
        if not artifact.is_file() or artifact.stat().st_size == 0:
            raise SystemExit(f"Missing or empty updater artifact: {artifact}")
        if not signature_path.is_file():
            raise SystemExit(f"Missing updater signature: {signature_path}")
        signature = signature_path.read_text(encoding="utf-8").strip()
        if not signature:
            raise SystemExit(f"Empty updater signature: {signature_path}")

        asset_url = (
            "https://github.com/"
            f"{args.repository}/releases/download/{quote(args.tag, safe='')}/"
            f"{quote(filename, safe='')}"
        )
        platforms[target] = {"signature": signature, "url": asset_url}

    manifest = {"version": version, "platforms": platforms}
    args.output.write_text(
        json.dumps(manifest, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )


if __name__ == "__main__":
    main()
