# Rage Rally (2000)

## Release and setup

The Lithuanian CD of 2002. The install was laid out from the tables of
the CD's MSI file. The game's exact version is unknown. The XXH3-128 of
the program and of the disc image are in `files.json`. Nothing else in
the install is, so another install can give other results.

- `--arg game=DIR` is the folder that the install is in: C: in the
  machine, with `Program Files\Rage Software\Rage Rally` in it. The
  install also needs its registry file, `C:\RAGERALY.REG`, which
  `[autoexec]` imports with REGEDIT. It isn't in this repository, and
  `files.json` has no hash for it. Without that file, this scene can't
  be reproduced from this README alone.
- `--arg disc=FILE` is the game's disc image (`.iso`), which is D:.

## Scene: goldstone-race

    python fixtures/run.py \
        fixtures/rage-rally/goldstone-race.plan.json \
        --setup game --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `RALLY.EXE`, then a Time Trial on the Goldstone
  track. From 58 s the plan holds Up for 10 s. The stops go to 70 s.
- **Setup:** `game.conf`, the built-in Windows 98 SE, a Voodoo3 drawn in
  software (checked at every stop), `pentium_ii`, 128 MB, the install as
  C: with an overlay, and the disc as D:. 150000 cycles, from 2000-06-01
  12:00:00.
- **What it reaches:** the menu at 10 s, the car selection at 21.5 s,
  the tracks at 26.9 s, the race options at 45 s, and the starting line
  at 57 and 58 s. The car drives from 62 to 70 s. The card counts
  4,028,044 triangles by 58 s, 5,359,317 by 68 s and 5,669,465 by 70 s
  (`video.voodoo.triangles`). With two or more workers, its triangles
  reach the workers' check for shared memory, texels included
  (`fixtures/probe-voodoo-order/`).
- **Limits:** the race is drawn dark, most of all at 70 s. Whether a
  real card draws it this dark isn't known.

### Results

