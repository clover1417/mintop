"""Build a locked release, or check a finished executable before packaging."""

import argparse
import os
import re
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TARGET = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target"))
CARGO = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))


def prefixes():
    for path, name in [(Path.home(), "user"), (ROOT, "mintop"), (CARGO, "cargo"), (TARGET, "build")]:
        for base in {path.absolute(), path.resolve()}:
            for spelling in {str(base), base.as_posix()}:
                yield spelling, name


def check(binary):
    data = binary.read_bytes().lower()
    # Also catch binaries copied from a different machine or a temporary checkout.
    suspect = [s for s, _ in prefixes()] + [
        "/home/",
        "/users/",
        "/root/",
        "/tmp/",
        "/var/tmp/",
        "/var/folders/",
        "/github/workspace/",
        "/__w/",
        ":/users/",
        ":/a/",
        "/.cargo/registry/",
    ]
    for encoding in ("utf-8", "utf-16le"):
        normalized = data.replace("\\".encode(encoding), "/".encode(encoding))
        for prefix in suspect:
            if prefix.lower().replace("\\", "/").encode(encoding) in normalized:
                raise SystemExit(f"{binary.name}: private home or build path detected")
    print(f"{binary.name}: path check passed")


def build(target):
    # rustc applies the last matching prefix, so nested checkouts must come last.
    flags = [
        f"--remap-path-prefix={path}=/src/{name}"
        for path, name in sorted(prefixes(), key=lambda pair: (len(pair[0]), pair[0]))
    ]
    if "windows-msvc" in target:
        flags.append("-Ctarget-feature=+crt-static")
    env = dict(os.environ, CARGO_ENCODED_RUSTFLAGS="\x1f".join(flags))
    subprocess.run(
        ["cargo", "build", "--locked", "--release", "--target", target], env=env, cwd=ROOT, check=True
    )
    binary = TARGET / target / "release" / ("mintop.exe" if "windows" in target else "mintop")
    check(binary)
    print(binary)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--check", type=Path, nargs="+")
    group.add_argument("--target", help="Rust target triple (default: host)")
    args = parser.parse_args()
    if args.check:
        for path in args.check:
            check(path)
    else:
        host = subprocess.check_output(["rustc", "-vV"], text=True)
        build(args.target or re.search(r"^host: (.+)$", host, re.MULTILINE)[1])
