# Jane's F/A-18 Simulator

## Release and setup

The US CD (English and German), as a redump BIN/CUE image, which keeps
the disc's SafeDisc record. The game is installed from it in the
built-in Windows 98 SE (English, Full) and updated to 1.01F with Jane's
official patch `F18UPD01.EXE`.

The scene takes two arguments:

- `--arg installed=DIR` is the installed and patched folder. It holds
  `Program Files`, and the `WINDOWS` folder and `REGISTRY.REG` that the
  setup left. It is C: in the machine, with an overlay, so a run
  changes nothing in it.
- `--arg disc=FILE` is the CUE sheet of the CD image, D: in the
  machine. The game checks it at start.

`files.json` has the XXH3-128 of 1.01F's `F18.EXE`, `F18.ICD` and
`WRAPPER.DLL`, and of the CUE sheet and its BIN file.

## Scene: instant-action

    python fixtures/run.py fixtures/janes-fa18/instant-action.plan.json \
        --setup windows --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

- **What it runs:** `F18.EXE` from power-on. The main menu is up at
  120 s, where the plan moves the pointer over Instant Action and clicks
  it at 122 s. At 140 s the Instant Action screen is up, and the plan
  clicks the globe's right arrow to fly. At 175 s the flight shows its
  first view, and the plan presses F8 (chase view), shown at 180 s.
- **Setup:** `windows.conf`, the built-in Windows 98 SE on
  `svga_voodoo3` (checked at every stop), a Pentium II and 256 MB.
  150000 cycles, from 1999-06-01 12:00:00. Deterministic runs draw the
  Voodoo 3's 3D in software.
- **What it reaches:** the Instant Action screen, which ended the game
  with a page fault in DDRAW before #3665, and the flight. The first
  view of the flight is the virtual cockpit, which shows the blue haze
  of #3672.
- **Limits:** one mission, no input in the flight but the view key.

## Results

Build: this branch at 015de2194 (main at 00eb0d56d with this fix), with the
runner at 143a75d4f. `cargo -v`'s output for the build shows that cargo
compiled rust-dos from a checkout of that commit, with no `Fresh` line,
and that it compiled `src/lib.rs` and `src/main.rs`.

instant-action:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 120000 | 120000000003 | 15430459985 | `aa27fac39cbcf74666524c7447e79a95` | `26241e255aae446e49652f190bdf1bce` | 31049 |
| 122000 | 122000000003 | 15727389273 | `81cec8f4d4c02b43c97374437bcc5ebd` | `1b9a9b618a754e6a2bcd5ef44f22ea7d` | 7547 |
| 140000 | 140000000003 | 18399503500 | `55a368ab5bcbd6b56b70d35dae567f1f` | `e44a733a66518df6b054a7cd10568ceb` | 17080 |
| 175000 | 175000000003 | 23142571172 | `4ac87a3089d9db05b3ccfe8a79cb5b56` | `87594954204662fccb56a4925219779c` | 32768 |
| 180000 | 180000000003 | 23888306323 | `c6a7f429ee58641c49ddfd4afbd1e0a4` | `8675ad3499935fe7cfb0b00d433f33be` | 26735 |

On main before #3665 (b2bd8c6ae), the game ends with a page fault in
DDRAW after the click on Instant Action, and from 140 s the picture is
the DOS prompt.
