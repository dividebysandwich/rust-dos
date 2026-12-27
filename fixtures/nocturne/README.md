# Nocturne (1999)

## Release and setup

The CD, installed with its own setup on the built-in Windows 98 SE. Its
version is unknown. `files.json` has the XXH3-128 of `NOCTURNE.EXE`, of
`NOCTURNE.ICD`, the game program that `NOCTURNE.EXE` starts, and of the
disc. Nothing else in the install is checked, so another install can
give other results.

- `--arg installed=DIR` is the installed C: drive's folder, with
  `Program Files\Terminal Reality\Nocturne`. It is C: in the machine,
  with an overlay.
- `--arg disc=FILE` is the CUE sheet of the CD, which is D:.

Both scenes use `toadforce.conf`: the built-in Windows 98 SE, a
ToadForce, `pentium_ii`, 256 MB, 150000 cycles. The ToadForce draws in
software in these runs.

`volume1-hq` also has a `toadforce-p3` setup, `toadforce-p3.conf`: the
same machine with a `pentium_iii`, the processor from which the
ToadForce takes write-combined writes to its linear frame buffer as AGP
4x Fast Writes (`src/bus/video_bus.rs`). The game's writes to the
locked back buffer go that way there.

## Scene: opening

    python fixtures/run.py fixtures/nocturne/opening.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

- **What it runs:** `NOCTURNE.EXE` from power-on, from 1999-11-01
  12:00:00, with no input. A stop every 10 s to 70 s.
- **What it reaches:** the game's start, the Terminal Reality logo at
  30 s, a black picture at 40 s and the opening film from 50 s. The
  named answers are `/api/stats`' `instructions` and
  `idle_skip.skipped`: from the logo on, the instruction count grows by
  about 2 million in each 10 s, against about 1.4 billion in each 10 s
  before it. `idle_skip.skipped` stays 0.
- **Limits:** the setup checks the card (`video.adapter` is
  `svga_toadforce`) but not the ToadForce's renderer.

### Results

Build: main at dbd336288. One run, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 10000 | 10000000003 | 1106548565 | `4c0eed925609967691d7cde8cc2f7ec2` | `5286325751689b15c8be012b23930c5f` | 0 |
| 20000 | 20000000003 | 2604781573 | `4c0eed925609967691d7cde8cc2f7ec2` | `271bccc08a9cc97cd2896af6ac97cf64` | 0 |
| 30000 | 30002835090 | 3978851174 | `8f7bf146bea1613c8851e680dbc66811` | `b4fb47d655084c909f96025d70e5c09e` | 0 |
| 40000 | 40002835090 | 3980995397 | `b51a10493295171c22c46cedc2200d9a` | `9eddfbac60af09757c3ec179b90a8d5f` | 13038 |
| 50000 | 50002835090 | 3983139620 | `921ccfb99b7408084f01bc41233c248a` | `230cf57e75692b81400149c0f3f665fa` | 12566 |
| 60000 | 60002835090 | 3985283857 | `460fe107c613acfc15147748758042ee` | `c374c7dfa4d62475462bc9b51b008e39` | 18746 |
| 70000 | 70002835090 | 3987428080 | `b3fbbfc8ff8089215f366c310e61be76` | `b42381a2a52572b568724c0ac3f706a7` | 24235 |

## Scene: volume1-hq

    python fixtures/run.py fixtures/nocturne/volume1-hq.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

- **What it runs:** `NOCTURNE.EXE` from power-on, from 1999-06-01
  12:00:00. Escape at 35 s skips the opening film, Enter at 45 s (Start)
  and 51 s (Volume 1), then Space every 6 s from 91 to 139 s through the
  talk. The headquarters is on screen in 3D from 105 s, and the last
  stop is at 215 s.
- **What it reaches:** the headquarters through Direct3D on the
  ToadForce, drawn in software (checked at every stop), with its depth
  fills (DDBLT_DEPTHFILL): `video.toadforce.commands` counts 23 fills,
  20 of them after 91 s, and 49,457 draws by 215 s.
- **Limits:** the input is at fixed times, with no waits.

### Results