Build: d84600f3 (#2491). Two runs of it gave the same results, one with
`RUST_DOS_VOODOO_THREADS=0` (the runner's normal setting) and one with
`--voodoo-workers default`. One run of main at 0a645d16 with
`--voodoo-workers default` gave them too. All three were on one PC. That
doesn't show that they always repeat. The emulator doesn't report its
number of workers, so the records show only what was set.

The runner was a private copy, made from 0a645d16's tools, the change of
#2479 at d4d5357a (CUE sheets) and #2491's `--voodoo-workers`. No commit
has that runner. The XXH3-128 of its `run.py` is
`14fb035c195ef862266cb64bf5a8de00`.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 10000 | 10000000010 | 126204624 | `230d50035c87ee1f7401b6fe5b60b0dc` | `4c18a7d0f92ecc18c5702d8daf83bcc8` |
| 12000 | 12000000010 | 133393508 | none | `aabe63b85813a5f3b91e6c2b6c932e25` |
| 12100 | 12100000010 | 133740126 | none | `68e3a131a77fa1af79fca49abe2d3fb5` |
| 16000 | 16000000010 | 160978440 | none | `ba471920097b59244fe68db512d8f1e6` |
| 20000 | 20000000010 | 200228646 | none | `56fab5f03f3a9a9ce19728dceae4cfb9` |
| 20100 | 20100000010 | 200698784 | none | `4bfc86b7a4eb4f79a3d44afe9350fe9d` |
| 20200 | 20200000010 | 201204343 | none | `95c184908b4069dabc4b99ff12b1110f` |
| 20300 | 20300000010 | 201714860 | none | `76377dda71aee849f4e5a6475df44a80` |
| 20400 | 20400000010 | 202225496 | none | `b88b2a21c51e2c06d28f8258e04cb034` |
| 20500 | 20500000010 | 202736036 | none | `76c903d649e6328cfb2ec4202ec0423a` |
| 20600 | 20600000010 | 203246700 | none | `19c0965b3966697fbe188707155b0bd9` |
| 20700 | 20700000010 | 203757243 | none | `171d6dd6630d92bed5c300cf8e6c4fa3` |
| 20800 | 20800000010 | 204267909 | none | `6595b9bb0f49301921d2b9b4dd6dd5dc` |
| 20900 | 20900000010 | 204778467 | none | `702b92dcb5057c57568809c75ca292ff` |
| 21500 | 21500000010 | 207842651 | `4ef344ecd0f3f16d5936357e7c14fdd4` | `e7c0f0055f4f2c1a804e1115865ed065` |
| 22000 | 22000000010 | 210395442 | none | `c477e400f5e16b7f888c757b08becc25` |
| 22100 | 22100000010 | 210905752 | none | `4e006e0f4c9369584d964fbfa5378af4` |
| 25000 | 25000000010 | 250258022 | none | `7c49e2f15e89b1e64ac669a8f57b5ff8` |
| 25100 | 25100000010 | 250747032 | none | `44c4ad2b28a0cd9a6ff11794df9cf756` |
| 25200 | 25200000010 | 251235294 | none | `68517d463a4ecbdff56cd6f12e307f73` |
| 25300 | 25300000003 | 251743997 | none | `73580408e7be1a8fa0fb7f4080e376fd` |
| 25400 | 25400000010 | 252293250 | none | `c9f3f43fc4cb5cb4880499a5288fcf4b` |
| 25500 | 25500000010 | 252781611 | none | `f23c47bdc8fd5b131943b001786b804d` |
| 25600 | 25600000010 | 253269872 | none | `98d987eedfc4b7e29f6813b762adefc9` |
| 25700 | 25700000010 | 253758218 | none | `3468c2b0ab002b326d0ac7ffd812bd85` |
| 25800 | 25800000010 | 254246479 | none | `c7a548f78a535c28048390d0ed397002` |
| 25900 | 25900000010 | 254734900 | none | `35daa0585387a270cbe1454c8475e1a3` |
| 26000 | 26000000010 | 255223322 | none | `d45f741a7e6f8564c8e5f098302f97f1` |
| 26100 | 26100000010 | 255711644 | none | `8b1848d8c8113ec4c1e4f714320e6f60` |
| 26200 | 26200000010 | 256624196 | none | `1731064d3ad9309721f4cc39b69a3a7c` |
| 26300 | 26300000010 | 257559664 | none | `df25e7f12a020f7bd2750dcdd990e19b` |
| 26900 | 26900000010 | 263173158 | `a37db6a6b4e2f568435233e665ff8a19` | `0868ede62204e974627e82d9b0ed4c7c` |
| 27000 | 27000000010 | 264108684 | none | `664d2c25c94600735e1e59b4b96b4a8a` |
| 27100 | 27100000010 | 265043953 | none | `cc16072c13a72ba684565848ebdd9784` |
| 45000 | 45000000010 | 794825086 | `3cf42d725f632e5a1bb94e242d348950` | `e888bc5a607f769a718fa62f1be42453` |
| 46000 | 46000000010 | 814551756 | none | `d9775705657e09457856d5add038bbbc` |
| 57000 | 57000000003 | 1158351959 | `e740f82684a974582ef804d5122bfcac` | `505d36d8606aedfe16222f7fd9636a09` |
| 58000 | 58000000010 | 1191518417 | `06bc6d7d9167986e66949c82ff39e42d` | `32b4ca4e304a0c8c14d164cb021e1ff6` |
| 62000 | 62000000010 | 1327121801 | `7f3165c5726e8b9ccba2a97114417b2d` | `1a2bf4d74bc073c9410d83ce6d52c5b1` |
| 66000 | 66000000010 | 1475197040 | `3be62b31e9dff14dae95cd6ab1fd3a09` | `a3b7a13b665d3de18b2189ff5623f388` |
| 68000 | 68000000010 | 1551894615 | `aa65a76ce1f33ee4516e90422be8ae66` | `800e6104d4f3ba6b6fccca80e7627e6b` |
| 70000 | 70000000003 | 1639569974 | `8ff89ba15eaff527ca6e82dce13ce566` | `4c20c26b1678091faa44fa1bc440d577` |

## Scene: setup

    python fixtures/run.py fixtures/rage-rally/setup.plan.json \
        --setup setup --exe RUST-DOS --work WORK --name NAME \
        --arg empty=DIR --arg disc=FILE

- **What it runs:** the disc's InstallShield 7 `SETUP.EXE`, from
  `[autoexec]` (`setup.conf`), on the built-in Windows 98 SE with an
  empty C: (overlay) and `windows_call_log=all`. `--arg empty=DIR` is an
  empty folder; `setup.files.json` checks that it has no `WINDOWS`.
  `--arg disc=FILE` is the disc image, D:. Enter is pressed at 30, 40,
  50 and 60 s.
- **What it reaches:** the language choice at 20 s, the Windows
  Installer set-up and its Restart prompt by 50 s, the wizard's Welcome
  page at 60 s and Choose Destination Location at 90 and 120 s. Its
  script engine calls OLEAUT32's VARIANT and SafeArray functions about
  7300 times: VariantClear, VariantCopy, VariantChangeType,
  VariantCopyInd, SafeArrayCreate, Get and PutElement, Copy, Redim and
  Destroy.
- **Limits:** the input is at fixed times, with no waits.

### Results

Builds: main at 71cf60b05, and #3995 at 3d0c1d6b9 and a0ed2682b, one
run each, from power-on. All three gave this table.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 20000 | 20000000010 | 87481 | `13a0243fdc0bac50b65477185aebc21b` | `f20ac0da0552b70824f33a7cccf3a95a` |
| 30000 | 30000000010 | 110573 | `13a0243fdc0bac50b65477185aebc21b` | `f20ac0da0552b70824f33a7cccf3a95a` |
| 40000 | 40000000003 | 1496176641 | `6304fabfc6b4bfdf8e9df058a05675c5` | `f20ac0da0552b70824f33a7cccf3a95a` |
| 50000 | 50000000010 | 2149802109 | `67b32448d30381c4f0817035639c97b3` | `f20ac0da0552b70824f33a7cccf3a95a` |
| 60000 | 60000000010 | 2217102685 | `e66576557cb65b9906c5ab8d4cffab35` | `f20ac0da0552b70824f33a7cccf3a95a` |
| 90000 | 90000000010 | 2219164404 | `18917f2506a7b5c74a7cf70cd8582020` | `f20ac0da0552b70824f33a7cccf3a95a` |
| 120000 | 120000000010 | 2219287684 | `18917f2506a7b5c74a7cf70cd8582020` | `f20ac0da0552b70824f33a7cccf3a95a` |
