# Where in the U.S.A. is Carmen Sandiego? 3.5.3 (CD)

## Release and setup

The scene runs the menu program on the game's disc, and nothing has to
be installed. The disc is release 3.5.3. Its image's XXH3-128 is in
`files.json`.

- `--arg empty=DIR` is an empty folder, which is C: in the machine.
  `files.json` only checks that it has no `WINDOWS`, so look at the
  folder before a run.
- `--arg disc=FILE` is the game's disc image (`.iso`), which is D:, with
  the label `CS_USA`.

## Scene: setup-menu

    python fixtures/run.py \
        fixtures/where-in-the-usa-is-carmen-sandiego/setup-menu.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg empty=DIR --arg disc=FILE

- **What it runs:** `SETUP.EXE` in the disc's root folder. At 17 s the
  pointer goes to the menu's Exit button, and at 18 s the button is
  clicked. Nothing else is pressed, so nothing is installed. The stops
  are from 5 to 23 s.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE, a Voodoo3 drawn
  in software (checked at every stop), `pentium_ii`, and the empty
  folder as C: with an overlay. 100000 cycles, from 1999-06-01 12:00:00.
- **What it reaches:** hooks that a program sets on its own thread, with
  module 0. The log has two `SetWindowsHookExA` calls, for
  `WH_MSGFILTER` (-1) and `WH_CBT` (5), both with module 0. It has four
  `CallNextHookEx` calls, all for the `WH_CBT` hook, so its procedure
  runs. It also has two `UnhookWindowsHookEx` calls, which return 1,
  and `SETUP32.EXE` ends with exit code 0. `compare.py` doesn't compare
  logs, so count those calls in both runs. `windows_call_log` is `collapsed`
  (the default) here, so a line such as `xN more in S s` stands for N
  more calls.
- **Limits:** nothing in the log shows the `WH_MSGFILTER` procedure
  running. The menu sets no hook on another process's thread and loads
  no DLL for one. The named answers are `video.voodoo.triangles` and
  `activity.flips`, and they show nothing about hooks.

### Results

Build: main at bed989ed. The log saved with the build shows all 22 of the
workspace's packages compiled from one checkout, and none reused. Two
runs gave the same results, with the runner at 51554a18, which sets
`RUST_DOS_VOODOO_THREADS` to `0`. The menu is there from 5 to 18 s, with
Exit highlighted at 18 s. The DOS prompt is back at 20 and 23 s.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 5000 | 5000000010 | 2621578 | `3c166b80475e473735c6c0e6773375fc` | `3e3e0df62fc26b4fc8cd965b541c5469` |
| 9000 | 9000000010 | 2630802 | `3c166b80475e473735c6c0e6773375fc` | `3e3e0df62fc26b4fc8cd965b541c5469` |
| 17000 | 17000000010 | 2649284 | `3c166b80475e473735c6c0e6773375fc` | `3e3e0df62fc26b4fc8cd965b541c5469` |
| 18000 | 18000000010 | 2672551 | `934856de93a072542836a748a6b82e3e` | `3e3e0df62fc26b4fc8cd965b541c5469` |
| 20000 | 20000000010 | 2801754 | `f19a1c1d0ec3841c918e0d701c4dcbb6` | `3e3e0df62fc26b4fc8cd965b541c5469` |
| 23000 | 23000000010 | 2805456 | `f19a1c1d0ec3841c918e0d701c4dcbb6` | `3e3e0df62fc26b4fc8cd965b541c5469` |

## Scene: quicktime-install

    python fixtures/run.py \
        fixtures/where-in-the-usa-is-carmen-sandiego/quicktime-install.plan.json \
        --setup quicktime-voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg empty=DIR --arg disc=FILE

This starts the stock `D:\INSTALL\_SETUP.EXE` from DOS, uses the program's
default install choices with Broadcast disabled, and runs its original
bundled QuickTime 2.1.2 installer. It accepts both installers' terms and
skips QuickTime's existing-version scan on a clean drive. At 32 seconds
both builds show QuickTime's Success dialog. The replay does not start
the sample movie or access the network.

The setup uses built-in Windows 98 SE, Voodoo3 in software, a Pentium II
with 64 MB, the `800x600` desktop at 16 bits, and 100000 cycles. The
discs and private C: overlays are the same kind as for setup-menu.

The log in both runs reports 64,512, 16,384, and 32,768 for the first
three LZCopy calls. For QTW32.CPL, the control build (`15f8786dd`,
runtime-equivalent to main at `2580568e1`) reports -4 and the branch
build (`a32f2ac94`) reports 341,504. Both installed files occupy
341,504 bytes and match byte for byte, with XXH3-128
`f3af771a1258712506f5899c5aa22dc0`. These checks are separate from
the frame comparison.

`compare.py` found no differences at all 13 stops. At the final stop,
both builds gave 32000000010 ns, 1435046847 instructions, and picture
XXH3-128 `8eef7e36a82aae01bf7754bdb151b110`.