Build: main at dbd336288. One run, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 30000 | 30000000010 | 3971678264 | `8f7bf146bea1613c8851e680dbc66811` | `22ff37d60fafe3920bcceae2ce257a98` | 0 |
| 35000 | 35000000010 | 3972750374 | none | `22ff37d60fafe3920bcceae2ce257a98` | 2415 |
| 40000 | 40000000003 | 4683253561 | `81696fc6eb8f8d08e0cf758b60b4dc1d` | `22ff37d60fafe3920bcceae2ce257a98` | 6516 |
| 45000 | 45000000003 | 5399875329 | none | `22ff37d60fafe3920bcceae2ce257a98` | 8110 |
| 50000 | 50000000003 | 5888353648 | `0a0ab90ba6fa419a7c49fdcf2102824c` | `22ff37d60fafe3920bcceae2ce257a98` | 6900 |
| 51000 | 51000000003 | 5984735490 | none | `22ff37d60fafe3920bcceae2ce257a98` | 0 |
| 60000 | 60000000003 | 7329167365 | `07a1296dab2629a060de608d1357ae01` | `22ff37d60fafe3920bcceae2ce257a98` | 0 |
| 90000 | 90000000003 | 11827713929 | `81db5c1fd3b847e3b0e1afea11fde2d0` | `22ff37d60fafe3920bcceae2ce257a98` | 0 |
| 91000 | 91000000003 | 11977711913 | none | `22ff37d60fafe3920bcceae2ce257a98` | 0 |
| 97000 | 97000000003 | 12877006343 | none | `22ff37d60fafe3920bcceae2ce257a98` | 0 |
| 100000 | 100000000003 | 13322965152 | `b51a10493295171c22c46cedc2200d9a` | `c169303783dcd5eff747608b9d73674a` | 0 |
| 103000 | 103000000003 | 13708761548 | none | `572dd7d340a04cd6bb2c25d7233e0a8f` | 772 |
| 105000 | 105000000003 | 13988095370 | `afdaeb3d13cf442cfb89d77ac1647164` | `8b5ee43d15743940b9ce2bd09fa49f3b` | 2289 |
| 109000 | 109000000003 | 14547419979 | none | `bc5ca48f56f7df1b973e6c6794573e5f` | 2743 |
| 110000 | 110000000023 | 14688057657 | `3504788c6ad9ae99fea0d7b2180206f3` | `bd4e6752219a1068109419012ec271b8` | 1313 |
| 115000 | 115000000003 | 15391998057 | `dad531b9c968d6d9368d4c2f3845632c` | `0493be86ea0e46b78617bd67ecc6dc2d` | 14415 |
| 120000 | 120000000003 | 16099569707 | `0fea80532773d138654cda82654dbd3c` | `4b949e941042205b8e27443cec2c8af7` | 2343 |
| 121000 | 121000000003 | 16243101004 | none | `844b11b53e5ae4db965c26dfeb7c1ce2` | 1780 |
| 125000 | 125000000003 | 16813010822 | `624dd79fb738b29a56e3215924e46b83` | `102c952de974cb33b1416d3964372854` | 2155 |
| 127000 | 127000000003 | 17096742637 | none | `e3de39337b31e95fd23604f860a4561b` | 1370 |
| 130000 | 130000000003 | 17526735229 | `ff3cae97524c3b47cff794fc0b312cc5` | `57ddae6ca886d951f49d4d046fa99990` | 1263 |
| 133000 | 133000000003 | 17954352387 | none | `80aced2a8493336541bae408e895cb8f` | 9650 |
| 135000 | 135000000003 | 18240318427 | `3b5987ccc0e16f7387da22b7812a9543` | `b90012bb9b43fac3db7198cd92be6316` | 2261 |
| 139000 | 139000000003 | 18814225487 | none | `fecc6bb57cacb1f536f05bc0d6113bb3` | 13175 |
| 140000 | 140000000003 | 18957506881 | `02e9cfec4b9dd07072e5373fd2723ccd` | `fb7d19eef8443105a4d7af1acb45b31f` | 11426 |
| 145000 | 145000000003 | 19668987842 | `9425ee27002de460089a6bc6fd7b12c7` | `514080f1846f199c13fb8c7cc3ddaa9a` | 12574 |
| 150000 | 150000000003 | 20389289808 | `67a6dd8ad026baa399642bf6a6d08c76` | `818e3c5f51a28727cd8de5451d75f388` | 12237 |
| 155000 | 155000000003 | 21112179751 | `021eacf3435022d96153f3cbafb76cfa` | `d58f7e5847990f125ecb2378888365a5` | 1336 |
| 160000 | 160000000003 | 21830571437 | `a64833dc6c5e3bca3c1d585c993d3f5e` | `941078bc0aadb24c382dc2b512296572` | 1072 |
| 165000 | 165000000003 | 22551003234 | `d606e230aba0e6f0a5d112ed280081b6` | `64bd39e6c3608a5ca297d2977a9ce55c` | 1227 |
| 170000 | 170000000003 | 23270110894 | `63d69e6f598d556b8b476342cbe29fda` | `16630d88b9ce2dcd8501ec7346784928` | 879 |
| 175000 | 175000000003 | 23989466714 | `bec20d4c19a8c49c476d8f70ef773dc4` | `93e83438d1b77f5cb5251d4e193b05f1` | 844 |
| 180000 | 180000000003 | 24708158878 | `8364b395e706abe65f0a0c16b57a4159` | `b76bb72f0b0684af24595515ff995d83` | 1374 |
| 185000 | 185000000003 | 25426817144 | `48ea064cbe1ce274316233b56a8bb686` | `b7c61975a3b9ad50e842d0eb0200e2cd` | 1274 |
| 190000 | 190000000003 | 26145574645 | `f3820f28b1f675a2323c28784e7e1b4f` | `9bb89c5ef6f8bb15e5fc8e5b1894480e` | 1028 |
| 195000 | 195000000003 | 26864574092 | `4e6f671339dc051868751b515d8f7082` | `e82be7e6352c00a1080de240194efc5b` | 796 |
| 200000 | 200000000003 | 27583473133 | `d639fc1cd0af0c44f7607ccf98294afa` | `e3e3e78b7937de6a3699b76cdd416d21` | 582 |
| 205000 | 205000000003 | 28302178471 | `3b41827cb9c2eba80fe3d43bca6867ae` | `8e62c55c8f0b6bf062c7394e794e85bd` | 1203 |
| 210000 | 210000000003 | 29020836602 | `b384637c8c7b088dcf3fe3d888227513` | `f93628d1d68cc1ababbed055048a0c4b` | 949 |
| 215000 | 215000000003 | 29739619233 | `7ae7e85ee8a3d8ee02b8a3c4bf4f60c7` | `442e22a3d42d7ca19dd7c99e4850d34b` | 844 |
