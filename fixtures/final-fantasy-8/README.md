# Final Fantasy VIII (PC, US)

## Release and setup

The 1999 US PC release by Square and Eidos, on five discs: an install
disc and four play discs. The game's own version is unknown, and no
patch is applied. The install disc's setup installed it on the
emulator's built-in Windows 98 SE, into
`C:\Program Files\Square Soft, Inc\FINAL FANTASY VIII`. The game was
then started once from that folder, which left `ff8input.cfg` beside
it, and the files the game writes as it runs (`app.log`, `temp.fi`,
`temp.fl`, `temp.fs`) were deleted from the copy. `files.json` has the
XXH3-128 of `FF8.exe`, of `binkw32.dll`, which plays the films, of
`ff8input.cfg`, of the `REGISTRY.REG` at the root of C:, and of disc 1's
CUE sheet and its one track.

- `--arg game=DIR` is that C: drive. The run puts an overlay on it.
- `--arg disc=FILE` is disc 1's CUE sheet, which is D:. The game reads
  its films and fields from it.

## Scene: infirmary

    python fixtures/run.py fixtures/final-fantasy-8/infirmary.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `FF8` from `[autoexec]`. The Square logos, the
  opening credits and the title film play. At about 197 s the film ends
  on the game's logo, which stays for about a minute; the plan waits
  for that picture (`title`, the same on both builds below). 2 s later
  x skips to the title menu, and the plan waits for the code that the
  menu runs each frame (`menu`, at 004A1AA2 in `FF8.exe`, which the
  logos, the films and the credits don't run). A picture can't mark
  the menu: its art and glyphs are textures, which #4141 draws with
  other shades. At `menu`+2 s Up moves the hand from Continue to New
  Game, and at `menu`+3 s x starts a new game. The opening film plays,
  and the first field, the infirmary, is up at `menu`+207 s. Dr.
  Kadowaki's question, with the hand at its first answer, is on the
  screen from `menu`+222 s to the last stop at `menu`+282 s.
- **Setup:** `voodoo3.conf`: the built-in Windows 98 SE, a Voodoo3
  drawn in software (checked at every stop), `pentium_ii`, 128 MB, the
  installed drive as C: with an overlay, and disc 1 as D:. 150000
  cycles, from 1999-09-09 12:00:00.
- **What it reaches:** Direct3D's `DrawIndexedPrimitive` on the
  Voodoo3's Direct3D HAL, with 8-bit textures in video memory whose
  palettes have DDPCAPS_ALPHA and entries of alpha 0x7F, keyed with
  COLORKEYENABLE, and palettes that the game changes each frame
  (#4080, #4138). The title menu's and the dialog's hand cursor is
  such a keyed texture. The films play through Bink.
- **Limits:** no answer is chosen, and nothing is saved or loaded. The
  field's stops count from `menu`, so a build that loads the opening
  film or the infirmary much later reaches them at another point of
  the scene; the shots show where it was.

### Results

Builds: main at fb87b4594 and the branch of #4141 at 5a26976b8, release
builds. Their instruction counts, named answers and wait times are the
same at every stop, and so are their pictures at `title`+2 s (the
logo) and `menu`+102 s (the opening film). The other pictures differ in
the textured parts, as #4141 says. The branch's:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 2000 | 2000000003 | 280501743 | none | `db1ddbd0a23a45c19c47ac66899f753a` |
| title+2000 | 199410000010 | 2317254994 | `c9b22e33ed6e17562ef15733601e4e91` | `f2c54b08a66673db434410b4f24d2014` |
| menu+2000 | 208010000003 | 2996393724 | `0eda944e9a6ab55edcea7e2cab8fe8fb` | `cb865cdd1ba51b7a2a6e81bd5f6e85eb` |
| menu+3000 | 209010000003 | 3146389106 | `8874043cb02d3824ac2c3a923f0831d9` | `e50562f08a9135ce99a1ddbf89d33c47` |
| menu+102000 | 308010000003 | 17431863894 | `432ac5e5427f2bd228c8b56c6d57e5c3` | `5222f5a785a53e2e734f7ba385d736fa` |
| menu+207000 | 413010000010 | 32074898495 | `4eaee4c6b2ba72e189e0a0c7e0d41fa7` | `e9ee88f41533b919bdc440cdc86ff936` |
| menu+222000 | 428010000003 | 33286351624 | `e6b83ad824003ffe03b8811c2cbca00a` | `62bb31a5b5076e63ea22f96f2f0b0de1` |
| menu+252000 | 458010000003 | 35717782768 | `59b97f54a2e7050a91b5fee67a9cbb56` | `264b6603406179a46f56a54d02d5447f` |
| menu+282000 | 488010000003 | 38148971157 | `b94230ce4150eb841a8f1872781fae76` | `0e6b35a81a57efc34cdaaf03e9666cb6` |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| title | wait_frame | 197410000010 | 2310346562 | 195400 |
| menu | wait_address | 206010000003 | 2696400981 | 6519 |

## Scene: infirmary on the ToadForce

    python fixtures/run.py fixtures/final-fantasy-8/infirmary-toadforce.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** the infirmary scene's stops and input, on the
  ToadForce. Its own plan, as the ToadForce draws the game's logo with
  other shades than the Voodoo3, so the `title` wait has the
  ToadForce's picture. The film reaches the logo 80 ms sooner than on
  the Voodoo3.
- **Setup:** `toadforce.conf`: `voodoo3.conf` with the ToadForce for
  the Voodoo3, drawn in software (checked at every stop).
- **What it reaches:** the ToadForce's Direct3D HAL with the same
  8-bit textures in video memory. `/api/win32/ddraw`'s `copies` count
  the HAL's copies of textures and the palettes it writes for textures
  sampled in place (#940).

### Results

Builds: #940's branch at 1309436c0 and its first commit, 785aff16f,
which adds only the counters to main at b9349da20, release builds. Their
instruction counts, pictures and wait times are the same at every stop.
The named answers differ only in `copies`: at the last stop the first
commit has made 363,239 copies of 95,220,531,200 bytes, and the branch
none, with 28 palettes. The branch's:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 2000 | 2000000003 | 280530853 | none | `dc182329a2a6c837c2bb9a94f0b3ebee` |
| title+2000 | 199330000010 | 2311904504 | `93739fc088fca1a1e92dd8c4da1abb3b` | `6126d65a9f87dfd30853ad94a7bcbd0a` |
| menu+2000 | 207930000003 | 2991032012 | `0e05b6492d30dc1098b6881b5c17a5c6` | `daba100ab84cdfc9a9b14132cfb6eb46` |
| menu+3000 | 208930000003 | 3141027394 | `a4be37dfd1134ab8fcb02803a0776e48` | `fccf13aafc439732bdee22703917f3cf` |
| menu+102000 | 307930000003 | 17426502282 | `432ac5e5427f2bd228c8b56c6d57e5c3` | `8f645c24ae7c6e362a8f052eefe2d921` |
| menu+207000 | 412930000010 | 32069525480 | `5f1c387625a5b52777baff48ce64aa48` | `d18ff31c98dccf92513d241bf3bd6041` |
| menu+222000 | 427930000003 | 33280990568 | `0a59e6b56db4188d0ec0f77cde611ba8` | `3773b8749bc9d2e936b0f8a2eccfe64a` |
| menu+252000 | 457930000003 | 35712423943 | `a827f0798dc481c9ee7bb513b8b73aa8` | `231f6224a4de218319c05bf43caea0dd` |
| menu+282000 | 487930000003 | 38143615676 | `025c8d4eb19e98dd4d16738f7599c2a8` | `c0c14877e3b416e84db3e27c78e58834` |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| title | wait_frame | 197330000010 | 2304998545 | 195320 |
| menu | wait_address | 205930000003 | 2691039157 | 6519 |

## Scene: config

    python fixtures/run.py fixtures/final-fantasy-8/config.plan.json \
        --setup config --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** the game's configuration program, `FF8Config.exe`,
  from `[autoexec]`. Its arguments are those above, and
  `config.files.json` checks the program in place of the game's files.
  The plan clicks the Graphics tab at 10 s and OK at 12 s, starts the
  program again from the prompt at 15 s, and clicks the sheet's close
  box at 25 s. The program looks for the game's disc before it shows
  its window.
- **Setup:** `config.conf`: the built-in Windows 98 SE on an 800x600
  desktop, `svga_toadforce` drawn in software, `pentium_ii`, 128 MB, with
  every Win32 call in the log. 150000 cycles, from 1999-09-09 12:00:00.
- **What it reaches:** a modal PropertySheetA without an owner, ended
  with OK and with the close box (#5036). The program writes its
  settings and ends with ExitProcess(0) both times.
- **Limits:** no setting is changed.

### Results

On Windows with `52b20a49528a14e1c5e00656864d1f0aeb790876`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 10000 | 10000000010 | 150361040 | `9e142220ceb42f14643b81a1c1fbfc04` | `a7cf06f386dcc6aa41517cfe663091f0` |
| 12000 | 12000000010 | 150373964 | `49de92fd3fa136cffdd1b0fff7a1a9ef` | `a7cf06f386dcc6aa41517cfe663091f0` |
| 15000 | 15000000010 | 150587917 | `9be95d0951183ce4602abb59ceb11507` | `07d0be198ce93c26407db8e854f4ed70` |
| 25000 | 25000000010 | 300954810 | `9e142220ceb42f14643b81a1c1fbfc04` | `29cad506efeccbe25771cfaecaa81f7f` |
| 28000 | 28000000010 | 301167833 | `9be95d0951183ce4602abb59ceb11507` | `07d0be198ce93c26407db8e854f4ed70` |

Main at `407b0836ce4cd70521e170bf944a919af574272f` gives the same
pictures and named answers at every stop.
