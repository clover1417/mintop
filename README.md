<div align="center">
<pre>
###   ###  ##  ###   ##  ######   #####   ###### 
#### ####  ##  ####  ##    ##    ##   ##  ##   ##
## ### ##  ##  ## ## ##    ##    ##   ##  ###### 
##  #  ##  ##  ##  ####    ##    ##   ##  ##     
##     ##  ##  ##   ###    ##     #####   ##     
</pre>

All I wanted was to see my VRAM.

[Install](#install) · [The five keys](#the-five-keys-you-need) · [Usage guide](docs/usage.md) · [How it measures](docs/readings.md) · [Contributing](CONTRIBUTING.md)

![Sort by GPU memory, open Rayforge, switch between two GPUs, then ask it to exit and watch two gigabytes come back](docs/demo.gif)

</div>

*The villain here is Rayforge. I made it up, because I needed an app that would sit on two gigabytes of video memory, do nothing with them, and not call a lawyer. You probably have a real one open right now.*

Seeing my VRAM was the whole dream. One number, big enough to read, and next to it the name of whatever was eating it. I figured somebody must have done this already, because there's a small army of programs out there whose name ends in top, and surely one of them had noticed that computers come with graphics cards now.

You can guess how that went. So now the army has one more soldier. It runs in your terminal on Linux, Windows and macOS, and in this one VRAM gets a box as big as the CPU's.

## How it got to this

You know the evening. The game stutters, or the render dies, or the model you spent an hour downloading refuses to load and tells you it's out of memory. You have 4 GB of the stuff and something has eaten 3.9 of it. You close the browser, because it's always the browser. Still full. You close the thing you forgot you opened on Tuesday. Still full. Somewhere in there a program is lying across your graphics card like a cat on a keyboard, and you'd like to know its name before you start closing things with your eyes shut.

So you open a system monitor, and that's where the real trouble begins.

I'd start with `top`, out of respect. `top` was written in 1984, the same year the first Macintosh came out with 128 KB of memory for the entire computer, screen included. Asking it about VRAM is like asking your grandfather why your video isn't going viral. He'll listen very politely, he'll nod, and then he'll tell you about the load average. I'm not going to bully him. He's been right about the load average for forty years.

Next door lives [htop](https://github.com/htop-dev/htop), who is younger, wears colors, and has actually heard of GPUs. This is where I got my hopes up. htop can tell you how much GPU time every program has used, which is a lovely thing to know and the answer to somebody else's question. It's like calling the landlord because there's a stranger's car in your parking spot, and getting a detailed report on how fast everyone in the building drives. Thank you. The car is still there.

Then there's [btop](https://github.com/aristocratos/btop), and let me say first that btop is gorgeous. It's the one you leave open when somebody walks past your desk. And btop does know about VRAM! It keeps it in a corner so small that you need a bigger monitor to read your monitor. So you lean in, you squint, you hold your breath, and you learn that your card is full. Great. You knew that. That's why you came. And who did it? btop would rather not get involved.

That's on a good day, when the GPU box shows up at all. The ready made download on btop's release page is built without GPU support and never brings it up, so you can spend a whole evening in the settings looking for a box that was never in there. On Intel graphics you get the load and the clock, and the memory is left as an exercise. There's also a [bug report](https://github.com/aristocratos/btop/issues/1880) about an AMD chip whose VRAM climbed to 138 percent, at which point btop crashed, and I have to say I understand it completely. On Windows it becomes a separate program called [btop4win](https://github.com/aristocratos/btop4win), which sounds like something you'd download from a forum in 2006 and then have to explain to your dad.

And then, at the end of the road, [nvtop](https://github.com/Syllo/nvtop). nvtop does it right. It knows the card, it knows the memory, it knows the names. If you never leave Linux, you can close this page and go install it, and I won't even be offended. But one day you boot Windows, because that's where the game is, and nvtop's plan for Windows starts with installing Linux inside Windows. You only wanted to know who was eating your memory, and now you're the proud owner of a second operating system, which is also eating your memory.

That's about when I gave up asking and wrote my own. It's called mintop, which stands for Mintop Is Not TOP, which is exactly what somebody who just made another top would say.

So here's the deal. VRAM gets its own box, right there on the first page, with the numbers written out so you can stop squinting: how much is used, how much is free, and how much the driver quietly keeps for itself. Press `v` and the greediest app floats to the top of the list. Press `x` and mintop asks it to leave, politely, after checking with you first. For the ones who don't do polite there's a capital `X`. And when you press `q`, it's gone. No background service, no account, nothing left running, because it would be pretty embarrassing to go through all this and end up as the thing eating your memory.

There's one catch, and I'd rather you hear it from me. On a Mac, mintop can only read the total. It'll tell you the card is full and it won't tell you who did it. Yes, that's exactly what I spent a paragraph making fun of btop for. I heard it too.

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
