#!/usr/bin/env bash
# Run only inside a disposable distribution container.
set -euo pipefail
cd /packages
notices=/usr/share/licenses/mintop/THIRD-PARTY.txt
if command -v apt-get >/dev/null; then
    apt-get update -qq
    apt-get install -y --no-install-recommends python3 ./*.deb
    notices=/usr/share/doc/mintop/copyright
    remove=(apt-get purge -y mintop)
elif command -v dnf >/dev/null; then
    dnf install -y python3 tar gzip ./*.rpm
    remove=(dnf remove -y mintop)
elif command -v zypper >/dev/null; then
    zypper -n install --no-recommends python3 tar gzip
    zypper -n --no-gpg-checks install --no-recommends ./*.rpm
    remove=(zypper -n remove mintop)
else
    # Containers often block pacman's download sandbox.
    sed -i '/^\[options\]/a DisableSandbox' /etc/pacman.conf
    pacman -Syu --noconfirm --needed python
    pacman -U --noconfirm ./*.pkg.tar.zst
    remove=(pacman -R --noconfirm mintop)
fi

tar -xzf ./*.tar.gz -C /tmp
# Fedora and Arch have /usr/sbin as a link to /usr/bin.
test "$(readlink -f "$(command -v mintop)")" = /usr/bin/mintop
python3 - "$notices" <<'PY'
import sys
from pathlib import Path
for name, installed in [("mintop", "/usr/bin/mintop"), ("THIRD-PARTY.txt", sys.argv[1])]:
    if Path(installed).read_bytes() != (Path("/tmp") / name).read_bytes():
        raise SystemExit(f"Installed {name} differs from the portable package")
PY
python3 /tests/terminal.py mintop
"${remove[@]}"
test ! -e /usr/bin/mintop
test ! -e "$notices"
