<div align="center">

<img src="docs/logo.svg" width="500" alt="mintop">

ᴀʟʟ ɪ ᴡᴀɴᴛᴇᴅ ᴡᴀꜱ ᴛᴏ ꜱᴇᴇ ᴍʏ ᴠʀᴀᴍ.

𝐀𝐥𝐥 𝐈 𝐰𝐚𝐧𝐭𝐞𝐝 𝐰𝐚𝐬 𝐭𝐨 𝐬𝐞𝐞 𝐦𝐲 𝐕𝐑𝐀𝐌.

𝑨𝒍𝒍 𝑰 𝒘𝒂𝒏𝒕𝒆𝒅 𝒘𝒂𝒔 𝒕𝒐 𝒔𝒆𝒆 𝒎𝒚 𝑽𝑹𝑨𝑴.

𝓐𝓵𝓵 𝓘 𝔀𝓪𝓷𝓽𝓮𝓭 𝔀𝓪𝓼 𝓽𝓸 𝓼𝓮𝓮 𝓶𝔂 𝓥𝓡𝓐𝓜.

𝕬𝖑𝖑 𝕴 𝖜𝖆𝖓𝖙𝖊𝖉 𝖜𝖆𝖘 𝖙𝖔 𝖘𝖊𝖊 𝖒𝖞 𝖁𝕽𝕬𝕸.

𝔸𝕝𝕝 𝕀 𝕨𝕒𝕟𝕥𝕖𝕕 𝕨𝕒𝕤 𝕥𝕠 𝕤𝕖𝕖 𝕞𝕪 𝕍ℝ𝔸𝕄.

𝙰𝚕𝚕 𝙸 𝚠𝚊𝚗𝚝𝚎𝚍 𝚠𝚊𝚜 𝚝𝚘 𝚜𝚎𝚎 𝚖𝚢 𝚅𝚁𝙰𝙼.

𝗔𝗹𝗹 𝗜 𝘄𝗮𝗻𝘁𝗲𝗱 𝘄𝗮𝘀 𝘁𝗼 𝘀𝗲𝗲 𝗺𝘆 𝗩𝗥𝗔𝗠.

𝘼𝙡𝙡 𝙄 𝙬𝙖𝙣𝙩𝙚𝙙 𝙬𝙖𝙨 𝙩𝙤 𝙨𝙚𝙚 𝙢𝙮 𝙑𝙍𝘼𝙈.

Ａｌｌ Ｉ ｗａｎｔｅｄ ｗａｓ ｔｏ ｓｅｅ ｍｙ ＶＲＡＭ.

### 𝐀𝐥𝐥 𝐈 𝐰𝐚𝐧𝐭𝐞𝐝 𝐰𝐚𝐬 𝐭𝐨 𝐬𝐞𝐞... 𝐌𝐘 𝐃𝐀𝐌𝐍 <img src="docs/vram.svg" height="15" alt="VRAM">!!!

