# Worms 2 (1997)

The European multilingual rerelease CD, installed with its own setup
under the built-in Windows 98 SE. Select the full installation with
22 kHz speech and keep the installer-created files and registry. The
front end reports file version 1.0.1.7. The match executable reports no
file version.

- `--arg game=DIR` is the installed C: drive, with `Team17\Worms2`
  and `REGISTRY.REG`.
- `--arg installed=INSTALLED_C` is a default install of the same CD
  to `C:\TEAM17\WORMS2` in built-in Windows (game version unknown).
- `--arg disc=FILE` is the original CUE sheet, with its BIN beside it.
  The runner mounts it read-only as D:.

## Scene: match-return

    python fixtures/run.py fixtures/worms-2/match-return.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

The plan starts `Frontend.exe`, clicks Quick Game against the
computer, and lets the match run. Escape opens the in-match menu. The
plan selects Stop the game and confirms Yes. Back in the front end it
moves the pointer to the center of the menu. The original issue,
#3443, leaves the cursor hidden there after `worms2.exe` exits.

The machine is built-in Windows 98 SE, a Voodoo3 drawn in software,
and a Pentium II with 64 MB of RAM at 60,000 cycles, starting on
June 1, 1999 at noon.

On both `d8778aae4` and `538efeea8`, the match calls
`ShowCursor(FALSE)` twice, gets `-1` and `-2`, and exits with code 0.
The pointer is visible at the first front-end stop. After the match
it is missing on `d8778aae4` and visible on `538efeea8`. The last
frame differs by the 105 pixels of the restored pointer. The decoded
frames' XXH3-128 hashes are:

| Stop | Main `d8778aae4` | Fix `538efeea8` |
|---|---|---|
| Front end (10 s) | `699422a8b5976cb796e61f785520142b` | `699422a8b5976cb796e61f785520142b` |
| Match (75 s) | `d20d37c58d2c56c1473e37c7abb58cfb` | `d20d37c58d2c56c1473e37c7abb58cfb` |
| Front end after the match (101 s) | `63e20e3060bcacc2ed64ebadd15936f8` | `bd071326409902612f834f063480699b` |

## Scene: offline-winsock

```sh
python fixtures/run.py fixtures/worms-2/offline-winsock.plan.json \
    --setup voodoo3-offline --exe RUST-DOS --work WORK --name NAME \
    --arg installed=INSTALLED_C --arg disc=ORIGINAL_CUE
```

The scene starts `FRONTEND.EXE` in built-in Windows 98 SE with software
Voodoo3, Pentium II, 64 MiB and 80000 cycles. The `voodoo3-offline`
setup leaves the network off. It opens Network Play without a room
and stops before attempting any connection. The frontend checks for
CD audio on startup. The log shows two successful calls to
`WSAStartup`, one unavailable UDP socket, and successful `gethostname`
and `gethostbyname` calls. The screen shows `127.0.0.1`. The
checks are listed in `offline-winsock.files.json`.

The main runtime `97a2b3211` gives these counts and picture hashes;
the Winsock room branch runtime `90c529eb3` gives the same results.

| Emulated time (ns) | Instructions | Picture (XXH3-128) |
| ---: | ---: | --- |
| 12000000012 | 1560341 | `699422a8b5976cb796e61f785520142b` |
| 15000000012 | 2038464 | `90b15ee6c43b976913e4f8f1afa6922e` |
