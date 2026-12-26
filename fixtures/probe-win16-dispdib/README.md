# Win16 DISPDIB raw VGA

This probe calls the Win16 exports through the Win32 `QT_Thunk`, as the
game does. It passes null image pointers and `DONTLOCKTASK` to the raw
mode begins. For `DisplayDibEx`, it also passes nonzero coordinates.
The probe reports mode registers, separate reads from two VGA planes
mapped with `MapSL`, and DAC checksums before, during and after a raw
mode. It checks the export ordinals, nested begins, task activation,
end with extra arguments, WEP and unloading. The separate popup
measurement records the client and screen sizes for the resize
described in #3555.

Build with Open Watcom 2.0: set `WATCOM` to its installation directory
and run `build.cmd` in this folder. Run with an installed Windows 98 SE
image on the standard AX6BC and S3 ViRGE configuration in
`docs/guest-probes.md`:

```
rust-dos-lock shared --name probe-win16-dispdib -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-win16-dispdib/DISPPRB.EXE='C:\PRB\PRB.EXE' \
    --run 'C:\PRB\PRB.EXE' --log 'C:\PRB\PRB.TXT' --done done \
    --out fixtures/probe-win16-dispdib/results-win98se-86box.txt \
    --rust-dos RUST-DOS \
    --rust-dos-out fixtures/probe-win16-dispdib/results-rust-dos.txt
```

The explicit VGA modes have 200, 400 and 240 rows respectively. A
second begin keeps the mode until both ends arrive. The final end
restores the desktop mode and palette. The checksum values are for
the adapter and driver that ran each probe; compare each run's
restored value with its own desktop value.

The built-in Windows output is from `0fe376129`. Apart from the DAC
checksums, its readings match the Windows 98 SE run. The altered raw
palette entry is gone after end on both systems.
