# What was expected of win98-texture-load.c

Written before the program was compiled or run.

rust-dos (main e3b3cfaa) refuses a Load between levels of different
sizes with D3DERR_TEXTURE_LOAD_FAILED (887602D5) and copies nothing, as
Wine does. So on rust-dos, cases 1, 2, 4, 6 and 7 are expected to
return 887602D5 and leave every pixel of the destination at 1234, and
cases 3 and 5 to return 0 and copy the pattern (case 5: the 64x64 level
only; the source's second level has no level to go to).

On Windows 98 SE there is no guess that is better than another. Two
outcomes would explain Leadfoot's menus, where the game loads the 32x32
level of a texture into a 64x64 one:

- Load copies a smaller source into the destination: into its top left
  corner (32,0 and 63,63 stay 1234), or stretched (0,0 and 1,0 both
  8000, 63,63 is 83FF).
- Load fails as rust-dos's does, and the game's menus would be wrong on
  Windows too, unless a later Load fills that texture.
