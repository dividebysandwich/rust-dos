# Lemmings Paintball (Windows CD)

## Stock installer

This scene uses the unpatched disc containing Lemmings Paintball and
Lemmings for Windows 95. The edition number is not known. Use the CUE
and its companion BIN, identified by XXH3-128 in `files.json`.

```sh
python fixtures/run.py fixtures/lemmings-paintball/setup.plan.json \
    --setup s3 --exe RUST-DOS --work WORK --name NAME \
    --arg empty=EMPTY_C --arg disc=PAINTBALL.CUE
```

`EMPTY_C` is an empty directory supplied by the runner as C: with a
private overlay. The original CD is read-only on D:. The scene runs
`D:\LEMBALL\SETUP.EXE` directly from DOS. It uses built-in Windows 98 SE,
an S3 Trio, a Pentium II and 64 MB of memory, at 100000 cycles and a
fixed start time. It stops at 16 seconds and presses nothing. It checks
installer startup, not the rest of the wizard.

Read the three counts in the emulator log. The control build
`15f8786dd` has the same runtime source as main at `2580568e1`. Its
first LZCopy returns 28,672 and the second returns -4. The picture
shows setup initialization Error 104. At `a32f2ac94`, the calls
return 28,672 and 628,224. A third returns 23,216, and InstallShield
shows the welcome page.

| Build | Emulated time (ns) | Instructions | Picture (XXH3-128) |
| --- | ---: | ---: | --- |
| `15f8786dd` | 16000000010 | 49107 | `55de1c19388ea58d9ae0eeb3b14b310d` |
| `a32f2ac94` | 16000000000 | 1597435438 | `56b15fdac56cbc94c8015967a2a821a5` |

## Two players on LAN

Install the stock game from the same disc in built-in Windows to
`C:\GAMES\LEMBALL`. The installed `LEMBALL.EXE` identifies this scene
by its XXH3-128, `44c5e09f16241afbd98a2f7d5d2eff12`.

Make two private copies of the installed drive. Run `LEMBALL.EXE
/noanim` from its installed directory on each with the original CD
mounted read-only. Use built-in Windows 98 SE, S3, Pentium II, 64 MiB,
a 640x480 16-bit desktop, 80000 cycles and null audio. Join both
emulators to one room on a relay bound to `127.0.0.1`. Disable online
play and IPX. Give each emulator a distinct MAC address, for example
`02:00:5e:10:20:01` and `02:00:5e:10:20:02`.

1. On both guests, click Network Play and then Start LAN. Type a
   different player name on each. Confirm one name, then the other
   once the first guest is looking for players.
2. Both opponents should appear in the lobby. Click the opponent's
   row on each guest. Both should show the objective for Lemming Hood
   and His Merry Lems. Click OK on the first guest to enter.
3. Wait until both teams have landed. On each guest, press `1` and
   click open ground to move the team. Pause the match on one guest
   with `P` and check for the pause menu on both screens. Resume from
   the guest that paused, then pause from the other guest and check
   that the pause reaches its peer.
4. Repeat from power-on with the name confirmations and first match
   actions in the reverse order.

These are live runs because the two network threads run independently.
The main runtime `97a2b3211` exits after name confirmation at absent
`WSAAsyncGetHostByName`. At `90c529eb3` both run orders reach the match.
The log shows a complete 607-byte discovery datagram, followed by
traffic on the match socket. `/api/net` gives relay frame counts.
