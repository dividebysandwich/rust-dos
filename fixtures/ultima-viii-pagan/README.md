# Ultima VIII: Pagan (1994)

## Release and setup

GOG's release, unwrapped: the game's folder as GOG installs it, run
without GOG's DOSBox. `files.json` has the XXH3-128 of `U8.EXE` and
`U8.INI`.

- `--arg game=DIR` is the game's folder, which is C:. The run puts an
  overlay on it.

## Scene: second-run

    python fixtures/run.py \
        fixtures/ultima-viii-pagan/second-run.plan.json \
        --setup sbpro --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `U8.EXE`, twice, the first time from `[autoexec]`.
  Esc at 30 and 40 s skips the intro, `Avatar` and Enter at 62 s name a
  new game, Esc at 80 and 100 s skips the opening, Alt-X at 120 s opens
  the quit dialog and Y at 124 s answers it. At 130 s `U8` is typed at
  the prompt, and the same steps follow 130 s later, except that the
  quit dialog's yes is clicked at 254 s. The mouse is moved at 20, 50
  and 60 s after each start. Each click is a move, a press 200 ms later
  and a release 150 ms after that.
- **Setup:** `sbpro.conf`: GOG's settings (SVGA, 16 MB, EMS, a Sound
  Blaster Pro at 220h, IRQ 5, DMA 1), 100000 cycles, from 1995-04-11
  12:34:56. The picture comes from the VGA, checked at every stop.
- **What it reaches:** the INT 33h driver calling the game's event
  handler through IRQ 12 while the game runs in protected mode, then the
  shell's load after the game ends, and the same game started again. The
  driver takes INT 74h (F000:1600) at the first mouse event in protected
  mode, by 60 s in the first run. The named answers are `program`,
  `shell_idle`, `pic.imr`, `pic.irr` and `mouse.event_handler` of
  `/api/status`, and the interrupt table of `/api/ivt`. The picture at
  260 s shows whether the second run took the click: the prompt if it
  did, the quit dialog if not.
- **Limits:** the game isn't played past its first scene, and nothing is
  saved or loaded.

### Results

Build: the branch of #2632 at 5a5644e6, going by the commit that is
built into the program. The pictures show the intro at 20 and 150 s,
the name page at 60 and 190 s, the first scene at 120 and 250 s, the
quit dialog at 124 and 254 s, and the prompt at 130 and 260 s.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 20000 | 20000000000 | 1902927264 | `e9e3e8e691709536dec210414145b292` | `555d46015e377570acd428a4565fea1f` |
| 30000 | 30000000000 | 2901130669 | none | `555d46015e377570acd428a4565fea1f` |
| 40000 | 40000000000 | 3889597777 | none | `555d46015e377570acd428a4565fea1f` |
| 50000 | 50000000000 | 4888847227 | none | `555d46015e377570acd428a4565fea1f` |
| 60000 | 60000000000 | 5888097227 | `33bde15fa0c7bf3c8460e198a36974b3` | `7806b884eee6ec223744007db9ef3623` |
| 62000 | 62000000000 | 6087946102 | none | `7806b884eee6ec223744007db9ef3623` |
| 80000 | 80000000000 | 7876001464 | none | `7806b884eee6ec223744007db9ef3623` |
| 100000 | 100000000000 | 9870411129 | none | `7806b884eee6ec223744007db9ef3623` |
| 120000 | 120000000000 | 11864178498 | `752a4da7fd5ed149876775a6c33b371b` | `7806b884eee6ec223744007db9ef3623` |
| 124000 | 124000000000 | 12263622921 | `d8cf5261d6265d8ec363df143346a545` | `7806b884eee6ec223744007db9ef3623` |
| 130000 | 130000000010 | 12279043810 | `f8b86241924a8ad57891e5b73c366f22` | `e01caa79f304573f7713bab278476137` |
| 150000 | 150000000000 | 14160590461 | `e9e3e8e691709536dec210414145b292` | `555d46015e377570acd428a4565fea1f` |
| 160000 | 160000000000 | 15158778544 | none | `555d46015e377570acd428a4565fea1f` |
| 170000 | 170000000000 | 16147251946 | none | `555d46015e377570acd428a4565fea1f` |
| 180000 | 180000000000 | 17146501396 | none | `555d46015e377570acd428a4565fea1f` |
| 190000 | 190000000000 | 18145751396 | `33bde15fa0c7bf3c8460e198a36974b3` | `7806b884eee6ec223744007db9ef3623` |
| 192000 | 192000000000 | 18345600346 | none | `7806b884eee6ec223744007db9ef3623` |
| 210000 | 210000000000 | 20133942963 | none | `7806b884eee6ec223744007db9ef3623` |
| 230000 | 230000000000 | 22128353228 | none | `7806b884eee6ec223744007db9ef3623` |
| 250000 | 250000000000 | 24122152628 | `752a4da7fd5ed149876775a6c33b371b` | `7806b884eee6ec223744007db9ef3623` |
| 254000 | 254000000000 | 24521613252 | `d8cf5261d6265d8ec363df143346a545` | `7806b884eee6ec223744007db9ef3623` |
| 260000 | 260000000010 | 24590125887 | `f8b86241924a8ad57891e5b73c366f22` | `e01caa79f304573f7713bab278476137` |

Main at f4c8e5f1 gives the same times, instruction counts, pictures
and answers up to 124 s. From 130 to 180 s its answers differ in INT
74h alone, which stays at the driver's F000:1600 after the shell's
load, where the branch gives it back to the BIOS's F000:11A0, and the
pictures and instruction counts stay the same. After the second
run's mouse move at 180 s, IRQ 12 is requested and masked on main
(`pic.irr` `["00","10"]`, `pic.imr` `["00","FF"]` from 190 s), and the
game gets no mouse events: at 250 s its pointer is still in the
corner, and at 260 s the quit dialog is still up. Its rows from 130 s:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 130000 | 130000000010 | 12279043810 | `f8b86241924a8ad57891e5b73c366f22` | `6389d3434d552dc53278755258950e0e` |
| 150000 | 150000000000 | 14160590461 | `e9e3e8e691709536dec210414145b292` | `bf8f774cac0c6f624d365c1cb06e9bb8` |
| 160000 | 160000000000 | 15158778544 | none | `bf8f774cac0c6f624d365c1cb06e9bb8` |
| 170000 | 170000000000 | 16147251946 | none | `bf8f774cac0c6f624d365c1cb06e9bb8` |
| 180000 | 180000000000 | 17146501396 | none | `bf8f774cac0c6f624d365c1cb06e9bb8` |
| 190000 | 190000000000 | 18145751796 | `33bde15fa0c7bf3c8460e198a36974b3` | `9b867be5229480c7a1171a3befc1fd5b` |
| 192000 | 192000000000 | 18345601146 | none | `9b867be5229480c7a1171a3befc1fd5b` |
| 210000 | 210000000000 | 20133943763 | none | `9b867be5229480c7a1171a3befc1fd5b` |
| 230000 | 230000000000 | 22128354028 | none | `9b867be5229480c7a1171a3befc1fd5b` |
| 250000 | 250000000000 | 24122153428 | `70d386f2fcd92191e430f50668dd42ec` | `9b867be5229480c7a1171a3befc1fd5b` |
| 254000 | 254000000000 | 24521614052 | `d871a886793a1a9bfb605dc50c6b3c82` | `9b867be5229480c7a1171a3befc1fd5b` |
| 260000 | 260000000000 | 25120665643 | `d871a886793a1a9bfb605dc50c6b3c82` | `9b867be5229480c7a1171a3befc1fd5b` |
