"""Validate a release tag and describe the complete set of tested downloads."""

import argparse
import json
import re
import tomllib
from pathlib import Path
from urllib.parse import quote

from package import ARCHES, ROOT, VERSION, sha


def validate(tag, changelog):
    if tag != f"v{VERSION}" or not re.fullmatch(r"v\d+\.\d+\.\d+", tag):
        raise ValueError(f"Expected tag v{VERSION}")
    sections = re.split(r"(?m)^##[ \t]+([^\n]+)$", changelog)
    pattern = rf"(?:\[v?{re.escape(VERSION)}\]|v?{re.escape(VERSION)})(?:\s+.*)?"
    entries = [
        body for heading, body in zip(sections[1::2], sections[2::2]) if re.fullmatch(pattern, heading)
    ]
    if len(entries) != 1 or not entries[0].strip():
        raise ValueError(f"Expected one non-empty CHANGELOG.md section for {tag}")
    return entries[0].strip("\r\n") + "\n"


def sbom():
    locked = tomllib.loads((ROOT / "Cargo.lock").read_text())["package"]
    refs = {f"{p['name']} {p['version']}": f"pkg:cargo/{p['name']}@{quote(p['version'])}" for p in locked}
    by_name = {p["name"]: refs[f"{p['name']} {p['version']}"] for p in locked}
    components, graph = [], []
    for pkg in locked:
        name, version = pkg["name"], pkg["version"]
        ref = refs[f"{name} {version}"]
        component = {"name": name, "version": version, "bom-ref": ref, "purl": ref}
        if name == "mintop":
            if version != VERSION:
                raise ValueError("Cargo.lock version mismatch")
            root = dict(component, type="application")
        else:
            components.append(
                dict(component, type="library", hashes=[{"alg": "SHA-256", "content": pkg["checksum"]}])
            )
        graph.append(
            {
                "ref": ref,
                "dependsOn": [refs[d] if " " in d else by_name[d] for d in pkg.get("dependencies", [])],
            }
        )
    return {
        "bomFormat": "CycloneDX",
        "specVersion": "1.6",
        "version": 1,
        "metadata": {"component": root},
        "components": components,
        "dependencies": graph,
    }


def prepare(folder):
    name = f"mintop-{VERSION}"
    expected = {"mintop.rb", f"{name}-linux-armv7.tar.gz"}
    for arch in ("x86_64", "aarch64"):
        expected.update(
            [
                f"{name}-linux-{arch}.tar.gz",
                f"{name}-macos-{arch}.tar.gz",
                f"{name}-1-{arch}.pkg.tar.zst",
                f"{name}-1.{arch}.rpm",
                f"mintop_{VERSION}-1_{ARCHES[arch]}.deb",
            ]
        )
    for arch in ("x64", "arm64"):
        expected.update([f"{name}-windows-{arch}.zip", f"{name}-windows-{arch}-setup.exe"])
    difference = expected ^ {p.name for p in folder.iterdir()}
    if difference:
        raise ValueError(f"Missing or unexpected downloads: {sorted(difference)}")
    (folder / "mintop.cdx.json").write_text(json.dumps(sbom(), indent=2) + "\n")
    sums = "".join(f"{sha(path)}  {path.name}\n" for path in sorted(folder.iterdir()))
    (folder / "SHA256SUMS").write_text(sums)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tag")
    parser.add_argument("--assets", type=Path)
    parser.add_argument("--notes-file", type=Path)
    args = parser.parse_args()
    changelog = ROOT / "CHANGELOG.md"
    if not changelog.is_file():
        parser.error("CHANGELOG.md is required for a release")
    notes = validate(args.tag, changelog.read_text(encoding="utf-8"))
    if args.notes_file:
        args.notes_file.write_text(notes, encoding="utf-8")
    if args.assets:
        prepare(args.assets)
