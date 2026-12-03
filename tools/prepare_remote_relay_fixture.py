#!/usr/bin/env python3
"""Copy the pinned relay to ignored target/ so npm never writes the official snapshot."""
from pathlib import Path
import shutil

root = Path(__file__).resolve().parents[1]
source = root / "official-electron/private-relay"
target = root / "target/remote-relay-fixture"
target.mkdir(parents=True, exist_ok=True)
for name in ("package.json", "package-lock.json", "tsconfig.json"):
    shutil.copyfile(source / name, target / name)
shutil.copytree(source / "src", target / "src", dirs_exist_ok=True)
print(target)
