"""Package one finished release binary, or make the tap formula from both Mac archives."""

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import tarfile
import tempfile
import time
import tomllib
import zipfile
from functools import cache
from pathlib import Path

from build import CARGO, ROOT, check

META = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]
VERSION = META["version"]
DESC = META["description"]
NOTICES = "THIRD-PARTY.txt"
ARCHES = {"x86_64": "amd64", "aarch64": "arm64", "armv7": "armhf"}
SYSTEMS = {"unknown-linux-gnu": "linux", "pc-windows-msvc": "windows", "apple-darwin": "macos"}


def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def inspect(data, system, arch):
    if system == "linux":
        machine = {"x86_64": 62, "aarch64": 183, "armv7": 40}[arch]
        ident = b"\x7fELF" + bytes([1 if arch == "armv7" else 2, 1])
        valid = data.startswith(ident) and int.from_bytes(data[18:20], "little") == machine
        if arch == "armv7":
            valid = valid and bool(int.from_bytes(data[36:40], "little") & 0x400)
    elif system == "windows":
        offset = int.from_bytes(data[60:64], "little")
        machine = {"x86_64": 0x8664, "aarch64": 0xAA64}[arch]
        valid = data.startswith(b"MZ") and data[offset : offset + 6] == b"PE\0\0" + machine.to_bytes(
            2, "little"
        )
    else:
        machine = {"x86_64": 0x01000007, "aarch64": 0x0100000C}[arch]
        valid = data[:8] == b"\xcf\xfa\xed\xfe" + machine.to_bytes(4, "little")
    if not valid:
        raise ValueError(f"Expected a {system} {arch} executable")


@cache
def objc_notice():
    # objc2's crates ship without a license file. This is the commit that added the text to its repository.
    commit = "ee9a7ada2131f5944b8750428e265c15632f2a19"
    url = f"https://raw.githubusercontent.com/madsmtm/objc2/{commit}/LICENSE-MIT.txt"
    body = subprocess.check_output(["curl", "-fsSL", "--retry", "3", url])
    if b"Permission is hereby granted" not in body:
        raise ValueError("Unexpected objc2 license response")
    return url.encode() + b"\n\n" + body


def notices(target, destination):
    lock = tomllib.loads((ROOT / "Cargo.lock").read_text())
    digests = {(p["name"], p["version"]): p["checksum"] for p in lock["package"] if "checksum" in p}
    metadata = json.loads(
        subprocess.check_output(
            [
                "cargo",
                "metadata",
                "--locked",
                "--format-version",
                "1",
                "--filter-platform",
                target,
            ],
            cwd=ROOT,
        )
    )
    count = 0
    with destination.open("wb") as out:
        out.write(f"mintop {VERSION}\n\n".encode() + (ROOT / "LICENSE").read_bytes())
        for pkg in metadata["packages"]:
            if pkg["id"] == metadata["resolve"]["root"]:
                continue
            name, version = pkg["name"], pkg["version"]
            base = f"{name}-{version}"
            registry = Path(pkg["manifest_path"]).parent.parent.name
            crate = CARGO / "registry/cache" / registry / f"{base}.crate"
            if sha(crate) != digests[name, version]:
                raise ValueError(f"Cargo.lock checksum mismatch for {base}")
            with tarfile.open(crate) as archive:
                files = [
                    p
                    for p in archive
                    if p.isfile()
                    and re.fullmatch(
                        re.escape(base) + r"/(?:unlicen[cs]e|licen[cs]e|copying|copyright|notice)[^/]*",
                        p.name,
                        re.IGNORECASE,
                    )
                ]
                out.write(f"\n{name} {version} ({pkg['license']})\n".encode())
                if not files:
                    if pkg["repository"] != "https://github.com/madsmtm/objc2" or "MIT" not in pkg["license"]:
                        raise ValueError(f"No license text in {base}. Check the upstream package.")
                    out.write(objc_notice() + b"\n")
                for item in files:
                    out.write(f"\n{item.name}\n\n".encode())
                    out.write(archive.extractfile(item).read() + b"\n")
            count += 1
    print(f"{count} locked crates with notices for {target}")


