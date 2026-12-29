# Contributing to mintop

You need [Rust](https://rustup.rs/) 1.95 or newer and the normal linker for your system. No GPU, no CUDA toolkit and no administrator rights.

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

The tests use pretend device files, so they cover hardware you don't have: GPUs, processors that go offline, shared memory and grouped processes. The ones marked ignored read your real machine. The test that ends a process only ends one it started itself.

GitHub runs the same checks on x64 and ARM64 for Linux, Windows and macOS.

## Where things live

| Path | What it does |
| --- | --- |
| `src/monitor.rs` | Takes one complete reading of the machine |
| `src/machine/` | CPU, RAM, disks, network and processes on each system |
| `src/gpu/` | One reader for each kind of GPU |
| `src/tcp.rs` | TCP traffic for each process on Linux |
| `src/tasks.rs` | Groups processes into apps, sorts and filters them |
| `src/history.rs` | The last minute of readings behind the charts |
| `src/actions.rs` | Ends a process, after checking it is still the same one |
| `src/app.rs` | Pages, keys and what is selected |
| `src/ui/` | Everything drawn on screen, including the leaf |

## Three rules worth knowing first

1. **Never invent a number.** If a reading fails, pass on that it failed. The screen shows a dash.
2. **Never trust a PID on its own.** The system hands them out again. Check the owner, start time and executable before touching a process.
3. **Watching must stay cheap.** On Linux, GPU use and TCP traffic come from the same walk through a process's open files. Look for a reading that already happens before adding another one.

## Whole machines, without owning them

[tests/guest.py](tests/guest.py) starts Debian 12 in QEMU and uses mintop through its terminal like a person would. It runs as an unprivileged user and only ends a `sleep` process made for the test.

You need Python 3 with `pexpect` and `pyte`, QEMU with Virtio GPU support, and the [Debian 12 nocloud image](https://cloud.debian.org/images/cloud/bookworm/latest/) for the same processor type as your build.

```sh
cargo build --release --locked
python3 tests/guest.py dual target/release/mintop debian-12-nocloud-amd64.qcow2
```

| Profile | The machine it pretends to be |
| --- | --- |
| `single` | One CPU, no GPU, no network card |
| `dual` | Two processor packages, four CPUs, two GPUs |
| `many` | Four packages, sixteen CPUs, one GPU |
| `arm64` | Two ARM CPUs and one GPU. Also needs the ARM firmware files through `--efi` and `--vars` |

`dual` and `many` also switch a CPU off while mintop is running. Add `--frames` to print every screen.

A virtual GPU can't stand in for a real sensor. If your change touches AMD, NVIDIA, Intel, Jetson or Apple readings, say which hardware you tried it on.
