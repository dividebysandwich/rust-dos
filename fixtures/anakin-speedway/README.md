# Star Wars: Anakin's Speedway

## Startup and Tatooine

Use the original `ANAKIN_S_SPEEDWAY` CD, version 1.0, with a Typical
install in built-in Windows 98 SE. Keep the default destination and
leave DirectX reinstallation unchecked. Stop setup before starting
the game. Pass that C: directory as `game` and the original ISO as
`disc`. The runner overlays C: and mounts D: read-only.

Run `startup.plan.json` with `--setup voodoo3-startup`. It starts the
game directly, waits through the intro, then clicks into Tatooine.
It uses built-in Windows 98 SE, Voodoo3 software, Pentium II, 64 MB,
120,000 cycles and a start time of `1999-12-13 12:00:00`.

On `00cebe3105511fbcb7792756a5cf697e7a5b1c82`, the 30 s
frame shows the DirectX error and the replay records no audio.
On `0ef4a0c30bdddd52a451b471dc9b137493ddc4ab`, the 30 s
frame shows the title and the 60 s frame shows the Tatooine tutorial
with a mixed audio peak of 16,271 since the previous stop.

| Build | 30 s PNG XXH3-128 | 60 s PNG XXH3-128 |
|---|---|---|
| `00cebe310` | `d0503c8c41067b7c668d895deca91f61` | `89b5938840c26d6e8431cd706e69b47d` |
| `0ef4a0c30` | `cbf1a840acd9c974d058c9c68e1b5cb1` | `95776e582296fa1476d33f1712d4749f` |
