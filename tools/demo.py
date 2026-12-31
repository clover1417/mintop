"""Record a Linux mintop release in Xvfb. Needs Kitty with kitten @ screenshot,
MesloLGS Nerd Font Mono, Pillow, CUDA and a second, integrated GPU.

Use --recording themes for the wallpaper and theme picker tour.
"""

import argparse
import ctypes as c
import io
import os
import re
import shutil
import signal
import struct
import subprocess
import sys
import tempfile
import time
import zlib
from contextlib import ExitStack, contextmanager, suppress
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFont, ImageOps, features

ROOT = Path(__file__).resolve().parents[1]
FILTER = "mint-demo"
COLS, ROWS = 74, 28
THEME_COLS = 72  # Leave the full PID visible beside the picker.
WALLPAPER = Path("/usr/share/hypr/wall2.png")
FPS = 5
# Seconds on the GIF. Each frame is one new reading, played back at 5x.
KEYS = {2: "v", 4: "Enter", 7: "]", 9: "[", 11: "x", 13: "y"}
DURATION = 17
# Host MiB, device MiB, milliseconds of CPU work per second. The save window acts out
# https://gitlab.gnome.org/GNOME/xdg-desktop-portal-gnome/-/issues/118 (that one got to 5202 MiB).
APPS = {
    "WaveSmith": (144, 0, 164),
    "MossCut": (216, 224, 84),
    "Pinebrush": (96, 112, 44),
    "LoopDeck": (52, 32, 22),
    "GNOME Save As": (160, 640, 0),
    "DriftNote": (28, 0, 0),
    "ClipNest": (12, 0, 0),
    "Postwren": (68, 0, 0),
}
CHILDREN = {"Just One Meme": (80, 448, 0), "One More Meme": (36, 256, 0)}
GROUP = {"GNOME Save As", *CHILDREN}
THEME_APPS = {
    "Pinebrush": (32, 8, 0),
    "WaveSmith": (24, 0, 0),
    "DriftNote": APPS["DriftNote"],
    "ClipNest": APPS["ClipNest"],
    "Postwren": APPS["Postwren"],
}
# Milliseconds on each preview, in picker order.
THEMES = [
    ("mint", 600),
    ("mint light", 260),
    ("terminal", 350),
    ("red", 780),
    ("orange", 370),
    ("yellow", 370),
    ("green", 370),
    ("blue", 370),
    ("indigo", 370),
    ("violet", 370),
    ("catppuccin mocha", 850),
    ("catppuccin latte", 260),
    ("gruvbox", 800),
    ("tokyo night", 750),
    ("nord", 750),
    ("dracula", 750),
    ("rose pine", 800),
    ("everforest", 400),
    ("kanagawa", 650),
]


def gpu_memory(mib):
    cuda = c.CDLL("libcuda.so.1")

    def call(fn, *args):
        status = fn(*args)
        if status:
            raise RuntimeError(f"{fn.__name__}: CUDA error {status}")

    context = c.c_void_p()
    call(cuda.cuInit, 0)
    call(cuda.cuDevicePrimaryCtxRetain, c.byref(context), 0)
    call(cuda.cuCtxSetCurrent, context)

    def allocate(size):
        ptr, free, total = c.c_uint64(), c.c_size_t(), c.c_size_t()
        call(cuda.cuMemGetInfo_v2, c.byref(free), c.byref(total))
        if free.value < (size + 640) << 20:
            raise RuntimeError("Insufficient free VRAM for the demo")
        call(cuda.cuMemAlloc_v2, c.byref(ptr), c.c_size_t(size << 20))
        return ptr

    base = allocate(mib)
    tiles = []

    def cache(count):
        while len(tiles) > count:
            call(cuda.cuMemFree_v2, tiles.pop())
        while len(tiles) < count:
            tiles.append(allocate(80))
            call(cuda.cuMemsetD8_v2, tiles[-1], 42, 80 << 20)
        call(cuda.cuCtxSynchronize)

    def update():
        # Touch eight bytes per page, with a small wall-time budget per burst.
        end = time.monotonic() + 0.025
        while time.monotonic() < end:
            call(cuda.cuMemsetD2D8_v2, base, 4096, 42, 8, 32768)
            call(cuda.cuCtxSynchronize)

    return cache, update


