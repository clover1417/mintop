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
| mintop | VRAMpire, 2070 MiB. Press `x`. |

I kept asking anyway. htop told me how long everybody had been using the GPU. Lovely. Still full. btop showed me, but in a corner so small I needed to borrow the glasses from my nana to read the monitor, and when I asked who did it, it would rather not get involved.

And that was btop on a good day, with one normal graphics card. Give it [eight of them](https://github.com/aristocratos/btop/issues/874) and it crashes when the window is too narrow, which seems harsh on the one person who could afford eight. Put an Intel chip next to an NVIDIA card and [the Intel one only shows up for root](https://github.com/aristocratos/btop/issues/1040), like a cat that hides from guests. One AMD chip got its [VRAM up to 138 percent](https://github.com/aristocratos/btop/issues/1880), and btop took one look at the number and died. Honestly, fair. LOL

And don't bring it anything exotic either. If you plug in a moore threads card from China, then as far as btop knows you've just bought a very expensive fan. nvtop does better there. To be fair, mintop can't read a moore threads card either, so on linux all you get is its name and a row of dashes.

I got tired of asking, so I wrote my own. It's called mintop, which stands for Mintop Is Not TOP, which is exactly what somebody who just made another top would say, right?

<div align="center">

![Sort by GPU memory, open VRAMpire, switch between two GPUs, then ask it to exit and watch two gigabytes come back](docs/demo.gif)

</div>

*VRAMpire isn't a real app. I needed something to catch in the recording. The real ones are right below.*

## What it does

What usually happens is that you spend an hour downloading a model, and then it won't load because something already has 3.9 of your 4 GB. You close the browser, because it's usually the browser, and it's still full. So now you get to go through a few hundred processes and guess.

And it really can be anything. When The Last of Us came out on PC, it wanted so much VRAM that [8 GB cards couldn't really run it](https://www.gamespot.com/articles/the-last-of-us-pc-port-deemed-effectively-a-beta-in-new-technical-analysis/1100-6512921/), so the steam reviews went about as well as you'd think. It's a game about a world where everything has run out, so I guess they stayed in character. But at least with a game you know who did it, because you're the one who started it.

It's worse with the stuff you forgot was open. For a while in 2023, leaving discord in the background was enough to [make the VRAM on some NVIDIA cards run slower](https://www.theverge.com/2023/2/3/23585155/nvidia-discord-slowdown-fix-rtx-update), so NVIDIA ended up shipping a fix for somebody else's chat app. My favourite though is the little window GNOME opens when you save a file. It leaked a bit of memory for every preview picture in it, every time it opened, until somebody who kept running out of VRAM [caught it sitting on 5202 MiB](https://gitlab.gnome.org/GNOME/xdg-desktop-portal-gnome/-/issues/118). My whole card has 4 GB. That bug report stayed open for almost two years, which I kind of understand, because who looks at a save window and thinks yep, that's the one?

The guessing is the part I wanted to get rid of. In mintop, VRAM gets a box as big as the CPU's with the numbers written out, and when you press `v` the list is sorted by GPU memory, so whatever has your 3.9 GB is now sitting on the first line. Then you press `x` and it asks that app to exit (after asking you if you're sure). Some apps don't listen, and that's what the capital `X` is for.

It works in the terminal on linux, windows and macOS, and once you press `q` nothing keeps running in the background. On a mac there's a catch though. macOS only gives out the total, so you'll see that the card is full but you still have to guess who did it. Yes, I know what I just said about btop.

## Install

The first release isn't out yet, so for now you'll have to [build it from source](CONTRIBUTING.md). Once it's published, the commands below will start working.

If you're on linux, add [sweethome](https://github.com/clover1417/sweethome) first. That's the package repository I keep all my apps in, and you only need to do this once:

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

After that, mintop updates together with your other packages. The only exception is the windows installer. It can't update itself, so there you download the new version and run it over the old one.

If your distro isn't in the table, the [latest release](https://github.com/clover1417/mintop/releases/latest) also has a `.tar.gz` that you can just unpack and run. There's even one for 32-bit ARM, so older raspberry pis work too.

## The five keys you need

I got a bit carried away with the keys, but you really only need these to find what's filling your VRAM:

| Key | What happens |
| --- | --- |
| `v` | Sort the apps by GPU memory |
| `Enter` | Open an app to see its processes, or a process to see its details |
| `[` `]` | Switch GPU |
| `Space` | Freeze the screen, so the line you're reading stops moving |
| `x` | Ask the selected app to exit |

`?` shows the rest when you get curious, and every key and mouse action is in the [usage guide](docs/usage.md).

If you don't need the interface at all, `mintop --once` waits a second, prints a plain text report and exits, which is handy in scripts.

## Why some numbers are a dash

Sometimes the driver just doesn't say how much of the GPU an app is using. I could have printed a zero there and nobody would have noticed, but then you'd skip exactly the app you were looking for. So it's a dash.

You'll also see a `~` in front of some numbers, and that means it's an estimate. It happens when two processes share memory and there's no good way to tell how much belongs to whom. And if your laptop borrows RAM for graphics, that part is counted as RAM.

If you really want to know where every single number comes from, I wrote it all down in [how it measures](docs/readings.md).

## What it can't do

- macOS only gives the total GPU memory, nothing per app.
- Network traffic per process only works on linux. Only TCP, and very short connections get missed.
- On old linux kernels without `pidfd_open` (stock jetpack 4 has one of those), mintop shows processes but refuses to end them, because without that call it can't be sure it's still the same process.
- It needs at least 58 columns and 15 rows.

## Contributing

If something looks wrong on your machine, please tell me, especially when your hardware is unusual, since I can only test on what I have. And if you'd rather fix it yourself, [CONTRIBUTING.md](CONTRIBUTING.md) takes you from a clean machine to a passing test run. There are even virtual machines with pretend graphics cards in there.

## License

[MIT](LICENSE). The libraries inside keep their own licenses, and `THIRD-PARTY.txt` in every download lists them.
