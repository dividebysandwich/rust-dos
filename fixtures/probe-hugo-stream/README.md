# Hugo: Wild River: a short sound after a looping one

The game, left alone in its mine, ends with a page fault at 346016B9 in
SFX32DIRX.DLL about 30 s after the level starts. This probe shows that it
does so on Windows 98 SE too, and that the game fix `hugo-stream-loop`
(`src/game_fixes.rs`) keeps it running there.

`hugostrm.c` starts the game from its CD as its debugger, presses Enter in
the menu after 60 s, and then touches nothing. It logs each exception, and
each sound as the game starts it: the slot that takes it, its length, how
far it was read after the first two fills, and the loop flag that the
slot's last sound left. Build it with OpenWatcom:

    wcl386 -bt=nt -l=nt_win -fe=hugostrm.exe hugostrm.c

The CD is the Finnish release, Hugo Classic 4. The program finds the code
by its address, so it runs with that release's SFX32DIRX.DLL only (its
SHA-256 is in the fix's comment).

## Results

| Log | System | Result |
|---|---|---|
| `results-win98se-86box.txt` | Windows 98 SE, DirectX 7, Sound Blaster, in 86Box | page fault 95 s after the start |
| `results-win98se-86box-fix.txt` | the same, with the fix's bytes written over the DLL's in memory | still running after 660 s |
| `results-rust-dos.txt` | rust-dos's built-in Windows, from its debug server | page fault after the last line |

Three more boots without the fix ended as the first did, with the same
sounds. The built-in Windows has no debug events, so a script read the same
values there at the same address.

The times in rust-dos's log are the machine's, from power-on. From the
level's start (the first streamed sound) both logs have the same sounds
with the same lengths, positions and flags.

The last sound isn't in the logs, as the fault comes in its first fills.
Before it, slot 1 played the mine's cart, which loops, so its flag was
still 1.

With the fix, the sound that faulted plays and the level goes on to its
end. That log's program had `fix` set to 1 as it was built, as the
machine's start passed it no arguments.
