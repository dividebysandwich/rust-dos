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
sequence. The Direct3D trace has 1,352 ordinary `XYZRHW` draws
and no `ProcessVertices` calls. This scene checks that buffers
without retained clip coordinates still draw their screen vertices.

Main release build `d8778aae4f55a4df41922748fb909f3c87e1363d`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture (XXH3-128) |
|---|---|---|---|
| 25000 | 25000000003 | 3738858131 | `2a05c2c2783b16f0fa1d4241d948480f` |
| 45000 | 45000000003 | 6729585878 | `e9a148800e99d9684ca4701d860b2da6` |
| 70000 | 70000000003 | 10166646213 | `e2d018f8f49b3d0eb2cf4726de1925d7` |
