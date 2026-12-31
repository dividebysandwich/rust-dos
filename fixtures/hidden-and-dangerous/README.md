# Hidden & Dangerous (1999)

## Release and setup

GOG's release, version 1.3. `files.json` has the XXH3-128 of the program,
its libraries and its data files. `--arg game=DIR` is a folder with the
installed game in `HD`; it is C: in the machine, under an overlay.

The game refuses to start without the keys its setup leaves in the
registry. `voodoo3.conf` writes the three it reads (`Install dir`,
`Install target dir` and `Install type`) and imports them before the game
starts.

## Scene: first-mission

    python fixtures/run.py \
        fixtures/hidden-and-dangerous/first-mission.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `H&D.EXE` twice from power-on. The first start shows
  the game's setup dialog, which Enter accepts with the Direct3D device it
  found. The second plays the opening films, which the plan skips, takes
  the player name `probe`, and starts the first campaign: its opening
  scene, the briefing and mission 1.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE at 640x480 and a
  Voodoo3 drawn in software (checked at every stop), with no game fixes,
  300000 cycles, from 1999-09-01 12:00:00.
- **What it reaches:** the opening scene of the campaign from 58 s to
  86 s, a dirt road through a wood to a crashed plane, with mountains and
  a cloudy sky behind it; the briefing from 143 s to 167 s; and mission 1
  at its start from 221 s to 236 s.