def worker(name, ram, vram, busy):
    if name == "GNOME Save As":
        for child in CHILDREN:
            if os.fork() == 0:
                name = child
                ram, vram, busy = CHILDREN[name]
                break
    signal.alarm(200)
    c.CDLL(None).prctl(15, name.encode(), 0, 0, 0)
    data = bytearray(ram << 20)
    if vram:
        cache, update = gpu_memory(vram)
    # Close each writer so startup fails promptly if any child cannot allocate.
    os.write(1, f"{name} {os.getpid()}\n".encode())
    os.close(1)

    # Grow and evict a preview cache in short runs. No rendering kernels.
    if name == "One More Meme":
        previews = []
        warmup = (0, 2, 6, 3, 0, 4, 7, 6, 2, 0, 1, 5, 2, 0, 4)
        for count in (*warmup, 6, 6, 6, 6, 1, 0, 3, 6, 4, 2, 0, 2, 5, 7, 6):
            cache(count)
            del previews[count:]
            while len(previews) < count:
                previews.append(bytearray(64 << 20))
            time.sleep(4)
    if name == "Just One Meme":
        while True:
            update()
            time.sleep(1.28)
    if not busy:
        return signal.pause()
    time.sleep(55)
    chunk = memoryview(data)[:65536]
    while True:
        start = time.monotonic()
        end = time.process_time() + busy / 10000
        while time.process_time() < end:
            zlib.crc32(chunk)
        time.sleep(max(0, start + 0.1 - time.monotonic()))


@contextmanager
def programs(work, env, apps=APPS):
    # The shared executable name makes the filter independent of the displayed names.
    exe = work / FILTER
    shutil.copy(sys.executable, exe)
    jobs, pids = [], {}
    try:
        for name, sizes in apps.items():
            job = subprocess.Popen(
                [exe, "-B", __file__, "--worker", name, *map(str, sizes)],
                env=env,
                stdout=subprocess.PIPE,
                text=True,
                start_new_session=True,
            )
            jobs.append(job)
            for _ in range(len(GROUP) if name == "GNOME Save As" else 1):
                line = job.stdout.readline()
                if not line:
                    raise RuntimeError(f"{name} failed to start")
                task, pid = line.rsplit(maxsplit=1)
                pids[task] = int(pid)
        yield pids
    finally:
        for job in jobs:
            with suppress(ProcessLookupError):
                os.killpg(job.pid, signal.SIGTERM)
            job.stdout.close()
            job.wait()


@contextmanager
def terminal(binary, work, env, wallpaper=None):
    # Wildcard Xauthority entry lets Xvfb choose an unused display atomically.
    auth = work / "Xauthority"
    auth.write_bytes(struct.pack("!4H", 65535, 0, 0, 18) + b"MIT-MAGIC-COOKIE-1\0\x10" + os.urandom(16))
    env = dict(
        env,
        XAUTHORITY=str(auth),
        LIBGL_ALWAYS_SOFTWARE="1",
        LP_NUM_THREADS="1",
        MESA_SHADER_CACHE_DISABLE="true",
        GOMAXPROCS="1",
    )
    server = [
        "Xvfb",
        "-displayfd",
        "1",
        "-auth",
        auth,
        "-nolisten",
        "tcp",
        "-screen",
        "0",
        "1280x1024x24",
        "-dpi",
        "96",
        "-noreset",
    ]
    sock = work / "kitty.sock"
    options = [
        "linux_display_server=x11",
        "allow_remote_control=socket-only",
        "remember_window_size=no",
        f"initial_window_width={THEME_COLS if wallpaper else COLS}c",
        f"initial_window_height={ROWS}c",
        "font_family=MesloLGS Nerd Font Mono",
        "font_size=15",
        "background=#101620",
        "shell_integration=disabled",
        "update_check_interval=0",
    ]
    if wallpaper:
        # Keep the subject to the left of the picker.
        with Image.open(wallpaper) as source:
            crop = (0, round(source.height * 0.08), *source.size)
            size = (THEME_COLS * 12, ROWS * 26)
            ImageOps.fit(source.crop(crop), size, centering=(0.75, 0.5)).save(work / "wall.png")
        options.extend(
            [
                f"background_image={work}/wall.png",
                "background_image_layout=cscaled",
                "background_tint=0.72",
            ]
        )
    else:
        settings = work / ".config/mintop"
        settings.mkdir(parents=True)
        (settings / "config.toml").write_text('background = "off"\n')
    command = ["kitty", "-c", "NONE", "--listen-on", f"unix:{sock}"]
    for setting in options:
        command.extend(["-o", setting])

    def remote(*args):
        return subprocess.check_output(
            ["kitten", "@", "--to", f"unix:{sock}", *args],
            env=env,
            timeout=5,
        )

    with ExitStack() as stack:
        xvfb = stack.enter_context(subprocess.Popen(server, env=env, stdout=subprocess.PIPE))
        stack.callback(xvfb.terminate)
        env["DISPLAY"] = f":{int(xvfb.stdout.readline())}"
        kitty = stack.enter_context(subprocess.Popen([*command, "-e", binary.resolve()], env=env))
        stack.callback(kitty.terminate)
        for _ in range(100):
            if sock.exists() and b"Application" in remote("get-text"):
                break
            time.sleep(0.1)
        else:
            raise RuntimeError("Kitty did not open mintop")
        remote("send-text", f"/{FILTER}\\r")
        yield remote
        remote("send-text", "q")
        kitty.wait(timeout=5)


