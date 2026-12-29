#!/usr/bin/env bash
set -euo pipefail
export HOMEBREW_NO_AUTO_UPDATE=1
tap=mintop/local
brew tap-new "$tap" --no-git
formula_dir="$(brew --repository "$tap")/Formula"
mkdir -p "$formula_dir"
cp packages/mintop.rb "$formula_dir/mintop.rb"
if brew command trust >/dev/null 2>&1; then brew trust --formula "$tap/mintop"; fi
# Seed the cache so Homebrew verifies the final URL's SHA before the draft exists.
cache=$(brew --cache "$tap/mintop")
mkdir -p "$(dirname "$cache")"
cp packages/*-macos-"$(uname -m | sed 's/arm64/aarch64/')".tar.gz "$cache"
brew install --formula "$tap/mintop"
brew test "$tap/mintop"
test -s "$(brew --prefix mintop)/share/doc/mintop/THIRD-PARTY.txt"
python3 tests/terminal.py mintop
brew uninstall "$tap/mintop"
if command -v mintop; then exit 1; fi
brew untap "$tap"
