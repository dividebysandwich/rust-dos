# Ultima VII Part Two: Serpent Isle (GOG)

## Release and setup

The release is GOG's "Ultima 7 - Serpent Isle + The Silver Seed" (game
id 1207662633), without GOG's DOSBox and support files. `files.json` has
the XXH3-128 of the game's programs and settings, and of everything in
`STATIC`. It leaves out `GAMEDAT`, and whether the intro and the menu
depend on that folder isn't known.

`SERPENT.CFG` holds the sound settings, so it can be different in
another install, and the run is then refused. GOG's file sets the music
to a Sound Blaster's FM chip at 388, and the digital sound to port 220,
IRQ 7 and DMA 1.

- `--arg game=DIR` is the game's folder, which is C: in the machine.

## Scene: start

    python fixtures/run.py fixtures/serpent-isle/start.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `SERPENT.COM`, whose only input is Esc at 50 s. The
  stops are from 10 to 70 s.
- **Setup:** `voodoo3.conf`, which turns on the built-in Windows 98 SE
  though the game is a DOS program, with a Voodoo3 drawn in software
  (checked at every stop), 16 MB, no EMS, and an SB16 and a GUS. The
  game's folder is C: with an overlay. 14000 cycles, from 1995-04-11
  12:34:56.
- **What it reaches:** DOS loading EXE files with the built-in Windows
  on. `MAINMENU.EXE`, `INTRO.EXE` and `MAINMENU.EXE` again are started
  in this order, going by the emulator's log (`EXEC AH=4B`, `AL=00`).
  EXEC loads each with `load_child`, which calls `win32::prepare` for
  every file that starts with `MZ`. `prepare` logs nothing for them.
  Both files are plain DOS EXE files. The named answer `program` is
  `INTRO.EXE` from 10 to 50 s and `MAINMENU.EXE` at 60 and 70 s.
- **Limits:** no Windows program starts, and neither EXE file has a
  Windows or OS/2 part. The game itself (`SI.EXE`) isn't started.

### Results

Build: main at bed989ed, going by the commit that is built into the
program. The log saved with the build shows all 22 of the workspace's
packages compiled from one checkout, and none reused. Two runs gave the
same results, with the runner at 51554a18, which sets
`RUST_DOS_VOODOO_THREADS` to `0`. The pictures show the intro at 10, 30
and 45 s, and the menu at 60 and 70 s.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 10000 | 10000002535 | 108887832 | `5232086482a352775795f9053cfb182c` | `869185eeada5b7d29949214d51e5c3ec` |
| 30000 | 30000000035 | 355329778 | `e4977922ff4809336a9cb3cbc8e5b234` | `869185eeada5b7d29949214d51e5c3ec` |
| 45000 | 45000000035 | 551372015 | `c945b85cbf0d7a7b40c40a181b879835` | `869185eeada5b7d29949214d51e5c3ec` |
| 50000 | 50000000035 | 617339772 | none | `869185eeada5b7d29949214d51e5c3ec` |
| 60000 | 60000000035 | 721177461 | `c561fcda74ebb47325543ece43c76d6d` | `15129d96a11bb3c00b2da9b7ac7f48ac` |
| 70000 | 70000000035 | 820590958 | `c561fcda74ebb47325543ece43c76d6d` | `15129d96a11bb3c00b2da9b7ac7f48ac` |

Build: #2894 at b939a63e, which charges the accesses to video memory at
the card's bus speed (#2885), going by the commit that is built into the
program, with its `cargo -v` log checked by `tools/build_origin.py`. The
Voodoo3's writes in mode 13h take its bus time, so the same emulated
time holds about 4% fewer instructions. At 45 s the intro's face shows
another frame of its animation; the other pictures and all named answers
are the same, and Esc reaches the program at 50.08 s on both builds.
Main at 4fb6dfc2 gave the results of bed989ed above.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 10000 | 10000001821 | 106918694 | `5232086482a352775795f9053cfb182c` | `869185eeada5b7d29949214d51e5c3ec` |
| 30000 | 30000000035 | 349441562 | `e4977922ff4809336a9cb3cbc8e5b234` | `869185eeada5b7d29949214d51e5c3ec` |
| 45000 | 45000000035 | 541285329 | `cd85e88d71879bcdb43bdf6b387073b7` | `869185eeada5b7d29949214d51e5c3ec` |
| 50000 | 50000000035 | 605909170 | none | `869185eeada5b7d29949214d51e5c3ec` |
| 60000 | 60000003607 | 704031084 | `c561fcda74ebb47325543ece43c76d6d` | `15129d96a11bb3c00b2da9b7ac7f48ac` |
| 70000 | 70000000464 | 789035571 | `c561fcda74ebb47325543ece43c76d6d` | `15129d96a11bb3c00b2da9b7ac7f48ac` |

