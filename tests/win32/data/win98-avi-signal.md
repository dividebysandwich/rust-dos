# Windows 98 SE AVI position signals

The native AVIVideo driver ran the synthetic PE in
`win98-avi-signal.fasm` with a four-frame AVI at 5 frames per second.
Neither it nor the movie contains Sting files.

    fasm win98-avi-signal.fasm PROBE.EXE
    python win98-avi-signal-floppy.py PROBE.EXE SIGNAL.IMG

Mount the floppy read-only as A: and run `A:\PROBE.EXE` in Windows 98
SE. The display is transcribed in `win98-avi-signal.txt`. A message
value of `FFFFFFFF` means no MM_MCISIGNAL was queued.

The first device reports its length in frames without an explicit
MCI_SET. It posts the application's value when playback crosses the
end mark. Seeking to the start and playing again posts the same
message. A replacement with a different value still fails until the
original mark is cancelled.

Separate opens check that milliseconds can be requested explicitly,
a nonmatching cancellation leaves the message intact, and a matching
cancellation suppresses it.

### Boundaries

Assemble `win98-avi-signal-boundaries.fasm` instead to run the same
synthetic AVI through the position-boundary cases. Its Windows 98 SE
output is in `win98-avi-signal-boundaries.txt`. A mark at frame zero,
the exact play-from frame, or the exact paused position on resume does
not fire just from starting play. A mark registered behind the live
cursor was accepted in play mode (20E), but produced no message on
that pass. Seeking to the start and playing again delivered the mark.
