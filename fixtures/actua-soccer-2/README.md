# Actua Soccer 2 (1997, Packard Bell Dutch CD)

## Release and setup

The Packard Bell CD, installed with its own setup on the built-in
Windows 98 SE. The game's exact version is unknown. The XXH3-128 of
`footwin.exe` and of the disc image are in `files.json`. Nothing else
in the install is, so another install can give other results.

- `--arg game=DIR` is the folder that the install is in: C: in the
  machine, with `Program Files\Gremlin Interactive\Actua Soccer 2` in
  it and the registry file `REGISTRY.REG` that the built-in Windows
  reads at the root.
- `--arg disc=FILE` is the game's CUE sheet, which is D:.

## Scene: d3d3-practice

    python fixtures/run.py \
        fixtures/actua-soccer-2/d3d3-practice.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `FOOTWIN.EXE`. Escape and Enter go past the intro
  and the title. The plan opens Sound/Video, goes to its second page
  and picks 640x400 D3D 3, then starts a Practice Game, Argentina
  against Australia, and goes past the Controllers screen into the
  match. Three clicks on Next (at 44.5, 46 and 50.3 s) and 16 presses
  of Down change nothing; the click at 52 s turns the page. The stops
  go to 125 s.
- **Setup:** `toadforce.conf`, the built-in Windows 98 SE, a ToadForce
  drawn in software (checked at every stop), `pentium_ii`, 128 MB, the
  install as C: with an overlay, and the disc as D:. 150000 cycles, from
  1998-09-01 12:00:00.
- **What it reaches:** the main menu at 40 s, the Sound/Video list's
  second page at 53.5 s, the teams at 75 and 79 s, the match screen at
  95 s, the Controllers screen in 3D at 115 s and the match at 125 s.
  D3D 3 is Direct3D's RGB device: the match's `IDirect3D2_CreateDevice`
  is called with `IID_IDirect3DRGBDevice` (A4665C60-2673-11CF-A31A-
  00AA00B93356), read from the game's memory while the plan was
  recorded.
- **Limits:** nothing is pressed in the match, so the stops show its
  kick-off.

### Results

Build: #3270 at d3f750b4e. One run of main at 03e0dec25 gave the same
machine's results at every stop (`fixtures/compare.py`): pictures,
instruction counts and `activity.flips`. Its `activity.frames_drawn`
is one higher from the stop at 34 s on, before the game makes any
Direct3D device. That counter counts the frames the host shows, from
DirectDraw's presents and GDI's changes, which #3270 doesn't touch.
#3223, which changes how DirectDraw gives up the screen, is in the
branch's base and not in 03e0dec25; whether it makes the difference
wasn't checked. Both runs were on one PC.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 20000 | 20009240043 | 8250615 | `df2fd05c42ec02da54fb43c912e93bef` | `2f9a64fb879cc0c553d5170acaef9660` |
| 28000 | 28000000003 | 759795823 | `7f126ebbd8cfa8a04fc9381d0158a666` | `f7f9d080f956976e75a825524b8e4268` |
| 34000 | 34000208723 | 1200990625 | `b700b4b4c1f41df3d7082a4790f42bd5` | `b585c5425b05e5380daf6093e51cc99c` |
| 40000 | 40000063756 | 1821174265 | `74d8d0bef9778f53979046cfd01a5671` | `500d3ea1d1315fea0b5e3fd374792459` |
| 40300 | 40300057390 | 1855982117 | `802404ab4e03a50c99d0ffcc58f69803` | `aa32397e3275bb1b10f951c6f86e15cd` |
| 43000 | 43000000003 | 2221811879 | `3a19f1ad0baf36cd5b822f0b984e6bb1` | `4f75548a84fe394287d841f0f07c83b3` |
| 43300 | 43300000003 | 2264951363 | none | `7358ff9561271e3700747635f46ad748` |
| 44500 | 44500000003 | 2437509523 | `bf82911df5e6ca25dd81ab74a2402a46` | `87c371d288347f9db32bccb54fcd962d` |
| 46000 | 46000000003 | 2653053617 | `bf82911df5e6ca25dd81ab74a2402a46` | `f64b0d52a614a2c490203c2588803c2f` |
| 50000 | 50000000003 | 3228229455 | `bf82911df5e6ca25dd81ab74a2402a46` | `b7cdc81497c80c194a622fb87a4c1291` |
| 50300 | 50300000003 | 3271369022 | none | `155cb22f1574f0e048b3edd6bdfa01c0` |
| 51500 | 51500000003 | 3443927095 | `657f6769b977ef07daac20cd3f1f6aa3` | `5894c854fc4f4852ee4a002c7899251d` |
| 52000 | 52000000003 | 3515826318 | none | `b7a90c3b371ea426615a4bab04b5b0cd` |
| 53500 | 53500000003 | 3731678059 | `7418ff1bafa4075afde7ed74e17f1048` | `7d60d4b190900482c31157ad76c4df3a` |
| 54000 | 54000000003 | 3803577967 | none | `d80a59a07911f0ec9fc55fc51688f1b7` |
| 56000 | 56000000003 | 4091330254 | `4ba1232c856261b34770a0a2bd40ae14` | `ecfd7b13aa4b4f7c84e8605888169dd9` |
| 56500 | 56500000003 | 4163383545 | none | `891c95665db8f3018f6c8a29395cd9ea` |
| 59000 | 59000000003 | 4452850629 | `0b16acaefb74ebefade5c639716ba06f` | `e4c4ad71aae05361a829425584bc0e12` |
| 59500 | 59500000003 | 4506469948 | none | `a8e4a6e3ab4b880126e64d9f9a492da8` |
| 63000 | 63000000003 | 4733803551 | `9168d91f53faf0f358d4e59118ca0710` | `5c90157635fe08e38836483fd834c094` |
| 75000 | 75000000003 | 6451682094 | `59f26710efa1b830fe7bc3f692f5c34a` | `4f4342bc2c73245c8e53b8a02aeb4e63` |
| 75500 | 75500000003 | 6524363957 | none | `46c36fba8895c81dd7a7db8ee3f98def` |
| 77000 | 77000000003 | 6742102264 | none | `01e71482c444d9a7aa348eb42abd8187` |
| 77500 | 77500000003 | 6814783897 | none | `fc9f78909bf616dd30b4a8e1f868dac1` |
| 79000 | 79000000003 | 7032675989 | `01fbb55884ebd8e3f73d8d2b023be6fc` | `7abe8f37cd18efc11ac7e2d7b8007f65` |
| 79500 | 79500000003 | 7105357939 | none | `77b093be00aa257b89694662ac16367c` |
| 95000 | 95000000003 | 9320090956 | `76f83d1048f3d8ef12762a24d0e8c811` | `3a3a34405b199ccd6aea1ad470a2d2fd` |
| 115000 | 115000000003 | 12277628223 | `4a43359c51b019054672b726ad253e02` | `8243e78d75ccb0bef976af4b9431cbaf` |
| 125000 | 125000000003 | 12628023701 | `c8081c89b3cb1a5eaa8a96691d922a0e` | `1bd6f78f4a9f10e9973bb99ed801ea90` |