## Scene: walk

    python fixtures/run.py fixtures/serpent-isle/walk.plan.json \
        --setup dos --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `SERPENT.COM` from power-on. Esc, down at 50 s and
  up at 50.1 s, ends the intro. On the menu, a click at 62 s opens the
  new game's screen, the name "Avatar" is typed a letter at a time from
  68 s, Enter at 70 s, and a click on Journey Onward at 72 s. A left
  click every 3 s from 90 to 129 s goes through the talk on the ship.
  From 133 s the right button, which walks, is held for 3 s at a time
  with the pointer east, south, west, north and south-east of the
  Avatar, and the last stop is at 152.5 s.
- **Setup:** `dos.conf`: plain DOS, the default machine (`svga`, checked
  at every stop), 16 MB, no EMS, and an SB16 and a GUS. The game's
  folder is C: with an overlay. 14000 cycles, from 1995-04-11 12:34:56.
- **What it reaches:** `INTRO.EXE`, `MAINMENU.EXE` and the game itself,
  `SI.EXE`, from 85 s (the named answer `program`), in mode 13h
  throughout. The game opens on the ship with the first line of its talk
  at 85 s, and the walk moves the view in each of the five directions
  (the pictures from 136.2 s on all differ).
- **Limits:** the input is at fixed times, with no waits. The named
  answers are the same at every stop from 85 s: `program` stays
  `SI.EXE`, `video.mode` stays 19 (13h), and `activity.flips` is 0 at
  every stop of the run. Only the pictures show the walk.

### Results

