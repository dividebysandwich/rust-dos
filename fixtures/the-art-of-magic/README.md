# Magic & Mayhem: The Art of Magic

The Sold Out Software Windows CD release. The `game` argument is
the C: folder containing the disc's installed files and unpatched
`Magic And Mayhem 2.exe`. The `disc` argument is the read-only CUE
sheet. The executable's version is unconfirmed.

    python fixtures/run.py fixtures/the-art-of-magic/intro.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=CUE

The scene starts the game in built-in Windows 98 SE on a Pentium II
at 150000 cycles. ToadForce OpenGL draws in deterministic mode. The
plan presses Escape once and samples three points in the startup
sequence. The Win32 trace counts 1,352 `DrawPrimitiveUP` calls with
`XYZRHW`, and the game also draws indexed untransformed vertices
from buffers. It makes no `ProcessVertices` calls. These draws
exercise the pipeline without retained clip coordinates.

Main release build `ee37f3167fcc9e1f571c10854479c63f1470fa19`
and branch build `a02ef512ceaf05e691c40f0a895d9baf67612007`
matched all three stops, including the named answers and input
times.

| Stop (ms) | Emulated time (ns) | Instructions | Picture (XXH3-128) |
|---|---|---|---|
| 25000 | 25000000003 | 3738858131 | `2a05c2c2783b16f0fa1d4241d948480f` |
| 45000 | 45000000003 | 6729585878 | `e9a148800e99d9684ca4701d860b2da6` |
| 70000 | 70000000003 | 10166646213 | `e2d018f8f49b3d0eb2cf4726de1925d7` |
