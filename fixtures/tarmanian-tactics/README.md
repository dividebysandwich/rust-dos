# Tarmanian Tactics (1999)

`first-battle.plan.json` starts the game from power-on: the window with its
settings, the maker's film, the title, New, the opening film, the talk
between the characters and the first battle, where it picks the hero. The
clicks after the talk zoom the view in.

The game is an installed copy (`--arg game=FOLDER`) with the wrappers that
came with it. It reads the place of its files from the registry, which the
configurations write with REGEDIT, as its setup would. `voodoo3.conf` and
`toadforce.conf` draw with Direct3D on those cards, in software, and
`toadforce-gl.conf` on a ToadForce whose renderer is OpenGL: its pictures
are the host GPU's, so their hashes hold on one host only.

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
