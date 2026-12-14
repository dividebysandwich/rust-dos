# F1 World Grand Prix

The launcher of the Eidos CD edition (French setup, version unknown).
Use the standard installation into the default folder on built-in Windows
98 SE, skipping the optional Indeo, DirectX Media and DirectX packages.
Give the installed C drive as DIR and the installation ISO as DISC.
The launcher executable and disc are identified by XXH3-128 in
`files.json`.

```sh
python fixtures/run.py fixtures/f1-world-grand-prix/launcher.plan.json \
    --setup voodoo3 --exe EXE --work WORK --name NAME \
    --arg installed=DIR --arg disc=DISC
```

The plan starts the standalone launcher on built-in Windows 98 SE at
800x600, with a Pentium II, 128 MB and a Voodoo3 at 150000 cycles. At
4000 ms it captures the panel above Play and Quit. It stops before
playing the game. The log shows DialogBoxParamA and the SS_BITMAP
child's CreateWindowExA both taking a null instance.

On main at `1ad5abebced46015c9d3a348d9f15167fd4bdf69`, the panel is
empty (#4254). At 4000000010 ns the instruction count was 29448, the
picture hash `88e7e44b611eaeb73940f1686e8f6ed2` and the named answers
hash `f0f1d182fb3b17805c6ae8cbc8738cbf`.

With `79e62c7c8ee88a30edb0267b754d5a531a71a289`, the panel shows
the pit crew at the same stop. The instruction count was 29444 and
the picture hash `faa2419c3f409cf3f41fa6a37f6da2fe`. All 75649 changed
pixels were inside the picture. The named answers matched main.