[Install](#install) · [The five keys](#the-five-keys-you-need) · [Usage guide](docs/usage.md) · [How it measures](docs/readings.md) · [Contributing](CONTRIBUTING.md)

</div>

> One question. Who ate my VRAM?

| | What it said |
| --- | --- |
| `top` | It's from 1984. Nobody had VRAM to lose. So I better won't bully it.|
| [htop](https://github.com/htop-dev/htop) | Knows how much GPU time each app used. Ask about memory and it changes the subject. |
| [btop](https://github.com/aristocratos/btop) | Gorgeous. Tells you the card is full, in letters you have to lean in for, and keeps the culprit to itself. The download on its release page can't see your GPU at all. On Windows it's [a different program](https://github.com/aristocratos/btop4win). |
| [nvtop](https://github.com/Syllo/nvtop) | Knows exactly who did it. Respect. Then you boot Windows, and step one is installing Linux inside Windows. |
| mintop | Rayforge, 2070 MiB. Press `x`. |

I kept asking anyway. htop told me how long everybody had been using the GPU. Lovely. Still full. btop showed me, but in a corner so small I needed to borrow the glasses from my nana to read the monitor, and when I asked who did it, it would rather not get involved.

And that was btop on a good day, with one normal graphics card. Give it [eight of them](https://github.com/aristocratos/btop/issues/874) and it crashes when the window is too narrow, which seems harsh on the one person who could afford eight. Put an Intel chip next to an NVIDIA card and [the Intel one only shows up for root](https://github.com/aristocratos/btop/issues/1040), like a cat that hides from guests. One AMD chip got its [VRAM up to 138 percent](https://github.com/aristocratos/btop/issues/1880), and btop took one look at the number and died. Honestly, fair. LOL

Don't bring it anything exotic either. Plug in a Moore Threads card from China, and as far as btop knows you've bought a very expensive fan. nvtop does better there and supports MetaX, Enflame and Iluvatar CoreX. mintop can't read a Moore Threads card either. On Linux it shows you the name of the card and a dash for every number it doesn't know.

I got tired of asking, so I wrote my own. It's called mintop, which stands for Mintop Is Not TOP, which is exactly what somebody who just made another top would say, right?

<div align="center">

![Sort by GPU memory, open Rayforge, switch between two GPUs, then ask it to exit and watch two gigabytes come back](docs/demo.gif)

</div>

*Rayforge isn't a real app. I made it up so there was something to catch in the recording.*

## What it does

Say you spend an hour downloading a model, and then it won't load because something already has 3.9 of your 4 GB. You close the browser, because it's usually the browser, and the card is still full. Now you have a list of a few hundred processes in front of you and nothing in it says which one to look at.

In mintop, VRAM gets a box as big as the CPU's, with the numbers written out. Press `v` and the list sorts by GPU memory, so whatever has your 3.9 GB is on the first line. Press `x` on it and mintop asks if you're sure, then asks the app to exit. If the app ignores that, there's a capital `X` which ends it.

It runs in the terminal on Linux, Windows and macOS, and nothing keeps running after you press `q`. On a Mac it can only read the total, so you'll see that the card is full and you'll have to guess who did it. Yes, I know what I just said about btop.

## Install

The first release isn't out yet. Until then you can [build it from source](CONTRIBUTING.md), and the commands below will start working once it's published.

On Linux, add [sweethome](https://github.com/clover1417/sweethome) first. It's the package repository for my apps, and you only add it once:

```sh
curl -fsSL https://raw.githubusercontent.com/clover1417/sweethome/main/setup.sh | sudo bash
```

| System | Install |
| --- | --- |
| Debian, Ubuntu, Mint | `sudo apt install mintop` |
| Fedora | `sudo dnf install mintop` |
| openSUSE | `sudo zypper install mintop` |
| Arch, CachyOS | `sudo pacman -Syu mintop` |
| macOS | `brew tap clover1417/sweethome https://github.com/clover1417/sweethome`, then `brew install mintop` |
| Windows | Run the installer from the [latest release](https://github.com/clover1417/mintop/releases/latest). With Scoop: `scoop bucket add sweethome https://github.com/clover1417/sweethome`, then `scoop install sweethome/mintop` |

After that, mintop updates together with your other packages. The Windows installer is the exception. It can't update itself, so you download the new one and run it over the old one.

If your distro isn't in the table, or you can't install packages on that machine, the [latest release](https://github.com/clover1417/mintop/releases/latest) has a `.tar.gz` you can unpack and run. There's one for 32-bit ARM too, for older Raspberry Pis.

## The five keys you need

There are a lot more keys than this, I got a bit carried away, but these are enough to find what's filling your VRAM:

| Key | What happens |
| --- | --- |
| `v` | Sort the apps by GPU memory |
| `Enter` | Open an app to see its processes, or a process to see its details |
| `[` `]` | Switch GPU |
| `Space` | Freeze the screen, so the line you're reading stops moving |
| `x` | Ask the selected app to exit |

`?` shows the rest, and the [usage guide](docs/usage.md) covers every key and mouse action.

If you don't need the interface, `mintop --once` waits a second, prints a plain text report and exits. That one is for scripts, or for pasting into a chat when somebody asks what your machine is doing.

## Why some numbers are a dash

Sometimes the driver doesn't say how much of the GPU an app is using. It would be easy to print a zero there, and for a while the column would look very tidy. But a zero is also what you get from an app that isn't using the GPU at all, so you'd skip it and go looking somewhere else. If mintop couldn't get a number, it shows a dash.

Memory works the same way. When a laptop chip borrows some of your RAM, mintop counts it as RAM and doesn't add it to the VRAM. When two processes share a piece of memory, counting all of it for both would be wrong, and on Linux mintop can usually split it between them. If it can't, the number is an estimate and gets a `~` in front.

[How each number is measured](docs/readings.md) goes through all of them one at a time.

## What it can't do

- macOS only gives the total GPU memory, nothing per app.
- Network traffic for each process only works on Linux, and it only counts TCP. A connection that opens and closes between two readings is missed.
- On old Linux kernels without `pidfd_open`, such as the one in stock JetPack 4, mintop shows processes but refuses to end them. Without that call I can't be sure it's still the same process, and closing the wrong one is worse than closing none.
- It needs at least 58 columns and 15 rows.

## Contributing

If something looks wrong on your machine, please tell me, especially if your hardware is unusual. I can only test on what I have. [CONTRIBUTING.md](CONTRIBUTING.md) takes you from a clean machine to a passing test run, including the virtual machines with pretend graphics cards that cover some of the rest.

## License

[MIT](LICENSE). The libraries inside keep their own licenses, and every download lists them in `THIRD-PARTY.txt`.