def check_screen(text, pids, stage):
    lines = text.splitlines()
    # The transparent leaf is a Kitty image over a space.
    leaf = r"[\U000f032a ]" if stage == "themes" else "\U000f032a"
    if len(lines) != ROWS or not re.match(rf"^  {leaf}  mintop +\ue0b61 ", lines[0]):
        raise RuntimeError("Unexpected header or visible host")
    picker = stage == "themes" and "\ue0b6Themes" in lines[2]
    edge = lines[2].rindex("╭") if picker else None
    if stage == "x":
        match = re.search(r"Processes: 3 +PIDs:[^\n]*\n\D*?(\d+, \d+, \d+)", text)
        if not match or "End task  ·  GNOME Save As" not in text or "y Confirm" not in text:
            raise RuntimeError("Unexpected confirmation")
        if sorted(map(int, match[1].split(", "))) != sorted(pids[name] for name in GROUP):
            raise RuntimeError("Refusing to signal anything outside the demo group")
    else:
        if FILTER not in lines[17] or "Application" not in lines[18]:
            raise RuntimeError("Lost demo filter")
        if ("Shared RAM" in text) != (stage == "]"):
            raise RuntimeError("Wrong GPU")
        column = "CPU" if stage in ("", "themes") else "VRAM"
        if not picker and f"{column} \uf433" not in lines[18]:
            raise RuntimeError("Unexpected sort")
    visible = []
    for row in lines[19:-1]:
        row = row[:edge]
        if not row.strip():
            continue
        task = re.fullmatch(
            r"[ ▌╰\ueab4\ueab6]+[\uf1b2\uf013] +(\w+(?: \w+)*) +(\(3\)|\d+)"
            + (r" +" if picker else r" +[ .\d%<~MiBG-]+[┃│]?"),
            row,
        )
        if not task or task[1] not in pids:
            raise RuntimeError("Unexpected process on screen")
        name, pid = task.groups()
        if pid == "(3)":
            memory = re.search(r"(\d+) MiB *[┃│]?$", row)
            if name != "GNOME Save As" or not memory or int(memory[1]) < 1400:
                raise RuntimeError("Unexpected process group")
        elif int(pid) != pids[name]:
            raise RuntimeError("Unexpected PID")
        visible.append(name)
    if stage == "themes":
        if set(visible) != pids.keys() or len(visible) != len(pids):
            raise RuntimeError("Unexpected demo tasks")
        if not picker:
            row = next(row for row in lines[19:-1] if "Pinebrush" in row)
            used = re.search(r"(\d+) MiB\s*$", row)
            if not used or not 0 < int(used[1]) < 400:
                raise RuntimeError("Expected a small Pinebrush VRAM reading")
    elif stage == "y":
        if set(visible) != APPS.keys() - GROUP or "Request sent to 3/3 processes" not in text:
            raise RuntimeError("The group did not exit cleanly")
    elif stage in ("", "v"):
        if set(visible) != APPS.keys() or (visible[0] == "GNOME Save As") != bool(stage):
            raise RuntimeError("VRAM sort must bring GNOME Save As to the top")
    elif set(visible[1:4]) != GROUP or visible[0] != "GNOME Save As" or len(visible) != 8:
        raise RuntimeError("Expected an expanded GNOME Save As group")


def screenshot(remote):
    return Image.open(io.BytesIO(remote("screenshot"))).convert("RGB")


