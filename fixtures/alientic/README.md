# AlienTic 1.00

The original 1992 Windows program from the eXoWin archive. The
`installed` argument is a staged C: drive with ALIENTIC.EXE in C:\CD
and the archive's VBRUN100.DLL in C:\WINDOWS. No CD is needed. Use
built-in Windows 98 SE with S3, a Pentium, 32 MB and 640×480 in
256 colours.

`startup.plan.json` starts the game from power-on, clicks Continue,
and plays five moves across the first two rows. A working run shows
the illustrated About screen, the board and a win for player one.
On main at b38f7938d, the first window instead displays “Image non
valide”. The companion native probe is in
`fixtures/probe-win16-metafile-bits`.

```sh
python fixtures/run.py fixtures/alientic/startup.plan.json \
  --setup win98se --exe RUST_DOS --arg installed=INSTALLED \
  --work RUNS --name alientic --no-state-cache
```
