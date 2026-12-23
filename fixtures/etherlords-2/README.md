# Etherlords II (2003)

The Strategy First release, installed from its first disc with its own
setup under the built-in Windows 98 SE, with the installer's MSXML 3.

- `--arg game=DIR` is the installed C: drive: `Program Files\Strategy
  First\Etherlords II`, `WINDOWS\SYSTEM\msxml3.dll` and `REGISTRY.REG`.

The machine is built-in Windows 98 SE with a ToadForce drawn in
software, a Pentium III and 256 MB of RAM at 150,000 cycles, starting on
October 1, 2003 at noon. The game needs #3911 to start.

## Scene: startup

    python fixtures/run.py fixtures/etherlords-2/startup.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

The plan starts `Etherlords2.exe` from the prompt, with no disc in the
drive, and takes a shot at 30, 60, 120, 180 and 240 s. The game loads
its resources through MSXML 3, then asks for its first disc in a
message box, which the plan leaves open.

The game's network thread calls `select` in a loop. On `5e45efb19`
(#3911) its socket is INVALID_SOCKET, as the built-in WSOCK32 makes no
socket out of a LAN room, and each call fails at once. On `853da3e9a`
(the same with #3916's first commit) it has a socket, and each call
waits for its timeout:

| | `5e45efb19` | `853da3e9a` |
|---|---|---|
| `WSOCK32.select` calls in 240 s | 1,239,405,988 | 238,890 |
| Message box shown by | 180 s | 120 s |

The shots at 30, 60, 180 and 240 s are the same in both runs: the
prompt, then the message box on the desktop. At 120 s the first run
still shows the prompt and the second the message box. The game loads
sooner because its spinning thread no longer takes the processor from
the one that loads.

Since #4155 the desktop is on the screen from one second after the start,
so the shots at 30 and 60 s show it in place of the prompt.
