# Max Payne (2001)

## Release and setup

The PC release, version 1.0 (`MaxPayne.exe` 1.0.0.0), with no patch.
It draws through the built-in Windows 98 SE's Direct3D 8, by its
`e2_d3d8_driver_mfc.dll`. `files.json` has the XXH3-128 of the program,
its engine's libraries, its `MSVCRT.DLL` and the disc image.

- `--arg game=DIR` is the C: drive of the built-in Windows 98 SE, under
  an overlay: Windows' files and the game installed in
  `C:\Program Files\Max Payne`.
- `--arg disc=CUE` is the cue sheet of the game's disc, mounted as a
  read-only CD-ROM on D:.

## Scene: intro-menu

    python fixtures/run.py fixtures/max-payne/intro-menu.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=CUE --limit 900

- **What it runs:** `MAXPAYNE.EXE` from `[autoexec]`, with one click
  at (526, 114) at 5 s, which the screen at 10 s shows no effect of.
  The intro runs to the main menu, up by 70 s. Stops at 5 s, then
  every 2.5 s from 10 s to 70 s.
- **Setup:** `toadforce.conf`, the `svga_toadforce` machine with a
  Pentium II, 256 MB, the built-in Windows 98 SE. The ToadForce draws
  with OpenGL, which the plan checks at each stop. 100000 cycles, from
  1999-06-01 12:00:00.
- **What it reaches:** Direct3D 8's device calls: SetTexture, the
  state setters and draws, 4,608 draws by 70 s.
- **Limits:** it doesn't start a level.

## Results

From a build of b9c656861. Each row gives the emulated time, the
instruction count, and the XXH3-128 of the picture and of the named
answers at the stop.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 5000 | 5000000010 | 38353118 | none | `9a0d3e6fa0c73e131ed587e24ec867e5` |
| 10000 | 10013350140 | 46026101 | `987ead317356463b3f6aa18d7745f98b` | `9a0d3e6fa0c73e131ed587e24ec867e5` |
| 12500 | 12500000010 | 46030768 | `987ead317356463b3f6aa18d7745f98b` | `9a0d3e6fa0c73e131ed587e24ec867e5` |
| 15000 | 15013350140 | 46035431 | `ad53d322f6ffd58586bb145b45bb91be` | `9a0d3e6fa0c73e131ed587e24ec867e5` |
| 17500 | 17500000010 | 46040057 | `2ab60ec68966ebc1eaa9f24f76092ae4` | `9a0d3e6fa0c73e131ed587e24ec867e5` |
| 20000 | 20013350140 | 46044724 | `1752f087e72ef0b560443d65353291fb` | `9a0d3e6fa0c73e131ed587e24ec867e5` |
| 22500 | 22500000010 | 46049386 | `eb078705d7dd9ab60d472999a04bbf51` | `9a0d3e6fa0c73e131ed587e24ec867e5` |
| 25000 | 25013350140 | 46054031 | `b36f4c2e323700dfbfe51877d9acbc8e` | `9a0d3e6fa0c73e131ed587e24ec867e5` |
| 27500 | 27500000010 | 46058682 | `e6afa1525407313326219a503fe55fdf` | `9a0d3e6fa0c73e131ed587e24ec867e5` |
| 30000 | 30013350140 | 46063362 | `158f042641703da8a30ecec9f57b5baa` | `9a0d3e6fa0c73e131ed587e24ec867e5` |
| 32500 | 32500000010 | 46067973 | `f9acdfa1485b571473ee19c4dac41ddf` | `9a0d3e6fa0c73e131ed587e24ec867e5` |
| 35000 | 35013350140 | 46072652 | `f50827bace78bf4672b13e02de4e4453` | `9a0d3e6fa0c73e131ed587e24ec867e5` |
| 37500 | 37500000010 | 46077302 | `340846307f1479ff559db43a557d684e` | `9a0d3e6fa0c73e131ed587e24ec867e5` |
| 40000 | 40013350140 | 46081945 | `a07717b4f4c3cb3ec184fee232131c9e` | `9a0d3e6fa0c73e131ed587e24ec867e5` |
| 42500 | 42500000000 | 73024961 | `73d8ad4e3fb75497bce14bb726fcf42b` | `e64e4d9ade56a1bb2e91e49800763f71` |
| 45000 | 45000000000 | 299299975 | `eac563d8b828794b905b59fa4dd6ceea` | `bf0186e1438ff2682439c50efaede169` |
| 47500 | 47500000000 | 529332142 | `eac563d8b828794b905b59fa4dd6ceea` | `bf0186e1438ff2682439c50efaede169` |
| 50000 | 50000000000 | 768874053 | `eac563d8b828794b905b59fa4dd6ceea` | `bf0186e1438ff2682439c50efaede169` |
| 52500 | 52500000000 | 1014450941 | `75621385a1cf300c8a160ed709576677` | `22d66bfd6961312f9430b72c5afe6216` |
| 55000 | 55000000000 | 1260705197 | `76b75864a93e21db797b131fa42ce312` | `634a1a9427540f610ca74b3b825aa6bb` |
| 57500 | 57500000000 | 1507333956 | `76b75864a93e21db797b131fa42ce312` | `634a1a9427540f610ca74b3b825aa6bb` |
| 60000 | 60000000000 | 1751328957 | `300545a7d2d950e22ee3ec6d42e23b7a` | `c43a1e7766b282f230d5dcd756ed1c4f` |
| 62500 | 62500000000 | 1982171290 | `a8b2ecd4ea1276a2bb56c0ca5337fbd1` | `99bc87df846b518f19c7c91dce05d0a6` |
| 65000 | 65000000000 | 2228300195 | `025722e81179bdbad6e877d6fad28e23` | `7d6abe2fde23b12fa64bb31533c21a3e` |
| 67500 | 67500000000 | 2294846816 | `8c6749a90ec2dfe953724cf6b1f63257` | `b6adddc596efb0e23eea5b8d3d590900` |
| 70000 | 70000000010 | 2333184733 | `8c6749a90ec2dfe953724cf6b1f63257` | `9b4e4e7e4067da7287a533a2c9d00109` |
