"""Validate version and bundle inputs before publishing any artifacts."""
import json
import re
from pathlib import Path


def read(path):
    return Path(path).read_text(encoding="utf-8")


package = json.loads(read("package.json"))
config = json.loads(read("src-tauri/tauri.conf.json"))
version = package["version"]
if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version):
    raise SystemExit(f"Invalid version: {version}")
if config["identifier"] != "com.kotozumi.app" or config["version"] != version:
    raise SystemExit("Check Tauri identifier and version in src-tauri/tauri.conf.json")
for name in ("Cargo.toml", "Cargo.lock"):
    match = re.search(r'^name = "kotozumi"\nversion = "([^"]+)"', read("src-tauri/" + name), re.M)
    if not match or match[1] != version:
        raise SystemExit(f"Version mismatch in src-tauri/{name}")
if f"pkgver={version}" not in read("packaging/arch/PKGBUILD").splitlines():
    raise SystemExit("Version mismatch in packaging/arch/PKGBUILD")
for icon in config["bundle"]["icon"]:
    if not (Path("src-tauri") / icon).is_file():
        raise SystemExit(f"Missing bundle icon: {icon}")
print(version)