def linux(work, out, arch, binary, notice):
    # Container images drop everything else under /usr/share/doc, so each format gets the place its distros keep.
    debian, stage = work / "deb", work / "rpm"
    for root, place in [(debian, "doc/mintop/copyright"), (stage, f"licenses/mintop/{NOTICES}")]:
        exe, doc = root / "usr/bin/mintop", root / "usr/share" / place
        for src, dest in [(binary, exe), (notice, doc)]:
            dest.parent.mkdir(parents=True)
            shutil.copy(src, dest)
        exe.chmod(0o755)
    glibc = max(
        re.findall(rb"GLIBC_(\d+\.\d+)", exe.read_bytes()), key=lambda v: tuple(map(int, v.split(b".")))
    ).decode()
    config = work / "CPackConfig.cmake"
    config.write_text(f"""
set(CPACK_PACKAGE_NAME mintop)
set(CPACK_PACKAGE_FILE_NAME "mintop-{VERSION}-{arch}")
set(CPACK_PACKAGE_VERSION "{VERSION}")
set(CPACK_PACKAGE_VENDOR mintop)
set(CPACK_PACKAGE_CONTACT "mintop <205713029+clover1417@users.noreply.github.com>")
set(CPACK_PACKAGE_DESCRIPTION_SUMMARY "{DESC}")
set(CPACK_PACKAGE_DESCRIPTION "{DESC}")
set(CPACK_RPM_PACKAGE_DESCRIPTION "{DESC}")
set(CPACK_INSTALLED_DIRECTORIES "{work}/$ENV{{STAGE}};/")
set(CPACK_PACKAGING_INSTALL_PREFIX "/")
set(CPACK_DEBIAN_PACKAGE_ARCHITECTURE {ARCHES[arch]})
set(CPACK_DEBIAN_PACKAGE_SECTION utils)
set(CPACK_DEBIAN_PACKAGE_DEPENDS "libc6 (>= {glibc}), libgcc-s1")
set(CPACK_DEBIAN_PACKAGE_RELEASE 1)
set(CPACK_DEBIAN_FILE_NAME DEB-DEFAULT)
set(CPACK_RPM_PACKAGE_ARCHITECTURE {arch})
set(CPACK_RPM_FILE_NAME RPM-DEFAULT)
set(CPACK_RPM_PACKAGE_GROUP "System/Monitoring")
set(CPACK_RPM_EXCLUDE_FROM_AUTO_FILELIST_ADDITION "/usr/share/licenses")
set(CPACK_RPM_CHANGELOG_FILE "/dev/null")
set(CPACK_RPM_SPEC_INSTALL_POST "/bin/true")
set(CPACK_RPM_SPEC_MORE_DEFINE "%global _buildhost mintop\\n%global _build_id_links none\\n%global _rpmformat 4")
""")
    for kind in ["deb", "rpm"]:
        subprocess.run(["cpack", "-G", kind.upper()], cwd=work, env=os.environ | {"STAGE": kind}, check=True)
        (package,) = work.glob(f"*.{kind}")
        shutil.move(package, out / package.name)

    (stage / ".PKGINFO").write_text(f"""pkgname = mintop
pkgbase = mintop
pkgver = {VERSION}-1
pkgdesc = {DESC}
builddate = {int(time.time())}
packager = mintop maintainers
size = {exe.stat().st_size + doc.stat().st_size}
arch = {arch}
depend = glibc>={glibc}
depend = gcc-libs
""")
    files = ["--uid", "0", "--gid", "0", "--uname", "root", "--gname", "root", ".PKGINFO", "usr"]
    subprocess.run(
        [
            "bsdtar",
            "-czf",
            ".MTREE",
            "--format=mtree",
            "--options=!all,use-set,type,uid,gid,mode,time,size,sha256",
            *files,
        ],
        cwd=stage,
        check=True,
    )
    pkg = out / f"mintop-{VERSION}-1-{arch}.pkg.tar.zst"
    subprocess.run(["bsdtar", "--zstd", "-cf", pkg, *files, ".MTREE"], cwd=stage, check=True)