- **What it is for:** for each large object the game sets Direct3D's clip
  status, processes the corners of the object's box with `ProcessVertices`
  and reads the clip status again, and it leaves the object out if all
  corners are past one side of the view. A wrong clip status shows as a
  missing sky, ground or mountains (#2905).
- **Limits:** the input is at fixed times, with no waits. The player gives
  no orders in the mission.

### Results

Build: e80087701, on Windows, `--profile quick`. The plan was played from
that commit's files. A build of an earlier commit with the same fix,
3a88db65d, gave the same pictures at the same instructions.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 8000 | 8000000043 | 1624237201 | `1d3ca24617e3e1ad5672fe5286e5033a` | `4a1b5d17c326c9877a4318ae6516c775` |
| 12000 | 12000000003 | 1820561506 | `e2f25f1056f3177523380ef09a30cf95` | `4a1b5d17c326c9877a4318ae6516c775` |
| 28000 | 28000000003 | 2113376665 | `be44d8ecf963300662691c7defbe04c3` | `3b810944f664ff2e9f551b9d1c4248ad` |
| 32000 | 32000000003 | 2130017098 | `35312030fd52b3f093025359c0b49702` | `3b4d9c064e336d46c47639e0b3a578bf` |
| 35000 | 35000000003 | 2144843874 | `e1f399859c59fff242439430d9cf50d9` | `d6366a0f3267f3d1225d7cdd6727286c` |
| 38000 | 38000000003 | 2158258784 | `05677efbb30313948dffb28f169c9423` | `26560b9e4268a6320831272f67fdeec2` |
| 40000 | 40000000003 | 2166607855 | `9e67c899a1cff4e6599a576ea3bbb256` | `707214cca1a81a4431e569b891e1ae01` |
| 42000 | 42000000003 | 2176184118 | `59a01bd2e0c24633ac68a1fbdc10e387` | `55ec80abaa43fc4d49442a551137ddf0` |
| 47000 | 47000000003 | 2564906173 | none | `e43061ba25e16f32187e81bb30290d62` |
| 47300 | 47300000003 | 2566962431 | `d974c86e8de8cfe8f069cc2ca87b1489` | `251b63292f9cea7b1ff0bba0469f6501` |
| 47500 | 47500000003 | 2568640973 | none | `67f6cf5508a89e58b7cbaea9563895da` |
| 51000 | 51000000003 | 2586925438 | none | `5eb0214b6d8cb3fe91f646b1cc0494bb` |
| 51300 | 51300000003 | 2588573322 | `d8f8f244433049ec28fdcc005bb6da11` | `4d5981c4fb359798f91248650985554f` |
| 51500 | 51500000003 | 2589683751 | none | `28e9094f6a6b7299fa40e04ebb55f7e8` |
| 54000 | 54000000056 | 3078375444 | `7ac6ab66557b3ecb73e2e7cc977a16cb` | `3dd971e5a17fc23bcf4a93075c1214d0` |
| 58000 | 58000000003 | 3240267807 | `6e4cae4b0a3cdc6a621b2c1ce409b57d` | `8afdaafa7bca34a524c1040aebad8a25` |
| 62000 | 62000000003 | 3400263185 | `119eddfa5e75838e1a99838b47c35718` | `c8d79ffca793d86511f6de04c9f80408` |
| 66000 | 66000000003 | 3549839624 | `b15195966baad99e28db6dda1a8f80d5` | `7e2848335c6b2f8f5e9ce244da8b27ca` |
| 70000 | 70000000000 | 3677332441 | `9df23ac72e4f7f461be56f3bdc5ce35c` | `694395f1ee86d417f15a9c97e5007090` |
| 74000 | 74000000003 | 3792975750 | `e65bd1e0cbd21880eee76f455b03a88d` | `fa6a98479c7646636ae33774ad7e5ae3` |
| 78000 | 78000000003 | 3911822012 | `3920272711a2ffd4252c0133fc25adb2` | `eedefaffd80cf2d1a46273b18e5c2af7` |
| 82000 | 82000000003 | 4057356248 | `56066f82d683ae1fd7188e7724b7a868` | `85fef7ecea365c4dcbde5191b8eae049` |
| 86000 | 86000000003 | 4134509425 | `59cacdb30e62156ac2459e3ff8a1b626` | `d259780023e32bf684cbe3fcc1f3778c` |
| 97000 | 97000000003 | 4620056469 | none | `213ed6ffa8966268dc7aadfe91e5f059` |
| 97300 | 97300000003 | 4621717016 | `12789066aad3dd1a888cdc55b479519f` | `eeb16911c079bc3d3aa04bef183f0d15` |
| 97500 | 97500000003 | 4622843435 | none | `b4694a99a7ecc2bae8b1b50175a39666` |
| 101000 | 101000000003 | 4974873138 | none | `aabf96a09ae8291372eac0499641fbc2` |
| 101300 | 101300000003 | 4976655810 | `cf02771cd21dfefea5cf33ef85af3205` | `9dc1e850ee1b12e8cffb9fe913a86131` |
| 101500 | 101500000003 | 4978079643 | none | `94d91b9cd987a262167d8019e8f689b3` |
| 105000 | 105000000003 | 4995294225 | none | `239efa8d173e4aca3c62c32e31dfe114` |
| 105300 | 105300000003 | 4996847046 | `e63c4d91b90fb48870b129da8d410ede` | `986e38a92b2e899c8de597ba761b88eb` |
| 105500 | 105500000003 | 4997889230 | none | `41053d456e68a44c6c6eda1ceef1d75a` |
| 109000 | 109000000003 | 5408096027 | none | `f99c06b38d029cf8a1a4db3f236462b7` |
| 109300 | 109300000003 | 5409564203 | `e674227b3921fbe551f07a126a5b5ff4` | `987d66c010a79fd2c46f21db487ad24a` |
| 109500 | 109500000003 | 5410574077 | none | `5d75acc46b523a1beff7af2fb036ea52` |
| 121000 | 121000000003 | 6067540101 | none | `47d8ee6394e2ef45a15d03fafec3ccf9` |
| 121300 | 121300000003 | 6069884603 | `9646a362691282e06d957430d93d5da8` | `d220f900aa08968cf40bc3ba0879a7a9` |
| 121500 | 121500000003 | 6071474297 | none | `b63872c38188cc9290738e4430ce39df` |
| 125000 | 125000000003 | 6435058683 | none | `4c845cef56b04a8bf1b679563d474710` |
| 125300 | 125300000003 | 6437060266 | `d02973eac5bc0785d7d7f36d7f50e18f` | `39468f7e7b47a90f139f244ba9169a6a` |
| 125500 | 125500000003 | 6438424900 | none | `5cebb7812c9a2c6094d179d9da4dfd6a` |
| 137000 | 137000000003 | 6730754223 | none | `da927046b64360cbf41a753e30aa9abc` |
| 137300 | 137300000003 | 6735197972 | `fcce60df7ebe914d96bb2c5f9e909215` | `30834bae62f556c0e18dea17945aaae9` |
| 137500 | 137500000003 | 6738196513 | none | `43acdd77037f62a535dda6c25aa10c99` |
| 143000 | 143000000003 | 7025372825 | `f322eccda0af7b8aeb0eb0047b1e13ec` | `f0fc491752dd234d0dc7c9b590e40d6e` |
| 149000 | 149000000003 | 7073450176 | `be746649ec2aae0c203e0b0958ee15ff` | `e0ff9ac20f6561bce25871733d4cbe00` |
| 157000 | 157000000003 | 7174589234 | `e354a3356dde3263ce5ffd72684daa17` | `625a3f2d56374e70c284c68a201b7d00` |
| 167000 | 167000000003 | 7286123501 | `36de78235660d9586a3dbcb1bf85bbe3` | `161c4c872cf24c61239e2c0f473c00fd` |
| 199000 | 199000000003 | 8049195345 | none | `61ee2c5f499130ffc02784c5e5472d26` |
| 199300 | 199300000003 | 8052616221 | `9265c40095b669b0a9922fbbffdb502b` | `e27482e65b39da522701167bc7e57b10` |
| 199500 | 199500000003 | 8054940212 | none | `4c0f4ef13a0c919547aa8d52951b495d` |
| 211000 | 211000000003 | 8216866486 | none | `a641899c17b549608f7a12d6a91cb0a6` |
| 211300 | 211300000000 | 8220938381 | `3f37f0469e1aa701004ac16b1c524ad5` | `be14dd4e073bc3149c2d4139bb6a7a95` |
| 211500 | 211500000000 | 8223640090 | none | `40650427ebd7a73c1b354bbe421cc53e` |
| 221000 | 221000000003 | 9596333455 | `cbe09b72b1fa9e7fc7ea4bf44d798144` | `034cc1943c90b41a1aac3a323093a3e2` |
| 226000 | 226000001013 | 9924796835 | `1b4e4a93abad7527cd3f89dfb3d16c3c` | `1e9ceba9be922b8a6f0afb48d82fc1a9` |
| 229000 | 229000000000 | 10135077954 | `877c14bc3e0b3f74cf20b7ce2c78526a` | `1e44caac6e1aeb73429885051435631d` |
| 230000 | 230000000003 | 10204758530 | `4b438e00d2b4e9fb6740404791960707` | `764bfbae701f4373d4f38916c06df32d` |
| 231000 | 231000000003 | 10273525169 | `8b52b55a65bd0dcbb731825fdc72034b` | `0c606bd087487defe33d8187401f0e0e` |
| 233000 | 233000000003 | 10408021825 | `01fdc9f48b0e7025a3babacfeec938e5` | `747d3d9deafc7725db6662c282a600f0` |
| 236000 | 236000000003 | 10609793336 | `498e5886a5c62c32ca34c2c8c949ca2a` | `28e90046e7f5b4bc8448e8a27a9144d4` |
