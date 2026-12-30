"""Record a Linux mintop release in Xvfb. Needs Kitty with kitten @ screenshot,
MesloLGS Nerd Font Mono, Pillow, CUDA and a second, integrated GPU.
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

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[1]
FILTER = "mint-demo"
COLS, ROWS = 74, 28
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


def worker(name):
    if name == "GNOME Save As":
        for child in CHILDREN:
            if os.fork() == 0:
                name = child
                break
    signal.alarm(200)
    c.CDLL(None).prctl(15, name.encode(), 0, 0, 0)
    ram, vram, busy = (APPS | CHILDREN)[name]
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
def programs(work, env):
    # The shared executable name makes the filter independent of the displayed names.
    exe = work / FILTER
    shutil.copy(sys.executable, exe)
    jobs, pids = [], {}
    try:
        for name in APPS:
            job = subprocess.Popen(
                [exe, "-B", __file__, "--worker", name],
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
def terminal(binary, work, env):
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
        f"initial_window_width={COLS}c",
        f"initial_window_height={ROWS}c",
        "font_family=MesloLGS Nerd Font Mono",
        "font_size=15",
        "background=#101620",
        "shell_integration=disabled",
        "update_check_interval=0",
    ]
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
    if len(lines) != ROWS or not re.match(r"^  \U000f032a  mintop +\ue0b61 ", lines[0]):
        raise RuntimeError("Unexpected header or visible host")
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
        column = "CPU" if not stage else "VRAM"
        if f"{column} \uf433" not in lines[18]:
            raise RuntimeError("Unexpected sort")
    visible = []
    for row in lines[19:-1]:
        if not row.strip():
            continue
        task = re.fullmatch(
            r"[ ▌╰\ueab4\ueab6]+[\uf1b2\uf013] +(\w+(?: \w+)*) +(\(3\)|\d+) +[ .\d%<~MiBG-]+[┃│]?", row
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
    if stage == "y":
        if set(visible) != APPS.keys() - GROUP or "Request sent to 3/3 processes" not in text:
            raise RuntimeError("The group did not exit cleanly")
    elif stage in ("", "v"):
        if set(visible) != APPS.keys() or (visible[0] == "GNOME Save As") != bool(stage):
            raise RuntimeError("VRAM sort must bring GNOME Save As to the top")
    elif set(visible[1:4]) != GROUP or visible[0] != "GNOME Save As" or len(visible) != 8:
        raise RuntimeError("Expected an expanded GNOME Save As group")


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
        png = remote("screenshot")
        frames.append(Image.open(io.BytesIO(png)).convert("RGB"))
        if key or i in (0, DURATION * FPS - 1):
            print(i, stage, text.splitlines()[9], text.splitlines()[19], flush=True)
        time.sleep(0.7)
    return frames


def encode(frames, output):
    w, h = frames[0].size
    cell = h // ROWS
    font = ImageFont.truetype("MesloLGSNerdFontMono-Bold.ttf", int(cell * 0.92))
    # Replace the clock only, leading the action by two frames.
    changes = [second * FPS for second in KEYS] + [(DURATION - 2) * FPS]
    for start, end, key in zip(changes, changes[1:], KEYS.values()):
        for i in range(start - 2, end - 2):
            draw = ImageDraw.Draw(frames[i])
            draw.rectangle((w - 12 * w // COLS, 0, w, cell + 9), "#101620")
            x, y = w - 6 * w // COLS, cell // 2 + 3
            radius = max(cell, int(font.getlength(key) / 2) + 14)
            color = "#ff98ac" if key == "x" else "#ffdfa1"
            if key in "[]":
                # Show the rocker changing sides as the two GPUs swap places.
                offset = cell + 3 if key == "]" else -cell - 3
                other = x - offset
                draw.rounded_rectangle((other - cell, 0, other + cell, cell + 8), 6, "#24334a")
                draw.text((other, y), "[" if key == "]" else "]", "#a6bbd3", font=font, anchor="mm")
                x += offset
                color = "#78e2cf"
            depth = 3 if i == start else 0
            draw.rounded_rectangle((x - radius, 3, x + radius, cell + 8), 6, "#6a839e")
            draw.rounded_rectangle((x - radius, depth, x + radius, cell + 5 + depth), 6, color)
            draw.text((x, y + depth), key, "#101620", font=font, anchor="mm")
    # Sample unblended pixels from both cards, the dialog and the final view.
    sample = Image.new("RGB", (w, h))
    for i, second in enumerate((0, 7, 11, 14)):
        tile = frames[second * FPS].resize((w // 2, h // 2), Image.Resampling.NEAREST)
        sample.paste(tile, (i % 2 * (w // 2), i // 2 * (h // 2)))
    palette = sample.quantize(256)
    images = [frame.quantize(palette=palette, dither=Image.Dither.NONE) for frame in frames]
    data = io.BytesIO()
    images[0].save(
        data, "GIF", save_all=True, append_images=images[1:], duration=1000 // FPS, loop=0, optimize=True
    )
    size = data.tell()
    if size >= 3_000_000 or Image.open(data).n_frames != len(images):
        raise RuntimeError(f"Check GIF size ({size} bytes) and frame cadence")
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_bytes(data.getvalue())
    print(f"{output}: {w}x{h}, {len(images)} frames, {size} bytes")


def main():
    if sys.argv[1:2] == ["--worker"]:
        worker(sys.argv[2])
        return
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("output", type=Path, nargs="?", default=ROOT / "docs/gnome-save-as.gif")
    args = parser.parse_args()
    os.sched_setaffinity(0, {max(os.sched_getaffinity(0))})
    os.nice(5)
    build = ROOT / "target"
    build.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=build) as tmp:
        env = {
            "HOME": tmp,
            "PATH": os.environ["PATH"],
            "TMPDIR": tmp,
            "XDG_RUNTIME_DIR": tmp,
            "LANG": "C.UTF-8",
            "CUDA_CACHE_DISABLE": "1",
            "DBUS_SESSION_BUS_ADDRESS": "unix:path=/dev/null",
        }
        with programs(Path(tmp), env) as pids, terminal(args.binary, Path(tmp), env) as remote:
            frames = capture(remote, pids)
    encode(frames, args.output)


if __name__ == "__main__":
    main()