def windows(work, out, arch, binary, notice):
    cpu = "arm64" if arch == "aarch64" else "x64"
    stem = f"mintop-{VERSION}-windows-{cpu}"
    with zipfile.ZipFile(out / f"{stem}.zip", "w", zipfile.ZIP_DEFLATED) as archive:
        archive.write(binary, "mintop.exe")
        archive.write(notice, NOTICES)
    shutil.copyfile(binary, work / "mintop.exe")
    compiler = shutil.which("iscc") or Path(os.environ["ProgramFiles(x86)"]) / "Inno Setup 6/ISCC.exe"
    subprocess.run(
        [
            compiler,
            "/Qp",
            f"/DVersion={VERSION}",
            f"/DArch={'arm64' if cpu == 'arm64' else 'x64compatible'}",
            f"/O{out}",
            f"/F{stem}-setup",
            f"/DSource={work}",
            ROOT / "tools/mintop.iss",
        ],
        check=True,
    )


def package(target, binary, out):
    arch, triple = target.split("-", 1)
    if target == "armv7-unknown-linux-gnueabihf":
        system = "linux"
    elif arch in {"x86_64", "aarch64"} and triple in SYSTEMS:
        system = SYSTEMS[triple]
    else:
        raise ValueError(f"Unsupported Rust target: {target}")
    check(binary)
    inspect(binary.read_bytes(), system, arch)
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out) as folder:
        work = Path(folder)
        notice = work / NOTICES
        notices(target, notice)
        if system == "windows":
            windows(work, out, arch, binary, notice)
            return
        path = out / f"mintop-{VERSION}-{system}-{arch}.tar.gz"
        with tarfile.open(path, "w:gz", format=tarfile.USTAR_FORMAT) as archive:
            for src, name, mode in [(binary, "mintop", 0o755), (notice, NOTICES, 0o644)]:
                info = tarfile.TarInfo(name)
                info.mode, info.size = mode, src.stat().st_size
                with src.open("rb") as f:
                    archive.addfile(info, f)
        if system == "linux" and arch != "armv7":
            linux(work, out, arch, binary, notice)


def formula(out):
    repo = os.environ["GITHUB_REPOSITORY"]
    if not re.fullmatch(r"[\w.-]+/[\w.-]+", repo):
        raise ValueError("Invalid GitHub repository name")
    site = f"https://github.com/{repo}"
    source = f"""class Mintop < Formula
  desc "{DESC}"
  homepage "{site}"
  version "{VERSION}"
  depends_on :macos
"""
    for arch, label in [("aarch64", "arm"), ("x86_64", "intel")]:
        path = out / f"mintop-{VERSION}-macos-{arch}.tar.gz"
        with tarfile.open(path) as archive:
            if sorted(archive.getnames()) != sorted(["mintop", NOTICES]):
                raise ValueError(f"Unexpected contents of {path}")
            inspect(archive.extractfile("mintop").read(), "macos", arch)
        source += f"""
  on_{label} do
    url "{site}/releases/download/v{VERSION}/{path.name}"
    sha256 "{sha(path)}"
  end
"""
    source += f"""
  def install
    bin.install "mintop"
    doc.install "{NOTICES}"
  end

  test do
    assert_equal "mintop {VERSION}", shell_output("#{{bin}}/mintop --version").strip
  end
end
"""
    (out / "mintop.rb").write_text(source)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", help="Rust target triple, or formula")
    parser.add_argument("binary", nargs="?", type=Path)
    parser.add_argument("--out", type=Path, default=ROOT / "target/packages")
    args = parser.parse_args()
    if args.target == "formula":
        formula(args.out)
    elif args.binary:
        package(args.target, args.binary.resolve(), args.out.resolve())
    else:
        parser.error("Pass a finished binary after the Rust target triple")
