# The word in front of malloc's block, on Windows 98 SE

What the four bytes in front of a block of MSVCRT's malloc hold.
MechCommander 2 reads them as the flags of a card that isn't in its list
of cards, VIDCARD.CSV: the list has 185 lines, 1A04h bytes, and the flag
800h, LowEndCard, makes the game draw everything itself (#4665).

`mallochd.c` takes the block as the game does, with a file open, for lists
of 183 to 187 lines (`table`), and looks again once the file is closed
(`closed`). It does so on a new heap, among 64 blocks in use, among as many
with every second one freed, and in the place of a larger freed block. Then
it takes blocks of other sizes from malloc and from HeapAlloc.

`build.sh` builds both programs with MinGW-w64. Put MALLOCHD.EXE in
`C:\PRB` and run it there. It writes `C:\PRB\PRB.TXT`.

- `results-win98se-86box.txt`: Windows 98 SE (4.10.2222) in 86Box. Windows
  loads its own MSVCRT.DLL, the one named in the log, also with the one
  that the game installs beside the program.
- `results-rust-dos.txt`: the built-in Windows 98 SE.

On Windows 98 SE a block of this size comes from the system's heap, whose
header is in front of it: A0000000h, the size, and 2 when the block before
it is free. For the game's list that is A0001A14h or A0001A16h, with 800h
set in each case. The built-in Windows keeps no header there, so the word
is whatever is in front of the block. In this probe it is 0.

## The game itself

`cardflag.c` runs beside the game (`Mc2Rel.exe` 00,1,6,2522) and logs what
it made of the card, every 5 s, to `C:\FLAGS.TXT`. It only reads the
game's memory.

`results-game-win98se-86box.txt` has the last line of two runs, at the
game's intro or menu, on Windows 98 SE with DirectX 8.0a in 86Box with a
Voodoo 3 (3dfx's driver 4.11.01.1151). The first has the game's
VIDCARD.CSV. In the second, the Voodoo 3's line (121A, 0005) is taken out
of it, so that the card isn't in the list:

- The card's place is 5 with the line and -1 without it.
- Without it the word in front of the list is A00019E4h, as `mallochd.c`
  has for a list of 184 lines, with 800h set.
- With the line the device that the game draws with is an object of
  DirectX, above 80000000h. Without it, it is one in the game's own
  memory: the game has dropped the Direct3D device and draws everything
  itself. Its pictures then come a few times a second, without the card's
  dither.

On the built-in Windows, the debugger showed the same in the game with the
ToadForce, 10DE:0171, on main at 6a0aa8613: its place in the list is -1 and
its device is one in the game's own memory. As the game read the flags, the
word in front of the list was 036F3F30h, part of another block, which has
800h set too.
