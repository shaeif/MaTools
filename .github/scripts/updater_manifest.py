"""Writes latest.json, the file installed copies of MaTools read once a day
to find a newer version (Tauri's updater format).

    python3 updater_manifest.py --repo shaeif/MaTools --tag v0.2.0 DIST > latest.json

DIST holds each architecture's setup program and its signature, as the
release workflow's build jobs leave them: MaTools_<version>_<arch>-setup.exe
and MaTools_<version>_<arch>-setup.exe.sig (arch x64 or arm64).
"""

import argparse
import json
import pathlib
import re
import sys
from datetime import datetime, timezone

# Tauri's platform names for the setup programs' architectures.
PLATFORMS = {"x64": "windows-x86_64", "arm64": "windows-aarch64"}


def manifest(dist: pathlib.Path, repo: str, tag: str, notes: str, now: datetime) -> dict:
    version = tag.removeprefix("v")
    platforms = {}
    for setup in sorted(dist.glob("*-setup.exe")):
        match = re.fullmatch(r"MaTools_(.+)_(x64|arm64)-setup\.exe", setup.name)
        if not match:
            raise SystemExit(f"unexpected setup program name: {setup.name}")
        if match.group(1) != version:
            raise SystemExit(f"{setup.name} is not version {version}")
        signature = setup.with_name(setup.name + ".sig")
        if not signature.exists():
            raise SystemExit(f"{setup.name} has no signature ({signature.name})")
        platforms[PLATFORMS[match.group(2)]] = {
            "signature": signature.read_text(encoding="utf-8").strip(),
            "url": f"https://github.com/{repo}/releases/download/{tag}/{setup.name}",
        }
    if not platforms:
        raise SystemExit(f"no setup programs in {dist}")
    return {
        "version": version,
        "notes": notes,
        "pub_date": now.strftime("%Y-%m-%dT%H:%M:%SZ"),
        "platforms": platforms,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--repo", required=True, help="owner/name on GitHub")
    parser.add_argument("--tag", required=True, help="the release's tag, e.g. v0.2.0")
    parser.add_argument("--notes", default="", help="shown with the update")
    parser.add_argument("dist", type=pathlib.Path)
    args = parser.parse_args()
    result = manifest(args.dist, args.repo, args.tag, args.notes, datetime.now(timezone.utc))
    json.dump(result, sys.stdout, indent=2)
    sys.stdout.write("\n")


if __name__ == "__main__":
    main()
