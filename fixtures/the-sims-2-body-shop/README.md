# The Sims 2 Body Shop

## Release and setup

Body Shop as The Sims 2's US CD set (four discs) installs it, with no
patch. `files.json` has the XXH3-128 of `TS2BodyShop.exe`. It runs
from the installed folder and doesn't check for a disc, so the plan has
no D: drive.

- `--arg game=DIR` is the C: drive of the built-in Windows 98 SE, under
  an overlay: Windows' files and The Sims 2 as its setup installed it to
  `C:\Program Files\EA GAMES\The Sims 2`, Body Shop in its `CSBin`.

## Scene: build-sims

    python fixtures/run.py fixtures/the-sims-2-body-shop/build-sims.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --limit 1500

- **What it runs:** `TS2BODYSHOP.EXE` from `[autoexec]`. The licence
  shows by 120 s and the plan accepts it at 150 s. It clicks "Build
  Sims" at 260 s, "Build or Clone Sims" at 400 s and a Sim at 520 s.
  From 560 s to the last stop at 640 s the picture stays the same,
  though the program draws the Sim and the screen again every frame
  through Direct3D 9.
- **Setup:** `toadforce.conf`, the `svga_toadforce` machine with a
  Pentium III, 256 MB, the built-in Windows 98 SE. The plan takes the
  ToadForce's software renderer with no OpenGL window. 300000 cycles,
  from 2004-09-15 12:00:00.
- **What it reaches:** IDirect3DDevice9's state setters and indexed
  draws, tens of thousands a second. At 640 s `video.toadforce.commands`
  counts 2,516,755 draws and 284,694,618 primitives, and
  `video.scanout` is `{"bpp": 32, "device": "vga"}`.
