# Deer Hunter 3: The Legend Continues (retail CD)

The cursor scene uses version 1.0, installed from the original CD.
Choose Full Install at the default path. No optional runtime is
needed. Supply the guest C: folder from the fresh install as `game`
and the original raw Mode 2 CD image with its `.iso` suffix as
`disc`. It has 2352-byte sectors, not converted 2048-byte sectors.
The plan takes an overlay of C:, leaving the supplied installation
unchanged. Do not start the game before making the input folder.

The `voodoo3` setup uses built-in Windows 98 SE, a Pentium II, 64 MB
and a Voodoo3 with its software renderer. The plan accepts the
game's hardware acceleration prompt, waits for the main menu, then
moves the pointer onto the menu background at a fixed time.

On main `dc7da15f1`, the hand is drawn inside a black 32×32 tile at
both menu stops. Build `d12f13715` draws the same hand without the
tile. The measurements below are from both builds at equal emulated
times. The picture hashes are XXH3-128.

| Stop (ms) | Main `dc7da15f1` | Fixed `d12f13715` |
|---|---|---|
| 12000 | `b2440804321af3682e49ea866af3e3b4` | `b2440804321af3682e49ea866af3e3b4` |
| 42000 | `cf41d749e1d28310e4d4e656c18ee224` | `d0ca31a89d6db2e72d938a95325e7d85` |
| 43000 | `f5c685e32c35343a260f650f78927d0c` | `05e98d4f337a7e3a7689ceb386975fc4` |
