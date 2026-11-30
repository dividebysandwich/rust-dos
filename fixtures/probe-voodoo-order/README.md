# Probe: what the Voodoo workers' check decides

## What it's for

With two or more workers, the Voodoo cards' software renderer checks
each job for memory that it shares with earlier jobs, or between its own
rows (`src/voodoo/workers/order.rs`, #2491). `order-probe.patch` counts
what that check decides, to show which programs reach it and how often
the workers have to wait for it. The counts are
`video.voodoo.order_probe` in `/api/status`.

**From reading the patch, it changes no decision.** `turn` becomes
`decide`, and the new `turn` counts its result and returns it unchanged.
Causes are worked out after the decision, and no decision uses a count.
But the extra work under the lock can change when the workers get their
jobs, so choices that depend on their progress can differ. Don't use
this build for a claim about speed or pictures.

## Build

The patch applies to d84600f3. In a clean checkout of that commit:

    git apply PATCH
    cargo build --release --locked --bin rust-dos -v -j 2

`PATCH` is the path of a copy of `order-probe.patch` from outside that
checkout, because d84600f3 doesn't have this folder yet. SDL3 has to be
set up as `docs/building.md` says. `-j 2` only sets how many jobs the
build runs at once. The program that gave the counts below was built on
Windows with that command, and its XXH3-128 is
`db1e5cf64f32386226ed4606c4df00e8`. A new build's hash may differ.

## Counts

Each is a total since the card was made. A window's count is the value
at its last stop minus the one at its first.

| Field | What it counts |
|---|---|
| `triangles`, `fastfills`, `pixels`, `rows`, `bytes` | triangles, fastfills, jobs of frame buffer writes (not words), SGRAM fills and texture bytes, each as three counts: queued, after a meeting, and drawn whole |
| `shortcut` | triangles that the shortcut let through |
| `full` | triangles that got the full check, which ends early for a triangle whose reach is wider than its buffers' rows |
| `full_textured` | those of `full` with a texture unit that takes texels from the frame buffer's memory |
| `meet_texture` | meetings where one job's texels are over what the other draws |
| `meet_buffer` | meetings for a buffer over another recorded one |
| `meet_full`, `meet_memory` | meetings for a full record, and for another memory with no other reason to meet |
| `whole_narrow`, `whole_texture`, `whole_buffer`, `whole_words` | whole jobs for rows narrower than the job's reach, for texels in a buffer it writes, for its two buffers over each other, and for frame buffer writes that aren't on their buffer's own row |
| `no_cause` | meetings and whole jobs without any of those causes, which has to be 0 |

A job counts once for each cause it has. A triangle whose rows are too
narrow, and writes that aren't on their buffer's own row, only count for
that cause. Texture bytes are always drawn whole in a batch of their
own, as they are without the check, so they count as whole in `bytes`
but have no cause.

With 0 workers, nothing reaches the check. With one worker, only texture
bytes do. The runner's normal setting is 0, so a run needs
`--voodoo-workers default`, on a host where that's two or more workers.
The emulator doesn't report how many it uses. A `shortcut` or `full`
that goes up shows that there were at least two.

## Results

The program above played each scene once, with the scene's plan and
setup and `--voodoo-workers default`:

- Beetle Crazy Cup: `fixtures/beetle-crazy-cup/urock-race.plan.json`
- Rage Rally: `fixtures/rage-rally/goldstone-race.plan.json`
- Redguard:
  `fixtures/elder-scrolls-redguard/ship-fight.plan.json`

The runner was the private copy that the scenes' READMEs describe. In
every window, all triangles and fastfills were queued, and all `bytes`
jobs were drawn whole. `pixels`, `rows`, every `meet_` and `whole_`
count and `no_cause` were 0.

| Window | `triangles` | `fastfills` | `shortcut` | `full` | `full_textured` | `bytes` |
|---|---|---|---|---|---|---|
| Beetle Crazy Cup, 84 to 90 s | 1,451,113 | 308 | 1,384,955 | 66,158 | 66,158 | 21,152 |
| Beetle Crazy Cup, 90 to 150 s | 9,337,785 | 3,527 | 8,794,919 | 542,866 | 542,866 | 242,500 |
| Rage Rally, 58 to 68 s | 1,331,273 | 603 | 1,284,955 | 46,318 | 45,617 | 10 |
| Redguard, 80 to 110 s | 2,139,559 | 1,004 | 2,136,548 | 3,011 | 0 | 0 |

So the check added no meeting and no whole job in these windows. Redguard
plays on a Voodoo Graphics, whose texture memory is separate, so none of
its triangles has texels in the frame buffer's memory.

- Each scene was played once, so this doesn't show that the counts
  repeat, or what other scenes do.
- From 55 s on, the probe's total of Redguard's triangles is 259 higher
  than `video.voodoo.triangles`. The window's count is the same in both.
  From reading the code, a reset of that register is a likely cause, but
  it isn't confirmed.
