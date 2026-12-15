# Buckmasters Deer Hunting (WizardWorks, 2000)

The scenes use the release on two CDs, installed from CD 1. The game's
program, `Buckmasters Deer Hunting.exe`, is version 10.0.0.0 (its
version resource and the CD's `DATA.TAG`), 1,458,176 bytes, linked on
2000-06-13, and the same file on both CDs. No patch for the game is
known: the CD's README points only to the game's Internet Update and to
the publishers' sites, and none was found.

Install it as `docs/compatibility.md` says: CD 1's InstallShield setup,
the Full install into its default folder. Supply the guest C: folder
from that install as `game` and CD 2's CUE sheet as `disc`. The plans
take an overlay of C:, so the supplied install stays as it is. Delete
`Home\Hunter.cfg` if the game has been played: the scenes start with no
hunter.

The `voodoo3` setup is the built-in Windows 98 SE on a Pentium II with
128 MB and a Voodoo3 with its software renderer, at a 640x480 desktop
(`win32_desktop=640x480`). There the game's window keeps the frame of
the caption it takes off, as on Windows 98 SE
(`../probe-ddraw-fullscreen-frame`), and without the game fix
`buckmasters-frame` every click lands 24 pixels above and 5 to the left
of the pointer.

- `credits.plan.json` clicks Credits on the main menu at 45 s and takes
  a picture 10 s later.
- `quick-hunt.plan.json` clicks Quick-Hunt at 45 s and takes a picture
  20 s later.

Results, with picture hashes in XXH3-128, from main `d9a4b5337` and
the branch's build at `0312752b4`:

| Scene, picture | Main | With the fix |
|---|---|---|
| both, `menu` | `24b7553aff1202cd8ccdd457a9be7013` | `7f9c8a4f7bee100934808b6fdcdbb059` |
| credits, `credits` | Help, `2e1c76ade8cd223c161c79b2e57115f7` | Credits, `4282bdcb696f4742e006b6143cf26589` |
| quick-hunt, `quick-hunt` | Sponsors, `6b82ca0e9cfc5cad2d43a7d07aec36a4` | the hunter screen, `14b2dbe2bcd232e3df49a441c379613e` |

The two menus differ only in the game's own pointer, the hand it draws
where it thinks the mouse is, in the box from 320,216 to 348,270. The
pointer rests at the screen's centre. On main the game draws the hand 24
pixels above and 5 to the left of it, at the same offset as the clicks;
with the fix it draws the hand at the pointer. The log of the branch's
runs has the fix's `[game fix] buckmasters-frame` line, and main's has
none.