- **Limits:** the Sims are drawn solid red (#2926). The camera doesn't
  move, and nothing is changed on the Sim.

### Results

Build: main at df6d02436, the kept release build of that commit. The
branch that added the scene, at 587bfd32b, gives the same results at
every stop.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 20000 | 20000000003 | 2628504321 | `45a7f0f6cf06c30d0749eacc5b6a9c90` | `ea88bfad130feb37fcfc59b679390389` |
| 40000 | 40000000003 | 3438428928 | `45a7f0f6cf06c30d0749eacc5b6a9c90` | `403a92fb8ae13cab27e1057cffd09865` |
| 60000 | 60000000003 | 4248353502 | `45a7f0f6cf06c30d0749eacc5b6a9c90` | `eb10639e0d887c318cef5e3d4814fc36` |
| 80000 | 80000000003 | 5058278068 | `45a7f0f6cf06c30d0749eacc5b6a9c90` | `61ede14710fe5694eb646dbb680a4638` |
| 100000 | 100000000003 | 5868202662 | `45a7f0f6cf06c30d0749eacc5b6a9c90` | `3b288e27ca3395ee0951e7c97f9fdea5` |
| 120000 | 120000000003 | 6678127269 | `45a7f0f6cf06c30d0749eacc5b6a9c90` | `62a37792fd9f4ff33cf90f12f456f75f` |
| 140000 | 140000000003 | 7488051841 | `45a7f0f6cf06c30d0749eacc5b6a9c90` | `3728a6e945c74288923e321280fb080d` |
| 150000 | 150000000003 | 7893014137 | `45a7f0f6cf06c30d0749eacc5b6a9c90` | `ae7f8634e3a2802ec86a26303edf1b65` |
| 160000 | 160000000000 | 10860819304 | `0a66dac0c14d969bdba71b24217dfb6f` | `a1c251096e6605bc614e86653b5ea63f` |
| 180000 | 180000000003 | 15154684145 | `804be4eeae4c2480fddb3d92b319a1ef` | `8e8fe5431f069fa7191793a2da7d9213` |
| 200000 | 200000000003 | 16865109477 | `804be4eeae4c2480fddb3d92b319a1ef` | `e3427023d6d9abea8d8b6de593e023d4` |
| 220000 | 220000000003 | 18565585000 | `804be4eeae4c2480fddb3d92b319a1ef` | `c25722fd1478b7578898e576ef1a0afb` |
| 240000 | 240000000003 | 20267045943 | `804be4eeae4c2480fddb3d92b319a1ef` | `931c24c75881d123af719850a1dca6da` |
| 260000 | 260000000003 | 21966041639 | `804be4eeae4c2480fddb3d92b319a1ef` | `5836394c321ac566990131113ab8c708` |
| 280000 | 280000000003 | 22460286471 | `6842f01425c9059869dc3fdf4d48560b` | `3d13dfd764b36110003256a112dea33c` |
| 300000 | 300000000003 | 22804795153 | `6842f01425c9059869dc3fdf4d48560b` | `ee9a295d1e76e500409ef45a3567d2dc` |
| 320000 | 320000000003 | 23149288702 | `6842f01425c9059869dc3fdf4d48560b` | `ca1b3c4a8fe57bdeb5553a5ffaf13449` |
| 340000 | 340000000003 | 23493800980 | `6842f01425c9059869dc3fdf4d48560b` | `cc46db5f9975fe25894f7d203b8e27ec` |
| 360000 | 360000000003 | 23838325479 | `6842f01425c9059869dc3fdf4d48560b` | `d673fc0655b599fbe3e9bbf8a137538a` |
| 380000 | 380000000003 | 24182853483 | `6842f01425c9059869dc3fdf4d48560b` | `bbd9e4bdd3cbc034d9b46f4ef6ad9452` |
| 400000 | 400000000003 | 24527444882 | `6842f01425c9059869dc3fdf4d48560b` | `b3a4e2ad8de70326d73a4e2e50915c27` |
| 420000 | 420000000000 | 30482858332 | `224a57d2e53ad38aafa417cf792d8647` | `f3359698f3c38c7c623328c327a66a01` |
| 440000 | 440000000003 | 33248874825 | `224a57d2e53ad38aafa417cf792d8647` | `8a0fade3cab5d8792a3d35b3411f148a` |
| 460000 | 460000000003 | 34449459920 | `224a57d2e53ad38aafa417cf792d8647` | `f0970817f9803c0066a4917bb30509ff` |
| 480000 | 480000000003 | 35648856878 | `224a57d2e53ad38aafa417cf792d8647` | `a87f56a18fab1cf74eac1590665dc751` |
| 500000 | 500000000003 | 36848143732 | `224a57d2e53ad38aafa417cf792d8647` | `2c6fd1f02cc765ddf2feb7329cbc8966` |
| 520000 | 520000000003 | 38047430442 | `224a57d2e53ad38aafa417cf792d8647` | `651f7f57dc8c43621ca11ec8be79c289` |
| 540000 | 540000000003 | 41079447855 | `ad49216e9d1b7ec18eed792f391d65d9` | `1316ff4b54b099e353c8bdb1a28159fd` |
| 560000 | 560000000003 | 42281618156 | `ad49216e9d1b7ec18eed792f391d65d9` | `f377345b6befa7e332a7b80c198d7e5f` |
| 580000 | 580000000003 | 43483791800 | `ad49216e9d1b7ec18eed792f391d65d9` | `d6b5a915d2046a3005add14e2408fa82` |
| 600000 | 600000000003 | 44685958888 | `ad49216e9d1b7ec18eed792f391d65d9` | `768e5517907b59b46ee488fa3c575ec2` |
| 620000 | 620000000003 | 45888132491 | `ad49216e9d1b7ec18eed792f391d65d9` | `8a5ce67d3907673bfc618fa046b7187b` |
| 640000 | 640000000003 | 47090302867 | `ad49216e9d1b7ec18eed792f391d65d9` | `e6009e0581f95dce04ed4b98bfe464f3` |
