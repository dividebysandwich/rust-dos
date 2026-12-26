# NBA Live 2000

## Release and setup

English retail CD, volume `NBA2000`, with `NBAWIN.EXE` file version
1.0.0.4. Mount the original BlindWrite descriptor with its data file
beside it. Run `D:\AUTORUN.EXE` in built-in Windows 98 SE, choose the
Typical install and the default destination, and choose Register Later.
The installer sees the built-in DirectX version and skips its own.
Start `NBAWIN.EXE` once on a Voodoo3 with a Pentium II and 128 MB.
Proceed from the title to Controller Setup, open Config, and accept
the default controls. Keep that C: folder once `NBA2000.INI` and
`DEVCFGS.INI` have been written. The fixture checks both files.

- `--arg installed=DIR` is the C: folder from setup, with
  `Program Files\EA SPORTS\NBA Live 2000` under it. The runner makes a
  writable copy.
- `--arg disc=FILE` is the original `.b6t` descriptor, with the
  `.b6i` beside it. The runner mounts it read-only as D:.

## Scene: opening

```sh
python fixtures/run.py fixtures/nba-live-2000/opening.plan.json \
    --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
    --arg installed=DIR --arg disc=FILE
```

The scene starts `NBAWIN.EXE` from power-on and waits for the title
after the opening movie. The wait starts at 1 s and has 600 s to find
the title, since the time before it rests on the Windows clock. The NBA
notice before the movie stays 11.5 s on the built-in Windows, whose
`GetTickCount` starts 13.58 s after boot as on Windows 98 SE, and 55.5 s
with a count that starts at 0. The menus' background animates with the
game's clock, so a menu's pictures change when that clock does. The
three clicks that accept the default Knicks vs. Spurs lineup are timed
from the title. After the last click the plan waits for the first
picture of the arena, drawn through built-in `GLIDE3X.DLL` once the
arena has loaded, and times the arena opening, the Enter at tip-off and
the jump ball from it. The plan uses a Voodoo3 in software, a Pentium
II, 128 MB, and 250000 cycles/ms, starting at `2000-01-03 12:00:00`. Its
answers hold the card's triangle count after setup culling
(`video.voodoo.triangles`). The last stop shows the first possession at
11:53 in the first quarter.

### Results

On `c7ec70f92`, the Voodoo3 counter rises from 13,357,404 to 16,458,353
triangles in the 12 emulated seconds from jump ball to the first
possession. The log shows calls to `GLIDE3X._grDrawTriangle@12` and
`GLIDE3X._grAADrawTriangle@24`.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 1000 | 1000000006 | 146057335 | none | `c6772e7a9b3cd47bd44a6364bb56d857` |
| title+13440 | 165840000002 | 39165055824 | `b683d13684d83c6945e503bafe533d86` | `3fe6d6699b702a130da3d28bafba70be` |
| title+17440 | 169840000002 | 39993931675 | `335737782fb94b6dfdb542be3a788113` | `45d8aa07bbd6f817c9fd43e90cad6407` |
| title+21440 | 173846179294 | 40705031783 | `799447a5f73dc46ef7c0a4fe15d32468` | `56ea872f216cffd03215b16f94b26eb6` |
| arena+20840 | 217841000002 | 50060211354 | `f4b18bcef58e72f629f8adcf8da7c522` | `d39aedc8748e77d6abea331cbf980a1d` |
| arena+69840 | 266850559178 | 58993197466 | `15f7bb2a6d1058fc588339d053e0732c` | `f3a697750e0caf41e295c4a87297c5af` |
| arena+79840 | 276841000002 | 61002396423 | `443a4803dff2fb2a0640be0d62a9d5b7` | `a190537ed81afcfd22f326fab8dd1290` |
| arena+91840 | 288841000002 | 63509899493 | `3e56153ed34d9f5de624b11cca3016c7` | `73751c4799f4ed02585506c4aef0849d` |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| title | wait_frame | 152400000002 | 36840518239 | 151389 |
| arena | wait_frame | 197001350926 | 45422170280 | 22921 |
