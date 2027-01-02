# Tarmanian Tactics (1999)

`first-battle.plan.json` starts the game from power-on: the window with its
settings, the maker's film, the title, New, the opening film, the talk
between the characters and the first battle, where it picks the hero. The
clicks after the talk zoom the view in.

The game is an installed copy (`--arg game=FOLDER`) of the English version
with the wrappers that came with it. Its release and patches are unknown,
and `files.json` names the files. It draws through `IDirect3DDevice2`. It
reads the place of its files from the registry, which the configurations
write with REGEDIT, as its setup would. `voodoo3.conf` and `toadforce.conf`
draw with Direct3D on those cards, in software, and `toadforce-gl.conf` on a
ToadForce whose renderer is OpenGL: its pictures are the host GPU's, so
their hashes hold on one host only.

What to look for:

- `opening-film`: a picture of the film. With `SetDIBitsToDevice` failing for
  the film player's band, the title's menu stays there.
- `battle` and `hero`: the ground has its texture, grass and earth. Lit by
  Direct3D 7's rules it is nearly white (#5755).
- `battle` and `hero`: the characters, the birds and the trees have their
  colours. Their vertices are lit, with normals that are no numbers
  (`fixtures/probe-d3d-nan-normals`). In `toadforce-gl` they were black
  (#5812).
- `logo-film`: white. The Indeo codec doesn't decode the tiles of this film.

Results of the build of 0d68f7f59, with the first 16 digits of the SHA-256
of the picture's pixels as RGB bytes:

| Setup | Stop | Instructions | Pixels |
|---|---|---|---|
| `toadforce` | `battle` | 10,141,915,913 | 3738dc61c4efe91c |
| `toadforce` | `hero` | 10,645,843,696 | 7419af1b48612e89 |
| `voodoo3` | `battle` | 10,316,762,608 | 8038e996f66bb0d0 |
| `voodoo3` | `hero` | 10,828,950,126 | 81f572348972dd25 |
| `toadforce-gl` | `battle` | 10,141,915,853 | 228 pixels differ from `toadforce`, 5 of them by more than 17 |
| `toadforce-gl` | `hero` | 10,645,843,636 | 229 pixels differ from `toadforce`, 5 of them by more than 17 |

The `toadforce-gl` rows are from an NVIDIA card.
