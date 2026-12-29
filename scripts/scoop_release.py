"""Prepare the fork's Cargo version and Scoop bucket using only the standard library."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import tomllib

HOME = "https://github.com/eliasblume/fastsh"
ASSETS = {"64bit": "fastsh-windows-x86_64.exe", "arm64": "fastsh-windows-arm64.exe"}


def prepare(bump):
    """Apply the same version change on the build and publishing runners."""
    cargo = Path("Cargo.toml")
    current = tomllib.loads(cargo.read_text(encoding="utf-8"))["package"]["version"]
    if not re.fullmatch(r"\d+\.\d+\.\d+", current):
        raise ValueError(f"Expected a stable version, found {current}")
    parts = list(map(int, current.split(".")))
    if bump in ("major", "minor", "patch"):
        i = ("major", "minor", "patch").index(bump)
        parts[i] += 1
        parts[i + 1:] = [0] * (2 - i)
    version = ".".join(map(str, parts))
    for file in (cargo, Path("Cargo.lock")):
        data = file.read_bytes()
        pattern = rb'(name = "fastsh"\r?\nversion = ")' + re.escape(current.encode()) + rb'"'
        data, count = re.subn(pattern, lambda m: m[1] + version.encode() + b'"', data)
        if count != 1:
            raise ValueError(f"Expected one fastsh {current} package in {file}")
        if current != version:
            file.write_bytes(data)
    return version


def manifest(version, dist, output):
    expected = {}
    for line in (dist / "SHA256SUMS.txt").read_text(encoding="utf-8").splitlines():
        digest, name = line.split()
        if name in expected or name not in ASSETS.values():
            raise ValueError(f"Unexpected or duplicate entry: {name}")
        expected[name] = digest
    architectures = {}
    for arch, name in ASSETS.items():
        data = (dist / name).read_bytes()
        digest = hashlib.sha256(data).hexdigest()
        if not data or digest != expected.get(name):
            raise ValueError(f"Missing or incorrect SHA-256 for {name}")
        architectures[arch] = {
            "url": f"{HOME}/releases/download/v{version}/{name}",
            "hash": digest,
            "bin": [[name, "fastsh"]],
            "shortcuts": [[name, "fastsh"]],
        }
    bucket = {
        "version": version,
        "description": "Windows shell and MCP server with configurable output and metrics.",
        "homepage": HOME,
        "license": "MIT",
        "architecture": architectures,
    }
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(bucket, indent=2) + "\n", encoding="utf-8", newline="\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("bump", choices=["dry-run", "current", "patch", "minor", "major"])
    parser.add_argument("--manifest", action="store_true", help="Also verify dist/ and write the bucket")
    args = parser.parse_args()
    version = prepare(args.bump)
    if args.manifest:
        manifest(version, Path("dist"), Path("bucket/fastsh.json"))
    print(version)