Build: main at dbd336288. One run, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 10000 | 10000000035 | 100640708 | `5232086482a352775795f9053cfb182c` | `49e3413a9874887ea2641d903647c5d0` | 32768 |
| 20000 | 20000000035 | 198492791 | `c740a1518955150c8d3e4f358e45c8a1` | `49e3413a9874887ea2641d903647c5d0` | 32767 |
| 30000 | 30000000035 | 332887291 | `5f9417523f04acea4383669346c46016` | `49e3413a9874887ea2641d903647c5d0` | 22643 |
| 45000 | 45000000035 | 511615625 | `1994acc55c6f98890a35824381dcf493` | `49e3413a9874887ea2641d903647c5d0` | 21647 |
| 50000 | 50000000035 | 572207841 | none | `49e3413a9874887ea2641d903647c5d0` | 21763 |
| 50100 | 50100000035 | 572784468 | none | `6bb36d121dfa52befc1f4a64584aad32` | 10463 |
| 60000 | 60000005678 | 660482606 | `c561fcda74ebb47325543ece43c76d6d` | `6bb36d121dfa52befc1f4a64584aad32` | 5017 |
| 62000 | 62000000035 | 672440072 | none | `6bb36d121dfa52befc1f4a64584aad32` | 5201 |
| 62100 | 62100005107 | 673044346 | none | `6bb36d121dfa52befc1f4a64584aad32` | 3388 |
| 62200 | 62200000178 | 673643519 | none | `6bb36d121dfa52befc1f4a64584aad32` | 3292 |
| 62350 | 62350000035 | 674490472 | none | `6bb36d121dfa52befc1f4a64584aad32` | 5253 |
| 68000 | 68000001678 | 706080709 | none | `6bb36d121dfa52befc1f4a64584aad32` | 11089 |
| 70000 | 70000000035 | 719035089 | none | `6bb36d121dfa52befc1f4a64584aad32` | 11860 |
| 70100 | 70100000035 | 719669155 | none | `6bb36d121dfa52befc1f4a64584aad32` | 4407 |
| 71000 | 71000000035 | 725596794 | `26dd82e6ea17b73de46ffdba87157a5b` | `6bb36d121dfa52befc1f4a64584aad32` | 6368 |
| 72000 | 72000005321 | 732162906 | none | `6bb36d121dfa52befc1f4a64584aad32` | 5679 |
| 72100 | 72100000035 | 732819362 | none | `6bb36d121dfa52befc1f4a64584aad32` | 1634 |
| 72200 | 72200000035 | 733437701 | none | `6bb36d121dfa52befc1f4a64584aad32` | 889 |
| 72350 | 72350001821 | 734422058 | none | `6bb36d121dfa52befc1f4a64584aad32` | 4013 |
| 85000 | 85000000035 | 866036501 | `37c71af054e67bff54c1a50f4c78e959` | `00aa1bb073989a941ab6109371479a46` | 32767 |
| 90000 | 90000000035 | 934822985 | none | `00aa1bb073989a941ab6109371479a46` | 3599 |
| 90100 | 90100000035 | 936219417 | none | `00aa1bb073989a941ab6109371479a46` | 1 |
| 90200 | 90200000035 | 937617803 | none | `00aa1bb073989a941ab6109371479a46` | 0 |
| 90350 | 90350000035 | 939717593 | none | `00aa1bb073989a941ab6109371479a46` | 0 |
| 93000 | 93000000035 | 976313049 | none | `00aa1bb073989a941ab6109371479a46` | 264 |
| 93100 | 93100000035 | 977697406 | none | `00aa1bb073989a941ab6109371479a46` | 106 |
| 93200 | 93200000035 | 979085052 | none | `00aa1bb073989a941ab6109371479a46` | 103 |
| 93350 | 93350000035 | 981184852 | none | `00aa1bb073989a941ab6109371479a46` | 6 |
| 96000 | 96000000035 | 1016837670 | none | `00aa1bb073989a941ab6109371479a46` | 3590 |
| 96100 | 96100000035 | 1018236093 | none | `00aa1bb073989a941ab6109371479a46` | 0 |
| 96200 | 96200000035 | 1019634479 | none | `00aa1bb073989a941ab6109371479a46` | 0 |
| 96350 | 96350000035 | 1021733029 | none | `00aa1bb073989a941ab6109371479a46` | 0 |
| 99000 | 99000000035 | 1058479508 | none | `00aa1bb073989a941ab6109371479a46` | 97 |
| 99100 | 99100000035 | 1059877921 | none | `00aa1bb073989a941ab6109371479a46` | 0 |
| 99200 | 99200000035 | 1061275067 | none | `00aa1bb073989a941ab6109371479a46` | 0 |
| 99350 | 99350000035 | 1063374857 | none | `00aa1bb073989a941ab6109371479a46` | 0 |
| 102000 | 102000000035 | 1100112825 | none | `00aa1bb073989a941ab6109371479a46` | 290 |
| 102100 | 102100000035 | 1101511239 | none | `00aa1bb073989a941ab6109371479a46` | 0 |
| 102200 | 102200000035 | 1102908384 | none | `00aa1bb073989a941ab6109371479a46` | 0 |
| 102350 | 102350000035 | 1105008184 | none | `00aa1bb073989a941ab6109371479a46` | 0 |
| 105000 | 105000000035 | 1141609832 | none | `00aa1bb073989a941ab6109371479a46` | 176 |
| 105100 | 105100000035 | 1143007006 | none | `00aa1bb073989a941ab6109371479a46` | 0 |
| 105200 | 105200000035 | 1144405391 | none | `00aa1bb073989a941ab6109371479a46` | 0 |
| 105350 | 105350000035 | 1146488717 | none | `00aa1bb073989a941ab6109371479a46` | 1 |
| 108000 | 108000000035 | 1183000355 | none | `00aa1bb073989a941ab6109371479a46` | 147 |
| 108100 | 108100000035 | 1184397528 | none | `00aa1bb073989a941ab6109371479a46` | 0 |
| 108200 | 108200000035 | 1185795914 | none | `00aa1bb073989a941ab6109371479a46` | 0 |
| 108350 | 108350000035 | 1187894474 | none | `00aa1bb073989a941ab6109371479a46` | 0 |
| 111000 | 111000000035 | 1224438939 | none | `00aa1bb073989a941ab6109371479a46` | 422 |
| 111100 | 111100000035 | 1225808921 | none | `00aa1bb073989a941ab6109371479a46` | 34 |
| 111200 | 111200000035 | 1227192604 | none | `00aa1bb073989a941ab6109371479a46` | 26 |
| 111350 | 111350000035 | 1229264438 | none | `00aa1bb073989a941ab6109371479a46` | 140 |
| 114000 | 114000000035 | 1259573428 | none | `00aa1bb073989a941ab6109371479a46` | 5041 |
| 114100 | 114100000035 | 1260724777 | none | `00aa1bb073989a941ab6109371479a46` | 1760 |
| 114200 | 114200000035 | 1261878008 | none | `00aa1bb073989a941ab6109371479a46` | 1699 |
| 114350 | 114350000607 | 1263579002 | none | `00aa1bb073989a941ab6109371479a46` | 4987 |
| 117000 | 117000000035 | 1293497775 | none | `00aa1bb073989a941ab6109371479a46` | 4644 |
| 117100 | 117100000035 | 1294708493 | none | `00aa1bb073989a941ab6109371479a46` | 1113 |
| 117200 | 117200000035 | 1295932448 | none | `00aa1bb073989a941ab6109371479a46` | 1414 |
| 117350 | 117350000035 | 1297864193 | none | `00aa1bb073989a941ab6109371479a46` | 1732 |
| 120000 | 120000000250 | 1328176463 | none | `00aa1bb073989a941ab6109371479a46` | 4177 |
| 120100 | 120100000035 | 1329079161 | none | `00aa1bb073989a941ab6109371479a46` | 1261 |
| 120200 | 120200000464 | 1330120251 | none | `00aa1bb073989a941ab6109371479a46` | 1095 |
| 120350 | 120350000035 | 1331103699 | none | `00aa1bb073989a941ab6109371479a46` | 1029 |
| 123000 | 123000000035 | 1361335352 | none | `00aa1bb073989a941ab6109371479a46` | 3970 |
| 123100 | 123100000035 | 1362520005 | none | `00aa1bb073989a941ab6109371479a46` | 1553 |
| 123200 | 123200000035 | 1363708593 | none | `00aa1bb073989a941ab6109371479a46` | 1252 |
| 123350 | 123350000035 | 1365417018 | none | `00aa1bb073989a941ab6109371479a46` | 1610 |
| 126000 | 126000000035 | 1396847377 | none | `00aa1bb073989a941ab6109371479a46` | 5638 |
| 126100 | 126100000035 | 1397653027 | none | `00aa1bb073989a941ab6109371479a46` | 2985 |
| 126200 | 126200000035 | 1398892934 | none | `00aa1bb073989a941ab6109371479a46` | 2605 |
| 126350 | 126350129750 | 1400695816 | none | `00aa1bb073989a941ab6109371479a46` | 2587 |
| 129000 | 129000000035 | 1431620614 | none | `00aa1bb073989a941ab6109371479a46` | 2541 |
| 129100 | 129100000035 | 1432794617 | none | `00aa1bb073989a941ab6109371479a46` | 1624 |
| 129200 | 129200000035 | 1433970200 | none | `00aa1bb073989a941ab6109371479a46` | 1308 |
| 129350 | 129350129892 | 1435631726 | none | `00aa1bb073989a941ab6109371479a46` | 1518 |
| 131000 | 131000000035 | 1455282993 | `4102a7452569c46272fc3511228b2681` | `00aa1bb073989a941ab6109371479a46` | 2167 |
| 133000 | 133000000035 | 1477956100 | none | `00aa1bb073989a941ab6109371479a46` | 5427 |
| 136000 | 136000000035 | 1512383669 | none | `00aa1bb073989a941ab6109371479a46` | 4759 |
| 136200 | 136200000035 | 1514728353 | `242c0c15d24a9e601fd89e2350dd2fc8` | `00aa1bb073989a941ab6109371479a46` | 1964 |
| 136500 | 136500000035 | 1518320476 | none | `00aa1bb073989a941ab6109371479a46` | 2129 |
| 139500 | 139500001464 | 1552385272 | none | `00aa1bb073989a941ab6109371479a46` | 5458 |
| 139700 | 139700000035 | 1554821673 | `b8c6a3dc03b42678c897530c121a8782` | `00aa1bb073989a941ab6109371479a46` | 2231 |
| 140000 | 140000000035 | 1558456766 | none | `00aa1bb073989a941ab6109371479a46` | 2569 |
| 143000 | 143000000035 | 1593992711 | none | `00aa1bb073989a941ab6109371479a46` | 2274 |
| 143200 | 143200000035 | 1595939080 | `c2ee92be6904ebe611b9e730268750f8` | `00aa1bb073989a941ab6109371479a46` | 4714 |
| 143500 | 143500000035 | 1599490703 | none | `00aa1bb073989a941ab6109371479a46` | 2744 |
| 146500 | 146500000035 | 1634473028 | none | `00aa1bb073989a941ab6109371479a46` | 4466 |
| 146700 | 146700000035 | 1636285509 | `e16b68476161bea3e1ca9b4ae9606317` | `00aa1bb073989a941ab6109371479a46` | 1490 |
| 147000 | 147000000035 | 1639823709 | none | `00aa1bb073989a941ab6109371479a46` | 1051 |
| 150000 | 150000000035 | 1673760835 | none | `00aa1bb073989a941ab6109371479a46` | 2153 |
| 150200 | 150200000035 | 1676088739 | `46e410f12c279a5b1be5dd958a30bb54` | `00aa1bb073989a941ab6109371479a46` | 2028 |
| 152500 | 152500000035 | 1703181080 | `b0d2472d4dcc791256c80494c2c456d0` | `00aa1bb073989a941ab6109371479a46` | 1926 |
