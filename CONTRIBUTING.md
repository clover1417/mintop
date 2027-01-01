# Contributing to mintop

You need [rust](https://rustup.rs/) 1.95 or newer and the normal linker for your system. No GPU, no CUDA toolkit and no administrator rights.

```sh
cargo run --release --locked -- --once
cargo run --release --locked
```

The first command prints one report and exits. If that looks like your machine, everything works.

## Before you send a change

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked -- --include-ignored
```

The tests use pretend device files, so they also cover hardware you don't have, even processors that go offline. The ones marked ignored read your real machine. The test that ends a process only ends one it started itself.

A few tests need root, and as a normal user they say that they were skipped. GitHub runs them with `sudo`, so you don't have to run unfinished code as root on your own computer.

GitHub runs the same checks on x64 and ARM64 for linux, windows and macOS.

## The source

| Path | What it does |
| --- | --- |
| `src/monitor.rs` | Takes one complete reading of the machine |
| `src/machine/` | CPU, RAM, disks, network and processes on each system |
| `src/gpu/` | One reader for each kind of GPU |
| `src/network/` | Network traffic for each process, one file for each system |
| `src/tcp.rs` | The TCP connections on linux, which is all a normal user gets |
| `src/tasks.rs` | Groups processes into apps, sorts and filters them |
| `src/history.rs` | The last minute of readings behind the charts |
| `src/actions.rs` | Ends a process, after checking it is still the same one |
| `src/app.rs` | Pages, keys and what is selected |
| `src/ui/` | Everything drawn on screen, including the leaf. `compact.rs` is the layout for small windows |
| `src/presets.rs` | Every theme and its colors |
| `src/theme.rs` | Keeps text readable and works out the see-through colors |
| `src/probe.rs` | Asks the terminal which colors it has |
| `src/config.rs` | Remembers the theme you picked |
| `src/btop.rs` | Reads btop's theme files |

To add a theme, copy a block in `src/presets.rs`, give it a name and change the colors. Let one color lead and keep the rest quiet, because a theme with a different color in every column looks like all the others. The tests check that everything stays readable on it.

## The recordings

Both recordings in the README come from [tools/demo.py](tools/demo.py). It opens the real mintop in a hidden kitty window and presses the keys itself, so when the screen changes you run it again:

```sh
python3 tools/demo.py target/release/mintop
python3 tools/demo.py target/release/mintop --recording themes
```

The wallpaper in the second one is `wall2.png` from [hyprland](https://github.com/hyprwm/Hyprland), copyright vaxerski, under its [BSD 3-Clause license](https://github.com/hyprwm/Hyprland/blob/main/LICENSE). `--wallpaper` takes another picture.

## Three rules worth knowing first

1. **Never invent a number.** If a reading fails, pass on that it failed. The screen shows a dash.
2. **Never trust a PID on its own.** The system hands them out again. Check the owner, start time and executable before touching a process.
3. **Watching must stay cheap.** On linux, GPU use and TCP traffic come from the same walk through a process's open files. Look for a reading that already happens before adding another one.

## Testing on virtual machines

[tests/guest.py](tests/guest.py) starts debian 12 in QEMU and uses mintop through its terminal like a person would. It runs as an unprivileged user and only ends a `sleep` process made for the test. With `--checks` and a test binary it also runs the tests that need root, inside the machine.

You need python 3 with `pexpect` and `pyte`, QEMU with virtio GPU support, and the [debian 12 nocloud image](https://cloud.debian.org/images/cloud/bookworm/latest/) for the same processor type as your build.

```sh
cargo build --release --locked
python3 tests/guest.py dual target/release/mintop debian-12-nocloud-amd64.qcow2
```

| Profile | Machine |
| --- | --- |
| `single` | One CPU, no GPU, no network card |
| `dual` | Two processor packages, four CPUs, two GPUs |
| `many` | Four packages, sixteen CPUs, one GPU |
| `arm64` | Two ARM CPUs and one GPU. Also needs the ARM firmware files through `--efi` and `--vars` |

`dual` and `many` also switch a CPU off while mintop is running. Add `--frames` to print every screen.

A virtual GPU can't stand in for a real sensor. If your change touches AMD, nvidia, intel, jetson or apple readings, say which hardware you tried it on.

## How a release is made

Raise the version in `Cargo.toml`, build once so `Cargo.lock` follows, and write what changed under the same number in [CHANGELOG.md](CHANGELOG.md). Then tag that commit, for example `v0.2.0`. The tag starts [the release workflow](.github/workflows/release.yml), which runs all the tests again and leaves a draft release with the files it tested. From there [sweethome](https://github.com/clover1417/sweethome/blob/main/RELEASING.md) signs them and brings them to the package managers.
