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

Don't bring it anything exotic either. Plug in a moore threads card from China? As far as btop knows, you've bought a very expensive fan. nvtop does better there. To be fair, mintop can't read a moore threads card either, on linux you get its name and a row of dashes.

I got tired of asking, so I wrote my own. It's called mintop, which stands for Mintop Is Not TOP, which is exactly what somebody who just made another top would say, right?

<div align="center">

![Sort by GPU memory, open Rayforge, switch between two GPUs, then ask it to exit and watch two gigabytes come back](docs/demo.gif)

</div>

*Rayforge isn't a real app. I needed something to catch in the recording.*

## What it does

Say you spend an hour downloading a model, then it won't load because something already has 3.9 of your 4 GB. You close the browser (it's usually the browser). Still full. Now you get to go through a few hundred processes and guess.

In mintop, VRAM gets a box as big as the CPU's with the numbers written out. Press `v` to sort the list by GPU memory. Whatever has your 3.9 GB is now on the first line. `x` asks that app to exit, after asking you if you're sure. Some apps don't listen, that's what the capital `X` is for.

Works in the terminal on linux, windows and macOS. Once you press `q`, nothing keeps running. On a mac it can only read the total, so you'll see that the card is full but still have to guess who did it. Yes, I know what I just said about btop.

## Install

The first release isn't out yet! Until then you can [build it from source](CONTRIBUTING.md). The commands below start working once it's published.

On linux, add [sweethome](https://github.com/clover1417/sweethome) first. That's the package repository for all my apps, you only need to do this once:

```sh
curl -fsSL https://raw.githubusercontent.com/clover1417/sweethome/main/setup.sh | sudo bash
```

| System | Install |
| --- | --- |
| debian, ubuntu, mint | `sudo apt install mintop` |
| fedora | `sudo dnf install mintop` |
| opensuse | `sudo zypper install mintop` |
| arch, cachyos | `sudo pacman -Syu mintop` |
| macOS | `brew tap clover1417/sweethome https://github.com/clover1417/sweethome`, then `brew install mintop` |
| windows | Run the installer from the [latest release](https://github.com/clover1417/mintop/releases/latest). With scoop: `scoop bucket add sweethome https://github.com/clover1417/sweethome`, then `scoop install sweethome/mintop` |

After that, mintop updates together with your other packages. Except on windows, if you used the installer. That one can't update itself, so download the new version and run it over the old one.

Distro not in the table? The [latest release](https://github.com/clover1417/mintop/releases/latest) has a `.tar.gz` you can unpack and run, even for 32-bit ARM (older raspberry pis).

## The five keys you need

I got a bit carried away with the keys. These are enough to find what's filling your VRAM:

| Key | What happens |
| --- | --- |
| `v` | Sort the apps by GPU memory |
| `Enter` | Open an app to see its processes, or a process to see its details |
| `[` `]` | Switch GPU |
| `Space` | Freeze the screen, so the line you're reading stops moving |
| `x` | Ask the selected app to exit |

`?` shows the rest. Every key and mouse action is in the [usage guide](docs/usage.md).

Don't need the interface? `mintop --once` waits a second, prints a plain text report, then exits. Good for scripts.

## Why some numbers are a dash

Sometimes the driver doesn't say how much of the GPU an app is using. I could print a zero there but that's a lie, you'd skip exactly the app you're looking for. So it's a dash.

A `~` in front means the number is an estimate. That happens when two processes share memory and mintop can't tell how much belongs to whom. RAM that a laptop chip borrows for graphics is counted as RAM.

Where every single number comes from is in [how it measures](docs/readings.md).

## What it can't do

- macOS only gives the total GPU memory, nothing per app.
- Network traffic per process only works on linux. Only TCP, and very short connections get missed.
- On old linux kernels without `pidfd_open` (stock jetpack 4 has one of those), mintop shows processes but refuses to end them. Without that call I can't be sure it's still the same process.
- It needs at least 58 columns and 15 rows.

## Contributing

Something looks wrong on your machine? Please tell me, especially if your hardware is unusual, since I can only test on what I have. [CONTRIBUTING.md](CONTRIBUTING.md) takes you from a clean machine to a passing test run. There are virtual machines with pretend graphics cards in there too.

## License

[MIT](LICENSE). The libraries inside keep their own licenses, `THIRD-PARTY.txt` in every download lists them.
