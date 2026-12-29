# mintop

You have 4 GB of video memory. Something ate 3.9 of it. Your system monitor would love to show you a beautiful graph of your CPU.

mintop shows you the app that did it, on which card, and lets you ask it to leave.

![Sort by GPU memory, open Rayforge, switch between two GPUs, then ask it to exit and watch two gigabytes come back](docs/demo.gif)

*Rayforge is holding half the graphics card and doing nothing with it. It's a made up app. Everyone has a real one.*

It runs in a terminal on Linux, Windows and macOS. No background service, no account, nothing left running after you press `q`.

## I asked the other tops first

One question. Who ate my VRAM?

| | What it said |
| --- | --- |
| `top` | It's from 1984. Nobody had VRAM to lose. |
| [htop](https://github.com/htop-dev/htop) | Knows how much GPU time each app used. Ask about memory and it changes the subject. |
| [btop](https://github.com/aristocratos/btop) | Gorgeous. Tells you the card is full, in letters you have to lean in for, and keeps the culprit to itself. The download on its release page can't see your GPU at all. On Windows it's [a different program](https://github.com/aristocratos/btop4win). |
| [nvtop](https://github.com/Syllo/nvtop) | Knows exactly who did it. Respect. Then you boot Windows, and step one is installing Linux inside Windows. |
| mintop | Rayforge, 2070 MiB. Press `x`. |

I got tired of asking, so I wrote my own. Mintop Is Not TOP. It isn't htop, btop or nvtop either, but the acronym only had room for one grudge.

## Install

The first release isn't out yet. Until it is, [build it from source](CONTRIBUTING.md).

On Linux, add [homegrown](https://github.com/clover1417/homegrown) once. It's where my apps get their updates from.

```sh
curl -fsSL https://raw.githubusercontent.com/clover1417/homegrown/main/setup.sh | sudo bash
```

| System | Install |
| --- | --- |
| Debian, Ubuntu, Mint | `sudo apt install mintop` |
| Fedora | `sudo dnf install mintop` |
| openSUSE | `sudo zypper install mintop` |
| Arch, CachyOS | `sudo pacman -Syu mintop` |
| macOS | `brew tap clover1417/homegrown https://github.com/clover1417/homegrown`, then `brew install mintop` |
| Windows | Run the installer from the [latest release](https://github.com/clover1417/mintop/releases/latest). With Scoop: `scoop bucket add homegrown https://github.com/clover1417/homegrown`, then `scoop install homegrown/mintop` |

After that mintop updates together with everything else on your computer. The Windows installer is the exception: run the new one over the old one.

On another distro, a Raspberry Pi with 32-bit ARM, or a machine where you can't install anything? The [latest release](https://github.com/clover1417/mintop/releases/latest) has a `.tar.gz` you can unpack and run.

## The five keys you need

| Key | What happens |
| --- | --- |
| `v` | The apps eating the most GPU memory go to the top |
| `Enter` | Open an app to see its processes, or a process to see its details |
| `[` `]` | Switch GPU |
| `Space` | Freeze everything so you can read it |
| `x` | Ask the selected app to exit |

`?` shows the rest, next to a very large logo. Every key and mouse action is in the [usage guide](docs/usage.md).

Want numbers without the interface? `mintop --once` waits a second, prints one plain text report and quits.

## A dash is an answer

Every monitor has to decide what to show when a driver refuses to say. mintop shows a dash. A made up zero looks exactly like an idle GPU, and that sends you looking in the wrong place.

The same goes for memory. A laptop chip borrowing your RAM never gets counted as video memory, and two processes sharing the same pages don't both get the full bill when Linux can tell them apart. When mintop has to settle for a rougher number, it puts a `~` in front of it. [How each number is measured](docs/readings.md) covers all of them.

## What it can't do

- On macOS it can't tell you which process is using the GPU. Only the total is available there.
- Network traffic per process is Linux only, TCP only, and a connection that opens and closes between two readings is missed.
- On old Linux kernels without `pidfd_open`, such as stock JetPack 4, it watches but won't end a process. Without that call there is no safe way to be sure it's still the same process.
- It needs at least 58 columns and 15 rows.

## Contributing

[CONTRIBUTING.md](CONTRIBUTING.md) takes you from a clean machine to a passing test run, including the virtual machines that pretend to have hardware you don't own.

## License

[MIT](LICENSE). The libraries inside keep their own, and every download lists them in `THIRD-PARTY.txt`.
