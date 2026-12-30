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
  150000 cycles, from 1999-06-01 12:00:00. The Voodoo 3's 3D
  is drawn in software.
- **What it reaches:** the Instant Action screen, which ended the game
  with a page fault in DDRAW before #3665, and the flight. The first
  view of the flight is the virtual cockpit, which showed the blue haze
  of #3672 before the game fix `janes-fa18-hat-without-joystick`: with
  it, the cockpit and the world ahead.
- **Limits:** one mission, no input in the flight but the view key.
- **The ToadForce:** `--setup toadforce-gl` plays the same plan with
  `toadforce-gl.conf`, on `svga_toadforce` with OpenGL, which the plan
  checks at every stop. In every picture of the flight the game takes a
  DC of its 640x480 back buffer (`GetDC`) and copies 64x64 pixels out of
  it with `BitBlt`, for GDI's reads of a surface that the host's GPU has.
  `video.toadforce.host.read_back_rows` in the saved `/api/status` has
  the bytes read back.

## Results of `toadforce-gl`

From bdfeb0382, which reads the whole back buffer each time: 282,624,000
bytes in 455 pictures by 180 s, 614,400 a picture between the last two
stops. With the reads of rows alone it is 39,813,120 and 81,920 bytes,
and the results in this table are the same. The pictures are those of
an NVIDIA card on Windows; their hashes hold there only.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 120000 | 120000000003 | 15413076166 | `0be70c097cb10c3af9459ba9534c73c1` | `2b23ebfc1bba8819650f1d25db29d000` |
| 122000 | 122000000003 | 15710005355 | `3dc86a26d2b7ec30dd062fec3f4aeb40` | `d80939ab9dd8fd51dfb9529e1471a2ae` |
| 140000 | 140000000003 | 18379389563 | `55a368ab5bcbd6b56b70d35dae567f1f` | `07fdcb361ed06a261909d41c00851901` |
| 175000 | 175000000003 | 23212228557 | `0d44ec8961ed66400d47626a8e626ff2` | `1f7fd740ec544fec6de443dc42e590ff` |
| 180000 | 180000000003 | 23949880169 | `d327804ff18a951f94960a8aba929d1a` | `20ceefc81740372ede0220ea785ee11a` |
