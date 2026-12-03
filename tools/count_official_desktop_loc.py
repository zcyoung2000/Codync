#!/usr/bin/env python3
"""Count tracked Codync Electron desktop source files by migration category.

Usage from the Codync migration workspace:
    python3 tools/count_official_desktop_loc.py official-electron

Counts tracked files below apps/desktop only. It does not include the Rust Host,
node_modules, vendor/generated output, lockfiles, or untracked files.
"""
from __future__ import annotations

import collections
import subprocess
import sys
from pathlib import Path, PurePosixPath

EXCLUDED_PARTS = {
    "node_modules", "vendor", "target", "dist", "out", "coverage",
    ".turbo", "generated", "__generated__",
}
LOCK_NAMES = {"package-lock.json", "pnpm-lock.yaml", "yarn.lock", "cargo.lock"}
ASSET_EXTENSIONS = {
    ".svg", ".png", ".jpg", ".jpeg", ".webp", ".gif", ".ico", ".icns",
    ".woff", ".woff2", ".ttf", ".otf", ".mp4", ".mov", ".wav", ".mp3", ".pdf",
}
STYLE_EXTENSIONS = {".css", ".scss", ".less"}


def category(path: PurePosixPath) -> str:
    name = path.name.lower()
    parts = path.parts
    suffix = path.suffix.lower()
    if suffix in ASSET_EXTENSIONS:
        return "Vector/resource assets"
    if suffix in STYLE_EXTENSIONS:
        return "Styles"
    if parts[0] == "e2e" or ".test." in name or ".spec." in name:
        return "Tests and E2E support"
    if parts[0] == "src" and len(parts) > 1 and parts[1] in {"main", "preload"}:
        return "Electron main and preload"
    if parts[0] == "native":
        return "Native helper source"
    if parts[0] == "src" and len(parts) > 1 and parts[1] == "shared":
        return "Shared IPC/API contracts and domain"
    if parts[:3] == ("src", "renderer", "client"):
        return "Host API client"
    if parts[0] == "src" and len(parts) > 1 and parts[1] == "renderer":
        return "React renderer (UI, stores, libraries)"
    if parts[0] == "tools":
        return "Build/tool scripts"
    return "Build configuration and other text"


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    repo = Path(sys.argv[1]).resolve()
    tracked = subprocess.check_output(
        ["git", "-C", str(repo), "ls-files", "-z", "--", "apps/desktop"]
    ).decode("utf-8").split("\0")
    rows: dict[str, collections.Counter[str]] = collections.defaultdict(collections.Counter)
    binary_assets: collections.Counter[str] = collections.Counter()
    binary_bytes: collections.Counter[str] = collections.Counter()
    excluded = 0

    for filename in filter(None, tracked):
        full_path = repo / filename
        rel = PurePosixPath(filename).relative_to("apps/desktop")
        if any(part in EXCLUDED_PARTS for part in rel.parts) or rel.name.lower() in LOCK_NAMES or rel.name.endswith(".map"):
            excluded += 1
            continue
        try:
            data = full_path.read_bytes()
        except OSError as error:
            print(f"skip unreadable {filename}: {error}", file=sys.stderr)
            excluded += 1
            continue
        if b"\0" in data:
            ext = rel.suffix.lower() or "<no extension>"
            binary_assets[ext] += 1
            binary_bytes[ext] += len(data)
            continue
        try:
            content = data.decode("utf-8")
        except UnicodeDecodeError:
            ext = rel.suffix.lower() or "<no extension>"
            binary_assets[ext] += 1
            binary_bytes[ext] += len(data)
            continue

        lines = content.splitlines()
        row = rows[category(rel)]
        row["files"] += 1
        row["bytes"] += len(data)
        row["physical"] += len(lines)
        row["nonblank"] += sum(bool(line.strip()) for line in lines)

    print(f"Official repository: {repo}")
    print(f"Tracked apps/desktop files: {len(list(filter(None, tracked)))}; excluded lock/generated paths: {excluded}")
    print("Category | text files | physical lines | nonblank lines")
    totals: collections.Counter[str] = collections.Counter()
    for label, row in rows.items():
        print(f"{label} | {row['files']} | {row['physical']} | {row['nonblank']}")
        totals.update(row)
    print(f"TEXT TOTAL | {totals['files']} | {totals['physical']} | {totals['nonblank']}")
    print("Binary assets | files | bytes")
    for ext, count in binary_assets.items():
        print(f"{ext} | {count} | {binary_bytes[ext]}")
    print(f"BINARY TOTAL | {sum(binary_assets.values())} | {sum(binary_bytes.values())}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
