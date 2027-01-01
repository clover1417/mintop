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
| [btop](https://github.com/aristocratos/btop) | Gorgeous. Tells you the card is full, in letters you have to lean in for, and keeps the culprit to itself. The download on its release page can't see your GPU at all. On windows it's [a different program](https://github.com/aristocratos/btop4win). |
| [nvtop](https://github.com/Syllo/nvtop) | Knows exactly who did it. Respect. Then you boot windows, and step one is installing linux inside windows. |
| mintop | gnome Save As, 2070 MiB. Press `x`. |

I kept asking anyway. htop told me how long everybody had been using the GPU. Lovely. Still full. btop showed me, but in a corner so small I needed to borrow the glasses from my nana to read the monitor, and when I asked who did it, it would rather not get involved.

And that was btop on a good day, with one normal graphics card. Give it [eight of them](https://github.com/aristocratos/btop/issues/874) and it crashes when the window is too narrow, which seems harsh on the one person who could afford eight. Put an intel chip next to an NVIDIA card and [the intel one only shows up for root](https://github.com/aristocratos/btop/issues/1040), like a cat that hides from guests. One AMD chip got its [VRAM up to 138 percent](https://github.com/aristocratos/btop/issues/1880), and btop took one look at the number and died. Honestly, fair. LOL

And don't bring it anything exotic either. If you plug in a moore threads card from China, then as far as btop knows you've just bought a very expensive fan. nvtop has never heard of it either. mintop asks the card's own driver, so you'll at least know how full your fan is and how hot it gets. Who filled it is something that driver won't tell anybody. I don't own one of these cards, so if you do, I'd love to hear what you see.

I got tired of asking, so I wrote my own. It's called mintop, which stands for Mintop Is Not TOP, which is exactly what somebody who just made another top would say, right?

<div align="center">

![Sort by GPU memory, open gnome's save window, switch between two GPUs, then ask it to exit and watch two gigabytes come back](docs/gnome-save-as.gif)

</div>

*Any resemblance to a real save window is purely coincidental.*

## What it does

What usually happens is that you spend an hour downloading a model, and then it won't load because something already has 3.9 of your 4 GB. You close the browser, because it's usually the browser, and it's still full. So now you get to go through a few hundred processes and guess.

And it can be anything, even the window gnome opens when you save a file. It's a polite little window that only wants to know where your file should go. It did come over a lot to borrow some VRAM, the way a neighbour borrows sugar, and I'm sure it was always going to bring it back. Then one day somebody went looking for theirs and found [more than 5 GB](https://gitlab.gnome.org/GNOME/xdg-desktop-portal-gnome/-/issues/118) of it next door. Must have been a very big cake.

The guessing is the part I wanted to get rid of. In mintop, VRAM gets a box as big as the CPU's with the numbers written out, and when you press `v` the list is sorted by GPU memory, so whatever has your 3.9 GB is now sitting on the first line. Then you press `x` and it asks that app to exit (after asking you if you're sure). Some apps don't listen, and that's what the capital `X` is for.

It works in the terminal on linux, windows and macOS, and once you press `q` nothing keeps running in the background. On a newer mac the GPU has no memory of its own and eats from the same plate as everybody else, so there `v` sorts by how much of that each app took for graphics.

## Install

On linux it's one line, and it's the same one for debian, ubuntu, mint, fedora, opensuse, arch and cachyos:

```sh
curl -fsSL https://raw.githubusercontent.com/clover1417/sweethome/main/setup.sh | sudo bash -s mintop
```

That adds [sweethome](https://github.com/clover1417/sweethome), the package repository I keep all my apps in, and then installs mintop from it. If you already have sweethome because of another app of mine, your usual install command works too.

On a mac, with [homebrew](https://brew.sh):

```sh
brew tap clover1417/sweethome https://github.com/clover1417/sweethome && brew install mintop
```

On windows, run the installer from the [latest release](https://github.com/clover1417/mintop/releases/latest). Or if you use [scoop](https://scoop.sh):

```powershell
scoop bucket add sweethome https://github.com/clover1417/sweethome; scoop install sweethome/mintop
```

After that, mintop updates together with your other packages. The only exception is the windows installer. It can't update itself, so there you download the new version and run it over the old one.

If your distro isn't one of those, the [latest release](https://github.com/clover1417/mintop/releases/latest) also has a `.tar.gz` that you can just unpack and run. There's even one for 32-bit ARM, so older raspberry pis work too.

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

## Themes

A friend of mine tried mintop and showed me a picture of it next to btop. btop had their wallpaper glowing through the window, and mintop looked like somebody had parked a navy blue door in front of it. So now, if your terminal is see-through, mintop is too.

<div align="center">

![Going down the list of themes over a wallpaper, then turning the solid background on and off](docs/themes.gif)

</div>

The wallpaper is the one that comes with [hyprland](https://github.com/hyprwm/Hyprland).

Press `t` and you get a list of themes. The whole screen changes while you move through it, so you can just keep pressing down until something looks nice and then press `Enter`. The seven rainbow colors are in there, and so are the ones you see in every second rice, like catppuccin and gruvbox. There's also one called terminal, which takes whatever colors your terminal already has. And if you once spent a whole weekend on your own btop theme, [that file works here too](docs/usage.md#themes).

If you liked the door, press `b` in the same list until it's back.

## Why some numbers are a dash

Sometimes the driver just doesn't say how much of the GPU an app is using. I could have printed a zero there and nobody would have noticed, but then you'd skip exactly the app you were looking for. So it's a dash.

You'll also see a `~` in front of some numbers, and that means it's an estimate. Processes share a lot of memory, and to split it fairly mintop has to look inside each one, which linux only allows for your own. Everybody else's stays a guess until you run it with `sudo`. And if your laptop borrows RAM for graphics, that part is counted as RAM.

If you really want to know where every single number comes from, I wrote it all down in [how it measures](docs/readings.md).

## When to run it as root

Most of the time you don't have to. But there are things the system only tells root, and some of them are worth typing a password for.

On linux the big one is the network. Without root you see the TCP traffic of your own apps, which covers most downloads. With `sudo mintop` you get UDP too, so games, calls and a lot of youtube show up, and it even catches the connections that are gone again before you could have seen them. You'll also see what everybody else's processes are doing and how many watts the CPU is pulling. Your theme comes along, so it won't suddenly look like somebody else's mintop.

On windows, traffic for each app needs a terminal that was opened as administrator. If yours wasn't, the column isn't there, and when you press `n` mintop tells you why. On a mac you only need `sudo` for apps that belong to another user.

As root you can also end anybody's processes, so before you confirm, mintop shows whose it is.

## What it can't do

It can't know more than the driver does. Some drivers will tell you exactly how full the card is and then never say who filled it, and all mintop can do with those is say so.

It also won't end the few processes your machine can't live without, not even for root, because then there's no machine left to show you anything.

Small windows are fine, like a tmux split or a phone over ssh, and the numbers that matter stay on screen down to 24 columns and 6 rows. Below that we're talking about a stamp.

## Contributing

If something looks wrong on your machine, please tell me, especially when your hardware is unusual, since I can only test on what I have. And if you'd rather fix it yourself, [CONTRIBUTING.md](CONTRIBUTING.md) takes you from a clean machine to a passing test run. There are even virtual machines with pretend graphics cards in there.

## License

[MIT](LICENSE). The libraries inside keep their own licenses, and `THIRD-PARTY.txt` in every download lists them.
