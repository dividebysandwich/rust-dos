# Deer Hunter 3: The Legend Continues (retail CD)

The cursor scene uses version 1.0, installed from the original CD.
Choose Full Install at the default path. No optional runtime is
needed. Supply the guest C: folder from the fresh install as `game`
and the original raw Mode 2 CD image as `disc`. The plan takes an
overlay of C:, leaving the supplied installation unchanged. Do not
start the game before making the fixture's input folder.

The `voodoo3` setup uses built-in Windows 98 SE, a Pentium II, 64 MB
and a Voodoo3 with its software renderer. The plan accepts the
game's hardware acceleration prompt, waits for the main menu, then
moves the pointer onto the menu background at a fixed time.

On main `94c89ea8f`, the hand is drawn inside a black 32×32 tile at
both menu stops. The game keys its hand with magenta. A corrected
startup shows the same hand without the tile. The hash of the
unchanged hardware-acceleration prompt is
`b2440804321af3682e49ea866af3e3b4` (XXH3-128).
