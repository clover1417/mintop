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

Don't bring it anything exotic either. Plug in a Moore Threads card from China, and as far as btop knows you've bought a very expensive fan. nvtop is more worldly. It knows MetaX, Enflame and Iluvatar CoreX, which are all real chips and all sound like allergy medicine. mintop has never met a Moore Threads in its life, but on Linux it'll read you the name off the box and put a dash next to everything it doesn't know.

I got tired of asking, so I wrote my own. It's called mintop, which stands for Mintop Is Not TOP, which is exactly what somebody who just made another top would say, right?

<div align="center">

![Sort by GPU memory, open Rayforge, switch between two GPUs, then ask it to exit and watch two gigabytes come back](docs/demo.gif)

</div>

*The villain here is Rayforge. I made it up, because I needed an app that would sit on two gigabytes of video memory, do nothing with them, and not call a lawyer. You probably have a real one open right now.*

## Who ate it

You know the evening. The model you spent an hour downloading refuses to load, because something has already eaten 3.9 of your 4 GB. You close the browser, because it's always the browser. Still full. Somewhere in there a program is lying across your graphics card like a cat on a keyboard.

In mintop, VRAM gets a box as big as the CPU's, with the numbers written out so you can stop squinting. Press `v` and the greediest app floats to the top of the list. Press `x` and mintop asks it to leave, politely, after checking with you first. For the ones who don't do polite there's a capital `X`.

It runs in your terminal on Linux, Windows and macOS, and when you press `q` nothing stays behind. On a Mac it can only read the total, so it'll tell you the card is full and it won't tell you who did it. Yes, I just made fun of btop for that. I heard it too.

## Install

The first release isn't out yet, I was busy writing all of the above. Until it's ready you can [build it from source](CONTRIBUTING.md), and the rest of this section is what it'll look like once it is.

On Linux you add [sweethome](https://github.com/clover1417/sweethome) first, and you only do it once. It's the house all my apps live in, so your normal package manager learns the address and keeps them updated like everything else.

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

After that you can forget about it. mintop updates together with everything else on your computer, whenever you do that, no judgement. The one exception is the Windows installer, which doesn't know how to update itself, so you run the new one over the old one.

Maybe your distro isn't in the table. Maybe it's a Raspberry Pi with 32-bit ARM, or a work machine where you're not allowed to install anything and you're reading this with one eye on the door. The [latest release](https://github.com/clover1417/mintop/releases/latest) has a `.tar.gz` you can unpack and run.

## The five keys you need

There are a lot more keys than this. I got carried away. But if you only came here to catch somebody sitting on your VRAM, these five will do it, and you can learn the rest on a slow day.

| Key | What happens |
| --- | --- |
| `v` | The apps eating the most GPU memory go to the top |
| `Enter` | Open an app to see its processes, or a process to see its details |
| `[` `]` | Switch GPU, if you're the kind of person who has two |
| `Space` | Freeze everything, because the line you want to read always jumps the moment you find it |
| `x` | Ask the selected app to exit |

`?` shows the others, next to a very large logo. I'm not sorry about the logo. Every key and mouse action is written down properly in the [usage guide](docs/usage.md).

And if you don't want an interface at all, `mintop --once` waits a second, prints one plain text report and leaves. Good for scripts, and for pasting into a chat when somebody asks what your machine is doing.

## Why some numbers are a dash

Sometimes the driver just won't say. You ask how much of the GPU this app is using, and it looks at you like a teenager who's been asked how school was. Every monitor has to put something on the screen at that point, and the tempting thing to put there is a zero, because a zero looks nice and tidy in a column.

The trouble is that a zero also looks exactly like an app that isn't touching your GPU. So you cross it off the list, and you go and bother somebody innocent. mintop puts a dash there. A dash means I asked, and nobody told me.

Memory gets the same treatment. When a laptop chip borrows some of your RAM, that's still RAM, and it never gets added to your VRAM to make the number look more impressive. When two processes share the same memory, they shouldn't both be handed the full bill, and on Linux mintop can usually split it fairly. When it can't, it settles for a rougher number and puts a `~` in front, so you know to squint at that one a little.

[How each number is measured](docs/readings.md) goes through all of them, one at a time, for people who read the back of the cereal box.

## What it can't do

You already know about the Mac. Here's the rest, so you don't have to find it out at two in the morning:

- Network traffic for each process only works on Linux, and it only counts TCP. A connection that opens and closes between two readings slips past without being seen.
- On old Linux kernels without `pidfd_open`, such as the one in stock JetPack 4, mintop will watch a process but refuses to end it. Without that call there's no safe way to be sure it's still the same process, and I'd rather disappoint you than close the wrong thing.
- It needs at least 58 columns and 15 rows. Below that there's nowhere left to put the boxes.

## Contributing

If something looks wrong on your machine, I'd love to hear about it, especially if your hardware is strange. [CONTRIBUTING.md](CONTRIBUTING.md) takes you from a clean machine to a passing test run, including the virtual machines that pretend to have hardware you don't own, which is a much cheaper way to get a second graphics card.

## License

[MIT](LICENSE), so do what you like with it, just keep the license text in there. The libraries inside keep their own licenses, and every download lists them in `THIRD-PARTY.txt`.
