"""Run a Linux mintop build in a disposable Debian 12 nocloud guest."""

import argparse
import hashlib
import re
import tempfile
import time
from pathlib import Path

import pexpect
import pyte

PROFILES = {
    "single": (1, 1, 0),
    "dual": (4, 2, 2),
    "arm64": (2, 1, 1),
    "many": (16, 4, 1),
}


def drive(path):
    return str(path.resolve(strict=True)).replace(",", ",,")


class Screen(pyte.Screen):
    def select_graphic_rendition(self, *args, **kw):
        if not kw:
            super().select_graphic_rendition(*args)


def run(options, directory):
    kind = options.profile
    cpu, sockets, adapters = PROFILES[kind]
    arm = kind == "arm64"
    source = options.binary.read_bytes()
    payload = directory / "payload.raw"
    data = source + bytes(-len(source) % 512)
    if options.checks:
        checks = options.checks.read_bytes()
        offset = len(data) // 512
        data += checks + bytes(-len(checks) % 512)
    payload.write_bytes(data)
    args = [
        "-nodefaults",
        "-display",
        "none",
        "-no-reboot",
        "-serial",
        "stdio",
        "-monitor",
        "none",
        "-m",
        "768M",
        "-smp",
        f"cpus={cpu},sockets={sockets},cores={cpu // sockets},threads=1",
        "-drive",
        f"file={drive(options.image)},format=qcow2,if=virtio,snapshot=on",
        "-drive",
        f"file={drive(payload)},format=raw,if=virtio,readonly=on",
    ]
    if arm:
        args += [
            "-machine",
            "virt,gic-version=3",
            "-cpu",
            "cortex-a72",
            "-accel",
            "tcg,thread=multi",
            "-drive",
            f"if=pflash,unit=0,format=raw,readonly=on,file={drive(options.efi)}",
            "-drive",
            f"if=pflash,unit=1,format=raw,snapshot=on,file={drive(options.vars)}",
        ]
    elif options.tcg:
        args += ["-machine", "q35", "-cpu", "max", "-accel", "tcg,thread=single"]
    else:
        args += ["-machine", "q35", "-cpu", "host", "-accel", "kvm"]
    for _ in range(adapters):
        args += ["-device", "virtio-gpu-pci"]
    if kind != "single":
        args += [
            "-netdev",
            "user,id=net0,restrict=on",
            "-device",
            "virtio-net-pci,netdev=net0",
        ]
    cmd = "qemu-system-aarch64" if arm else "qemu-system-x86_64"
    print("Debian 12 nocloud, QEMU full-system guest:", kind, flush=True)
    print(
        "CPU:",
        cpu,
        "sockets:",
        sockets,
        "Virtio GPUs:",
        adapters,
        "accelerator:",
        "TCG" if arm or options.tcg else "KVM",
        flush=True,
    )
    p = pexpect.spawn(cmd, args, timeout=480, encoding=None, echo=False)

    failed = []

    def check(ok, label):
        print(("PASS " if ok else "FAIL ") + label, flush=True)
        if not ok:
            failed.append(label)

    def send(s):
        p.send(s.encode() + b"\r")

    def sh(s, show=True):
        send(s)
        p.expect_exact(b"vm# ", timeout=60)
        out = p.before.decode(errors="replace").replace("\r", "").strip()
        if show:
            print(out, flush=True)
        return out

    screen = Screen(80, 24)
    stream = pyte.ByteStream(screen)

    def frame(key="", seconds=0.5, until=None):
        if key:
            p.send(key.encode())
        end = time.monotonic() + seconds * (2 if arm else 1)
        while time.monotonic() < end:
            try:
                b = p.read_nonblocking(
                    65536, timeout=min(0.1, max(0, end - time.monotonic()))
                )
            except pexpect.TIMEOUT:
                if until and until in "\n".join(screen.display):
                    break
                continue
            stream.feed(b)
        out = "\n".join(line.rstrip() for line in screen.display)
        if options.frames:
            print(repr(key), out, sep="\n")
        return out

    try:
        p.expect_exact(b"login: ")
        send("root")
        p.expect(rb"root@[^#\n]+# ")
        send(
            "unset PROMPT_COMMAND; bind 'set enable-bracketed-paste off'; stty rows 24 cols 80 -echo; export TERM=xterm-256color LANG=C.UTF-8; PS1='vm# '"
        )
        p.expect_exact(b"vm# '")
        p.expect_exact(b"vm# ")
        sh(
            "uname -mrv; id nobody; cat /sys/devices/system/cpu/online; cat /sys/devices/system/cpu/cpu[0-9]*/topology/physical_package_id | sort | uniq -c; ls /sys/class/drm; lsblk -dn -o NAME,SIZE,RO"
        )
        sh(
            f"head -c {len(source)} /dev/vdb >/tmp/mintop; chmod 755 /tmp/mintop; cp /bin/sleep /tmp/longworker-name-testing-v2"
        )
        sha = sh("sha256sum /tmp/mintop")
        check(hashlib.sha256(source).hexdigest() in sha, "exact release SHA-256")
        if adapters:
            sh("exec 8</dev/dri/renderD128; cat /proc/$$/fdinfo/8")
        report = sh("runuser -u nobody -- /tmp/mintop --once")
        check(f"CPU  {cpu} logical" in report, "online CPU count")
        check(report.count("Package ") == sockets, "socket groups match guest sysfs")
        check(
            len(re.findall(r"^GPU \d+ ", report, re.MULTILINE)) == adapters,
            "DRM device count",
        )
        if adapters:
            check(
                report.count("No per-process counters reported") == adapters,
                "missing GPU telemetry is distinct from zero clients",
            )
        else:
            check("No adapters reported" in report, "no adapters in --once")
        check("Disk  vda" in report and "Disk  vdb" in report, "virtio disks visible")
        check(("Net   " in report) == (kind != "single"), "network availability")
        if kind == "single":
            busy = sh(
                'yes >/dev/null & load=$!; sleep .3; runuser -u nobody -- /tmp/mintop --once; kill "$load"; wait "$load" 2>/dev/null || :'
            )
            value = re.search(r"CPU  1 logical  ([0-9.]+)%", busy)
            check(
                value is not None and 75 <= float(value[1]) <= 100,
                "busy guest CPU reading matches sustained single-thread load",
            )
        if cpu >= 4:
            sh(
                "dmesg -n 1; echo 0 >/sys/devices/system/cpu/cpu1/online; cat /sys/devices/system/cpu/online"
            )
            hot = sh("runuser -u nobody -- /tmp/mintop --once")
            check(
                f"CPU  {cpu - 1} logical" in hot, "sparse CPU IDs after CPU 1 offline"
            )
            sh("echo 1 >/sys/devices/system/cpu/cpu1/online")
        worker = sh(
            "runuser -u nobody -- /tmp/longworker-name-testing-v2 180 </dev/null >/dev/null 2>&1 & sleep 0.6; grep -l '^longworker-name' /proc/[0-9]*/comm 2>/dev/null"
        )
        check("/comm" in worker, "disposable worker is running")
        send("runuser -u nobody -- /tmp/mintop")
        out = frame("", 9, "Applications")
        check(
            "Tasks" in out and "Applications" in out and "Quit" in out,
            "80x24 task view under unprivileged account",
        )
        if not adapters:
            check("VRAM" not in out, "no phantom VRAM columns")
        out = frame("2", 3, "Storage")
        check(
            "System" in out and "CPU" in out and "Applications" not in out,
            "System page",
        )
        if kind == "single":
            check("No active network interfaces" in out, "explicit empty network state")
        if kind == "many":
            out = frame("\x1b[F", 3, "Network")
            check(
                "Network" in out and "Scroll" in out,
                "System scroll reaches networking on large machines",
            )
        out = frame("3", 3, "GPU Applications" if adapters else "No GPU")
        if not adapters:
            check("No GPU reported" in out, "empty GPU page")
        if adapters >= 2:
            out = frame("]", 3, "GPU 2/2")
            check("GPU 2/2" in out, "second GPU selection")
            out = frame("3", 0.6)
            check("GPU 2/2" not in out, "all GPUs restored")
        out = frame("1 ", 3, "PAUSED")
        check("PAUSED" in out, "pause")
        out = frame(" ", 3, "LIVE")
        check("LIVE" in out, "resume")
        out = frame("/testing\r", 1)
        check("1 / 1" in out, "search long executable in Apps")
        out = frame("\t", 1)
        check("1 / 1" in out, "same search when switching to PIDs")
        frame("2", 0.5)
        out = frame("1", 0.8)
        check("1 / 1" in out and "Processes" in out, "PID filter survives System visit")
        out = frame("\r", 0.8)
        check("longworker-name-testing-v2" in out, "inspect filtered process")
        if "longworker-name-testing-v2" in out:
            out = frame("x", 0.5)
            check("Confirm" in out, "confirmation before ending test child")
            out = frame("n", 0.5)
            check("longworker-name-testing-v2" in out, "cancel preserves inspection")
            out = frame("xy", 2.5)
            check("Request sent to 1/1" in out, "end owned test child")
        frame("\x1b", 0.3)
        frame("?", 0.4)
        out = frame("?", 0.4)
        check("Applications" in out or "Processes" in out, "return from help")
        p.send(b"q")
        p.expect_exact(b"vm# ", timeout=40)
        check(b"\x1b[?1049l" in p.before, "clean terminal exit")
        ended = sh(
            "if ! grep -q '^longworker-name' /proc/[0-9]*/comm 2>/dev/null; then echo 'child gone'; fi"
        )
        check("child gone" in ended, "worker no longer present in guest procfs")
        if options.checks:
            sh(
                f"dd if=/dev/vdb bs=512 skip={offset} status=none | head -c {len(checks)} >/tmp/checks; chmod 755 /tmp/checks"
            )
            check(
                hashlib.sha256(checks).hexdigest() in sh("sha256sum /tmp/checks"),
                "exact test binary SHA-256",
            )
            # A real non-loopback peer with no route out of the guest.
            sh(
                "ip netns add peer && ip link add v0 type veth peer name v1 && "
                "ip link set v1 netns peer && ip addr add 192.0.2.2/24 dev v0 && "
                "ip link set v0 up && ip -n peer addr add 192.0.2.1/24 dev v1 && "
                "ip -n peer link set v1 up"
            )
            sh(
                "ip netns exec peer python3 -c 'import socket; "
                's=socket.create_server(("192.0.2.1",39188)); '
                'exec("for _ in range(2):\\n c,_=s.accept(); '
                "c.sendall(c.recv(32768,socket.MSG_WAITALL)); c.close()\")' "
                "</dev/null >/tmp/peer.log 2>&1 &"
            )
            result = sh(
                "MINTOP_TEST_PEER=192.0.2.1:39188 /tmp/checks --include-ignored "
                "--test-threads=1 --nocapture actions:: network:: config::elevated; "
                "echo checks=$?; cat /tmp/peer.log"
            )
            check(
                "checks=0" in result and "short_tcp PID" in result and "6391" in result,
                "root UDP, short flows, sendfile, loopback, cleanup and process actions",
            )
        sh("stty size; echo VM_DONE")
        send("systemctl poweroff")
        p.expect(pexpect.EOF, timeout=100)
        print("Summary:", len(failed), "failures:", ", ".join(failed), flush=True)
    finally:
        p.close(force=True)
    return bool(failed)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("profile", choices=PROFILES)
    parser.add_argument(
        "binary", type=Path, help="Linux executable built for this profile"
    )
    parser.add_argument(
        "image", type=Path, help="Debian 12 nocloud qcow2 image for this profile"
    )
    parser.add_argument("--checks", type=Path, help="Rust tests built for the guest")
    parser.add_argument("--tcg", action="store_true", help="use TCG without KVM")
    parser.add_argument("--efi", type=Path, help="AArch64 EDK2 firmware")
    parser.add_argument(
        "--vars", type=Path, help="AArch64 EDK2 variable store template"
    )
    parser.add_argument(
        "--frames",
        action="store_true",
        help="print the decoded 80x24 terminal after every key",
    )
    options = parser.parse_args()
    if options.profile == "arm64" and not (options.efi and options.vars):
        parser.error("arm64 requires --efi and --vars")
    with tempfile.TemporaryDirectory(prefix="mintop-guest-") as directory:
        return run(options, Path(directory))


if __name__ == "__main__":
    raise SystemExit(main())
