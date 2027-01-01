"""Send keys to a DOS guest in 86Box that runs SERKEY.COM (serkey.asm).

    python keys.py PIPE STEP...

PIPE is the named pipe 86Box gives the guest's COM1, such as
\\\\.\\pipe\\86Box\\keys. A STEP is a key's name, held for 80 ms, or NAME:MS
to hold it for MS milliseconds, wait:MS, or shot:PID:FILE for a picture of
the window of the 86Box process PID (tools/window_shot.py). Windows hosts
only. Nothing is typed on the host's desktop.
"""

import pathlib
import subprocess
import sys
import time

CODES = {
    "esc": (0x01,),
    "enter": (0x1C,),
    "space": (0x39,),
    "p": (0x19,),
    "up": (0xE0, 0x48),
    "down": (0xE0, 0x50),
}
SHOT = pathlib.Path(__file__).resolve().parents[2] / "tools" / "window_shot.py"


def main(pipe, steps):
    with open(pipe, "r+b", buffering=0) as com1:

        def send(byte):
            com1.write(bytes([byte]))
            time.sleep(0.02)

        for step in steps:
            name, _, value = step.partition(":")
            if name == "wait":
                time.sleep(int(value) / 1000)
            elif name == "shot":
                pid, _, out = value.partition(":")
                subprocess.run([sys.executable, str(SHOT), pid, "shot", out], check=True)
            else:
                for byte in CODES[name]:
                    send(byte)
                time.sleep(int(value or 80) / 1000)
                for byte in CODES[name]:
                    send(byte if byte == 0xE0 else byte | 0x80)
                time.sleep(0.15)


if __name__ == "__main__":
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    main(sys.argv[1], sys.argv[2:])