def capture(remote, pids):
    frames = []
    before = None
    time.sleep(61)
    tick, stage = "", ""
    for i in range(DURATION * FPS):
        # Follow the app's clock rather than taking duplicate frames between polls.
        for _ in range(50):
            text = remote("get-text").decode()
            header = text.splitlines()[0]
            if header != tick:
                tick = header
                break
            time.sleep(0.05)
        else:
            raise RuntimeError("No new mintop reading")
        key = KEYS.get(i / FPS)
        if key:
            check_screen(text, pids, stage)
            remote("send-text", r"\r" if key == "Enter" else key)
            stage = key
            time.sleep(0.2)
            text = remote("get-text").decode()
        if stage == "y" and "GNOME Save As" in text:
            time.sleep(0.9)
            text = remote("get-text").decode()
            tick = text.splitlines()[0]
        check_screen(text, pids, stage)
        if stage not in ("]", "x"):
            memory = re.search(r"(\d+) / \d+ MiB", text.splitlines()[9])
            if not memory:
                raise RuntimeError("Missing dedicated GPU memory reading")
            used = int(memory[1])
            if stage == "y":
                if before is None or before - used < 1024:
                    raise RuntimeError("Expected at least 1 GiB of VRAM to be freed")
            else:
                before = used
        frames.append(screenshot(remote))
        if key or i in (0, DURATION * FPS - 1):
            print(i, stage, text.splitlines()[9], text.splitlines()[19], flush=True)
        time.sleep(0.7)
    return frames


def capture_themes(remote, pids):
    frames = []

    def take(key, duration, theme=None, mode=None):
        if key:
            remote("send-key", key)
        for _ in range(30):
            time.sleep(0.10)
            text = remote("get-text").decode()
            if theme:
                if f"▌ {theme}  " not in text or f" {mode} │" not in text:
                    continue
            elif "\ue0b6Themes" in text:
                continue
            check_screen(text, pids, "themes")
            frames.append((screenshot(remote), key, duration))
            print(key or "start", theme or "", mode or "", flush=True)
            return
        raise RuntimeError(f"Missing preview: {key} {theme} {mode}")

    time.sleep(4)
    take(None, 950)
    for name, duration in THEMES:
        mode = "auto (off)" if name in ("mint light", "catppuccin latte") else "auto (on)"
        take("t" if name == "mint" else "down", duration, name, mode)
    for mode, duration in [("on", 380), ("off", 1100), ("auto (on)", 700)]:
        take("b", duration, THEMES[-1][0], mode)
    take("enter", 1400)
    return frames


