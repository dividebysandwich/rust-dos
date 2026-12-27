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
11:52 in the first quarter.

### Results

On the branch of #5439 at `9aadc8376`, the Voodoo3 counter rises from
13,329,295 to 16,494,132 triangles in the 12 emulated seconds from jump ball
to the first possession. The log shows calls to `GLIDE3X._grDrawTriangle@12`
and `GLIDE3X._grAADrawTriangle@24`.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 1000 | 1000000006 | 146250727 | none | `858df860f2b55aaf9ee0c3649ec3c522` |
| title+13440 | 166930000002 | 39427602275 | `0fe3475c4c06dcb5ed7bb6312a3ae06e` | `60924e074ac5758669f4ffd2f9f2e666` |
| title+17440 | 170930000002 | 40258641303 | `61ddd3ac8309b0c657a95d73409f0bea` | `6248e0e20ddf04866bea94109a6f3639` |
| title+21440 | 174930000002 | 40968568146 | `ad2379408ce6990cf38c8480c0cec330` | `5a53fd829c9c3737ddcc21e5d71cb787` |
| arena+20840 | 218388187134 | 50198926105 | `068e164512c35f7ec353bcc5d3340342` | `4dd407f8812e720ca7ff84b76ec0e8c1` |
| arena+69840 | 267384396430 | 59140111674 | `37918e9142e2d8ce363f12d6eb3bdb75` | `bae0f5e3b7dec9eabb53ca5b0af7faf4` |
| arena+79840 | 277380000002 | 61103706020 | `e868adccbd59e018f3716e94871957b3` | `9f846effd0e7918966f28c1bb0083212` |
| arena+91840 | 289380000002 | 63721556220 | `b848beca0ca5be4f70dd879eb3fe7966` | `e235d6d27dc2e2cbd2a06ad3a1c814e6` |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| title | wait_frame | 153490000002 | 37110152137 | 152479 |
| arena | wait_frame | 197540000002 | 45551150106 | 22359 |
