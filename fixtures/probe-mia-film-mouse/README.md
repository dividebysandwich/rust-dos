# M.I.A.: Missing in Action: the mouse during a campaign's film

With the official patch 1.02, the game can stop with a page fault at
4CBA43 in MIAREL.EXE when the mouse is used while Mission Briefing plays
the campaign's film. This probe shows that it does so on Windows 98 SE
too, so the fault is the game's. The game fix `mia-skipped-film`
(`src/game_fixes.rs`) says what goes wrong.

`miaesc.c` starts the game as its debugger, skips the four opening films
with Esc, opens the folder, clicks Mission Briefing, presses Esc 200 to
600 ms after the click, and clicks once more 6 seconds later. It logs each
exception that isn't a breakpoint, and ends the game after 100 seconds.
Each delay runs three times, each in a new start of the game. Build it
with OpenWatcom:

    wcl386 -bt=nt -l=nt_win -fe=miaesc.exe miaesc.c

It needs the installed game with the patch in `C:\MIA`, its registry keys
in `C:\MIA.REG` and the first CD in the drive. Three files whose names
`tools/guest_probe.py` can't write are put there as `LONG1` to `LONG3`,
and the program renames them.

## Results

`results-win98se-86box.txt`: Windows 98 SE, DirectX 7 and a Voodoo3 in
86Box. 13 of the 27 starts end with the page fault, always at 4CBA43 and
always with the address 6569726Ah: all those with Esc 300, 350, 400 or 450
ms after the click, and one of three with 500 ms. The other 14 still ran
after 100 seconds. The walk reads 8 bytes past the event's pointer to the
next one, and that pointer is the text "brie" here: a string has taken the
freed event's memory.