def key_hint(frame, font, key, pressed, cols=COLS, colors=None):
    w, h = frame.size
    cell = h // ROWS
    if colors:
        color, bg = colors
        shadow = tuple((a + b) // 2 for a, b in zip(color, bg))
    else:
        bg, shadow = "#101620", "#6a839e"
        color = "#ff98ac" if key == "x" else "#ffdfa1"
    draw = ImageDraw.Draw(frame)
    draw.rectangle((w - 12 * w // cols, 0, w, cell + 9), bg)
    x, y = w - 6 * w // cols, cell // 2 + 3
    radius = max(cell, int(font.getlength(key) / 2) + 14)
    if key in "[]":
        # Show the rocker changing sides as the two GPUs swap places.
        offset = cell + 3 if key == "]" else -cell - 3
        other = x - offset
        draw.rounded_rectangle((other - cell, 0, other + cell, cell + 8), 6, "#24334a")
        draw.text((other, y), "[" if key == "]" else "]", "#a6bbd3", font=font, anchor="mm")
        x += offset
        color = "#78e2cf"
    depth = 3 if pressed else 0
    draw.rounded_rectangle((x - radius, 3, x + radius, cell + 8), 6, shadow)
    draw.rounded_rectangle((x - radius, depth, x + radius, cell + 5 + depth), 6, color)
    draw.text((x, y + depth), key, bg, font=font, anchor="mm")


def encode(frames, output):
    w, h = frames[0].size
    cell = h // ROWS
    font = ImageFont.truetype("MesloLGSNerdFontMono-Bold.ttf", int(cell * 0.92))
    # Replace the clock only, leading the action by two frames.
    changes = [second * FPS for second in KEYS] + [(DURATION - 2) * FPS]
    for start, end, key in zip(changes, changes[1:], KEYS.values()):
        for i in range(start - 2, end - 2):
            key_hint(frames[i], font, key, i == start)
    # Sample unblended pixels from both cards, the dialog and the final view.
    sample = Image.new("RGB", (w, h))
    for i, second in enumerate((0, 7, 11, 14)):
        tile = frames[second * FPS].resize((w // 2, h // 2), Image.Resampling.NEAREST)
        sample.paste(tile, (i % 2 * (w // 2), i // 2 * (h // 2)))
    palette = sample.quantize(256)
    images = [frame.quantize(palette=palette, dither=Image.Dither.NONE) for frame in frames]
    save_gif(images, output, 1000 // FPS, 3_000_000)


def save_gif(images, output, duration, limit, **options):
    w, h = images[0].size
    data = io.BytesIO()
    images[0].save(
        data,
        "GIF",
        save_all=True,
        append_images=images[1:],
        duration=duration,
        loop=0,
        optimize=True,
        **options,
    )
    size = data.tell()
    if size >= limit or Image.open(data).n_frames != len(images):
        raise RuntimeError(f"Check GIF size ({size} bytes) and frame cadence")
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_bytes(data.getvalue())
    print(f"{output}: {w}x{h}, {len(images)} frames, {size} bytes")


def theme_frames(frames):
    w, h = frames[0][0].size
    cw, ch = w // THEME_COLS, h // ROWS
    font = ImageFont.truetype("MesloLGSNerdFontMono-Bold.ttf", int(ch * 0.92))
    labels = {"down": "↓", "enter": "Enter"}

    def hint(frame, name, pressed=False):
        # The active Tasks tab gives us the theme's accent and ink.
        tab = frame.crop((13 * cw, 0, 23 * cw, ch))
        colors = [rgb for _, rgb in sorted(tab.getcolors(tab.width * ch), reverse=True)[:2]]
        image = frame.copy()
        key_hint(image, font, labels.get(name, name), pressed, THEME_COLS, colors)
        return image

    for i, (frame, key, duration) in enumerate(frames):
        if key:
            yield hint(frame, key, True), 100
            duration -= 100
        if key == "enter":
            yield hint(frame, key), 300
            yield frame, duration - 300
        else:
            following = frames[i + 1][1]
            lead = 250 if following != key else 0
            yield (hint(frame, key) if key else frame), duration - lead
            if lead:
                yield hint(frame, following), lead


def encode_themes(frames, output, wallpaper):
    images, delays = [], []
    method = Image.Quantize.MEDIANCUT
    if features.check_feature("libimagequant"):
        method = Image.Quantize.LIBIMAGEQUANT
    previous = None
    for frame, delay in theme_frames(frames):
        # Give changed pixels their own palette without re-dithering the wallpaper.
        if previous is None:
            image = frame.quantize(255, method=method)
        else:
            diff = ImageChops.difference(frame, previous).convert("L")
            same = diff.point(lambda n: 0 if n else 255, "1")
            changed = frame.copy()
            changed.paste(0, mask=same)
            image = changed.quantize(255, method=method)
            image.paste(255, mask=same)
            image.info["transparency"] = 255
        images.append(image)
        delays.append(delay)
        previous = frame

    notice = Path("/usr/share/licenses/hyprland/LICENSE")
    comment = b""
    if wallpaper.resolve() == WALLPAPER and notice.is_file():
        comment = b"Wallpaper: Hyprland wall2.png\n" + notice.read_bytes()
    save_gif(images, output, delays, 4_000_000, disposal=1, comment=comment)


def main():
    if sys.argv[1:2] == ["--worker"]:
        worker(sys.argv[2], *map(int, sys.argv[3:]))
        return
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("output", type=Path, nargs="?")
    parser.add_argument("--recording", choices=("gnome-save-as", "themes"), default="gnome-save-as")
    parser.add_argument("--wallpaper", type=Path, default=WALLPAPER)
    args = parser.parse_args()
    os.sched_setaffinity(0, {max(os.sched_getaffinity(0))})
    themes = args.recording == "themes"
    output = args.output or ROOT / "docs" / f"{args.recording}.gif"
    if themes and not args.wallpaper.is_file():
        parser.error(f"Wallpaper not found: {args.wallpaper}")
    os.nice(15 if themes else 5)
    build = ROOT / "target"
    build.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=None if themes else build) as tmp:
        env = {
            "HOME": tmp,
            "PATH": os.environ["PATH"],
            "TMPDIR": tmp,
            "XDG_RUNTIME_DIR": tmp,
            "LANG": "C.UTF-8",
            "CUDA_CACHE_DISABLE": "1",
            "DBUS_SESSION_BUS_ADDRESS": "unix:path=/dev/null",
        }
        work = Path(tmp)
        with (
            programs(work, env, THEME_APPS if themes else APPS) as pids,
            terminal(args.binary, work, env, args.wallpaper if themes else None) as remote,
        ):
            frames = capture_themes(remote, pids) if themes else capture(remote, pids)
    if themes:
        encode_themes(frames, output, args.wallpaper)
    else:
        encode(frames, output)


if __name__ == "__main__":
    main()
