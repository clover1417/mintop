"""Check the installed command in a real Unix pseudo-terminal, including restoration."""

import os
import pty
import select
import subprocess
import sys
import termios
import time


def smoke(command):
    report = subprocess.check_output([*command, "--once"], timeout=45)
    if b"CPU  " not in report or b"RAM  " not in report:
        raise RuntimeError("Incomplete --once output")
    master, slave = pty.openpty()
    try:
        subprocess.run(["stty", "rows", "24", "cols", "80"], stdin=slave, check=True)
        before = termios.tcgetattr(slave)
        env = dict(os.environ, TERM="xterm-256color", LANG="C.UTF-8")
        app = subprocess.Popen(command, stdin=slave, stdout=slave, stderr=slave, env=env)

        def wait_for(*markers):
            end = time.monotonic() + 30
            output = bytearray()
            while time.monotonic() < end:
                if all(marker in output for marker in markers):
                    return
                if select.select([master], [], [], 0.25)[0]:
                    output.extend(os.read(master, 65536))
                elif app.poll() is not None:
                    break
            raise RuntimeError(f"Terminal did not show {markers}")

        try:
            wait_for(b"Applications", b"Quit")
            os.write(master, b" ")
            wait_for(b"PAUSED")
            os.write(master, b"q")
            wait_for(b"\x1b[?1049l")
            if app.wait(timeout=15) or termios.tcgetattr(slave) != before:
                raise RuntimeError("Unclean terminal exit")
        finally:
            if app.poll() is None:
                app.kill()
                app.wait()
    finally:
        os.close(master)
        os.close(slave)
    print("Passed: --once, interactive Tasks, pause, quit and terminal restoration")


if __name__ == "__main__":
    smoke(sys.argv[1:])
