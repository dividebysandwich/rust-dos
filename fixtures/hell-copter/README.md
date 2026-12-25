# Hell-Copter (1998)

## Release and setup

The European CD (Ubi Soft, English, French and German), also sold as
Vulture, of an unknown version and without a patch. The CD's setup
installed it (Maximum) on the emulator's built-in Windows 98 SE, into
`C:\Program Files\Ubisoft\HellCopter`. `files.json` has the XXH3-128 of
`HCopter.exe`, of the built-in Windows' registry file, and of the CD's CUE
sheet and image.

- `--arg game=DIR` is that C: drive. The run puts an overlay on it.
- `--arg disc=CUE` is the CUE sheet of an image with whole 2352-byte
  sectors, which is D:, in a folder without a subchannel file. The game's
  SafeDisc check reads the CD's bad sectors, so an ISO doesn't do.

`voodoo3.conf` is the built-in Windows 98 SE with a Voodoo3 drawn in
software, `pentium_iii` and 128 MB, and starts the game. `toadforce.conf`
is the same with a ToadForce. Both have a 16-bit desktop, as the plans wait
for a picture of it. 150000 cycles, from 1999-06-01 12:00:00. The game
draws with Direct3D at 640x480.

## Scene: mission-1

    python fixtures/run.py fixtures/hell-copter/mission-1.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=CUE

- **What it runs:** the game from power-on. Enter takes the video driver
  (`video`), Escape skips the films, and Start game (`menu`) asks for a
  pilot (`pilots`), who gets the name "ace". The first mission's briefing
  (`briefing`) starts it, and from the first frame of the level the
  helicopter flies ahead and turns right.
- **What it reaches:** vertex fog in Direct3D 5: a HAL device made through
  `IDirect3D2`, D3DLVERTEX and D3DVERTEX vertices, and linear, black fog
  from 175 to 245 set with SetLightState. The world matrix is the
  identity and the camera is in the projection matrix, so the fog has to
  go by the projected w. By z after the world and view matrices the whole
  level is black but for its lights and shots (#5040).
- **Limits:** 11 s of one level. No mission is completed.

## Scene: mission-1-death

    python fixtures/run.py fixtures/hell-copter/mission-1-death.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=CUE

- **What it runs:** the game from power-on, through the menu and a new
  pilot named "ace" into the first mission. The helicopter flies ahead for
  a minute, into the enemy's fire, and is shot down (`failed`).
- **What it reaches:** the film after a death. The game opens it by a wrong
  name through AMSTREAM and looks at no result, so it uses the sample of a
  multimedia stream without a film (#5124). With `CreateSample` failing, the
  game ends at the prompt. With a sample, it shows the mission's statistics
  (`statistics`).
- **Limits:** one mission, which fails.

## Results of mission-1

Two runs of one build were identical. Main is 407b0836c, where the level
is black. The branch is the fix for #5040 on a later main, which starts the
program one instruction sooner. Every input goes after a wait for the
picture it needs, and the level's stops count from the first time it sets
its projection matrix.

Main, `voodoo3`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 1000 | 1000000010 | 46068174 | none | `5a36a53980e5db3850c53d3eac31dd92` | 0 |
| video+500 | 7930000010 | 692571368 | `d5cf49ce7f27a9ae35012181e1098105` | `5a36a53980e5db3850c53d3eac31dd92` | 0 |
| films+4000 | 12110000010 | 719578923 | none | `53c367cd582f0cee8f116f4336a2d60b` | 24485 |
| menu+500 | 14004000010 | 903912418 | `b8db12ff2d481a0727ccd5f0f07d36c7` | `703c9ee5117f59fe45eff4de18c3ec56` | 8448 |
| pilots+500 | 15444000010 | 951460061 | `bed4350eb1defe8928a2b5328f5f8157` | `83aeccbc4304d29b339f3170284c816e` | 30208 |
| briefing+500 | 21712000010 | 1045775131 | `307ea35b661595d678439464197aeb82` | `53ee542286aa4c12a2b81416e4793f0d` | 32768 |
| level+3000 | 29240000003 | 1890676427 | `a7d446d118fbbe9018c48715cf36781a` | `1050ddcc8a912255c24f3e949cfd4ffb` | 32768 |
| level+5000 | 31240000003 | 2186861863 | `f71a68f41caa531e110a6c953f936156` | `cde26f58595ba5713ccbe779ecf22f17` | 6656 |
| level+8000 | 34240000003 | 2631061975 | `5d992f537992703525904f03a83b3091` | `73053293b296235a4a878d0698c2b352` | 13056 |
| level+11000 | 37240000803 | 3075326939 | `e672f8a983bf07a6722b2ebaa0621512` | `55008fd566f7931e12c0b45dd19fbdc1` | 15616 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| video | wait_frame | 7430000010 | 692570215 | 6420 |
| films | wait_mode | 8110000003 | 717281051 | 0 |
| menu | wait_frame | 13504895456 | 901480621 | 1214 |
| pilots | wait_frame | 14944488036 | 949777819 | 284 |
| briefing | wait_frame | 21212502396 | 1035728317 | 502 |
| level | wait_address | 26240000003 | 1446278380 | 3869 |

Main, `toadforce`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 1000 | 1000000010 | 46068174 | none | `5a36a53980e5db3850c53d3eac31dd92` | 0 |
| video+500 | 8230000010 | 692588952 | `d5cf49ce7f27a9ae35012181e1098105` | `5a36a53980e5db3850c53d3eac31dd92` | 0 |
| films+4000 | 12410000010 | 719596507 | none | `53c367cd582f0cee8f116f4336a2d60b` | 24485 |
| menu+500 | 14359000010 | 903918384 | `b8db12ff2d481a0727ccd5f0f07d36c7` | `5577d644a73de9c68e54558e3582243b` | 8960 |
| pilots+500 | 15846000010 | 951457455 | `bed4350eb1defe8928a2b5328f5f8157` | `5f68b657504bf1ae623f2c4b87cce2cf` | 32256 |
| briefing+500 | 22313595363 | 1045768303 | `307ea35b661595d678439464197aeb82` | `a8b6af1a5deb6de73f8da9fafd979590` | 32768 |
| level+3000 | 30110000003 | 1891825478 | `35e4fd889ce39a72b72a30f5adf59d7d` | `ac2ee56333bed2c9a5dce39bd3d56aa4` | 32768 |
| level+5000 | 32110000003 | 2188998727 | `7eb56017e616d7f4f7a9a71ee2a967e4` | `5459d1fd20996d782801673cc4829382` | 6400 |
| level+8000 | 35110000003 | 2634671063 | `aa63d8794154c671925cb2e06a9890e4` | `f5c49a2e805e5ecae1a80870ab3f5677` | 13568 |
| level+11000 | 38110000003 | 3080411784 | `7f6117aee0c598da9c848777cf0f2059` | `0d651295b2dc30d22f90eb925d7fd3f1` | 16128 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| video | wait_frame | 7730000010 | 692587799 | 6720 |
| films | wait_mode | 8410000003 | 717305260 | 0 |
| menu | wait_frame | 13859416090 | 901498261 | 1269 |
| pilots | wait_frame | 15346758096 | 949783396 | 336 |
| briefing | wait_frame | 21810000003 | 1035416854 | 699 |
| level | wait_address | 27110000003 | 1445933018 | 4139 |

The branch, `voodoo3`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 1000 | 1000000010 | 46068173 | none | `5a36a53980e5db3850c53d3eac31dd92` | 0 |
| video+500 | 7930000010 | 692571367 | `d5cf49ce7f27a9ae35012181e1098105` | `5a36a53980e5db3850c53d3eac31dd92` | 0 |
| films+4000 | 12110000010 | 719578922 | none | `53c367cd582f0cee8f116f4336a2d60b` | 24485 |
| menu+500 | 14004000010 | 903912417 | `b8db12ff2d481a0727ccd5f0f07d36c7` | `703c9ee5117f59fe45eff4de18c3ec56` | 8448 |
| pilots+500 | 15444000010 | 951460060 | `bed4350eb1defe8928a2b5328f5f8157` | `83aeccbc4304d29b339f3170284c816e` | 30208 |
| briefing+500 | 21712000010 | 1045775130 | `307ea35b661595d678439464197aeb82` | `53ee542286aa4c12a2b81416e4793f0d` | 32768 |
| level+3000 | 29240000003 | 1890676426 | `a221cab7e406e5190d235d1fe662665d` | `1050ddcc8a912255c24f3e949cfd4ffb` | 32768 |
| level+5000 | 31240000003 | 2186861862 | `2932b33247c05cb10027dff1f7f8057a` | `cde26f58595ba5713ccbe779ecf22f17` | 6656 |
| level+8000 | 34240000003 | 2631061974 | `e131bc66efcdd2c6951050ce490c8100` | `73053293b296235a4a878d0698c2b352` | 13056 |
| level+11000 | 37240000803 | 3075326938 | `f1bb62df738d1ccc65e7c273ba23e732` | `55008fd566f7931e12c0b45dd19fbdc1` | 15616 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| video | wait_frame | 7430000010 | 692570214 | 6420 |
| films | wait_mode | 8110000003 | 717281050 | 0 |
| menu | wait_frame | 13504895456 | 901480620 | 1214 |
| pilots | wait_frame | 14944488036 | 949777818 | 284 |
| briefing | wait_frame | 21212502396 | 1035728316 | 502 |
| level | wait_address | 26240000003 | 1446278379 | 3869 |

The branch, `toadforce`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 1000 | 1000000010 | 46068173 | none | `5a36a53980e5db3850c53d3eac31dd92` | 0 |
| video+500 | 8230000010 | 692588951 | `d5cf49ce7f27a9ae35012181e1098105` | `5a36a53980e5db3850c53d3eac31dd92` | 0 |
| films+4000 | 12410000010 | 719596506 | none | `53c367cd582f0cee8f116f4336a2d60b` | 24485 |
| menu+500 | 14359000010 | 903918383 | `b8db12ff2d481a0727ccd5f0f07d36c7` | `5577d644a73de9c68e54558e3582243b` | 8960 |
| pilots+500 | 15846000010 | 951457454 | `bed4350eb1defe8928a2b5328f5f8157` | `5f68b657504bf1ae623f2c4b87cce2cf` | 32256 |
| briefing+500 | 22313595363 | 1045768302 | `307ea35b661595d678439464197aeb82` | `a8b6af1a5deb6de73f8da9fafd979590` | 32768 |
| level+3000 | 30110000003 | 1891825477 | `cf641d512a585beeec44e80cdf00c641` | `ac2ee56333bed2c9a5dce39bd3d56aa4` | 32768 |
| level+5000 | 32110000003 | 2188998726 | `6be50e10a35b8343b3e46db63a3c33dc` | `5459d1fd20996d782801673cc4829382` | 6400 |
| level+8000 | 35110000003 | 2634671062 | `3634425f004a15080eced86b762e7913` | `f5c49a2e805e5ecae1a80870ab3f5677` | 13568 |
| level+11000 | 38110000003 | 3080411783 | `22b92d8a2e0d197b41ababe19a9d5dfd` | `0d651295b2dc30d22f90eb925d7fd3f1` | 16128 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| video | wait_frame | 7730000010 | 692587798 | 6720 |
| films | wait_mode | 8410000003 | 717305259 | 0 |
| menu | wait_frame | 13859416090 | 901498260 | 1269 |
| pilots | wait_frame | 15346758096 | 949783395 | 336 |
| briefing | wait_frame | 21810000003 | 1035416853 | 699 |
| level | wait_address | 27110000003 | 1445933017 | 4139 |

## Results of mission-1-death

Main is 407b0836c, where the last stop is the prompt after an access
violation. The branch is the fix for #5124, whose last stop is the
statistics. Its build also has the fix for the black mission of #5040, which
changes the level's pictures and starts the program one instruction sooner.
Two runs of it are identical. Every input goes after a wait for the picture
it needs, and the level's stops count from the first time it sets its
projection matrix.

Main:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 1000 | 1000000010 | 46068174 | none | `5a36a53980e5db3850c53d3eac31dd92` | 0 |
| video+500 | 7930000010 | 692571368 | `d5cf49ce7f27a9ae35012181e1098105` | `5a36a53980e5db3850c53d3eac31dd92` | 0 |
| films+4000 | 12110000010 | 719578923 | none | `53c367cd582f0cee8f116f4336a2d60b` | 24485 |
| menu+500 | 14004000010 | 903912418 | `b8db12ff2d481a0727ccd5f0f07d36c7` | `703c9ee5117f59fe45eff4de18c3ec56` | 8448 |
| pilots+500 | 15444000010 | 951460061 | `bed4350eb1defe8928a2b5328f5f8157` | `83aeccbc4304d29b339f3170284c816e` | 30208 |
| briefing+500 | 21712000010 | 1045775131 | `307ea35b661595d678439464197aeb82` | `53ee542286aa4c12a2b81416e4793f0d` | 32768 |
| level+3000 | 29240000003 | 1890676427 | `a7d446d118fbbe9018c48715cf36781a` | `1050ddcc8a912255c24f3e949cfd4ffb` | 32768 |
| level+33000 | 59240000003 | 6333156701 | `25f28c2d3527f279d89da9c18f18984e` | `f7608b1f22ca379a5e9476864acf4480` | 28160 |
| level+63000 | 89240000003 | 10775706827 | `228644b44376a0e38ed549796e77093d` | `3040fea111861e01142901e0f3eb8281` | 24832 |
| level+113000 | 139240000003 | 18173553796 | `4f6608e5ee61c1ea7e51f9092c7a074b` | `9be9c707873d149385ba1952c39decd8` | 32768 |
| level+123000 | 149240000010 | 18321584129 | `c658513b697cb069cc5cc535a73ad9f1` | `0f2e1918f03d96cf45ad46dc989c20bf` | 2304 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| video | wait_frame | 7430000010 | 692570215 | 6420 |
| films | wait_mode | 8110000003 | 717281051 | 0 |
| menu | wait_frame | 13504895456 | 901480621 | 1214 |
| pilots | wait_frame | 14944488036 | 949777819 | 284 |
| briefing | wait_frame | 21212502396 | 1035728317 | 502 |
| level | wait_address | 26240000003 | 1446278380 | 3869 |

The branch:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 1000 | 1000000010 | 46068173 | none | `5a36a53980e5db3850c53d3eac31dd92` | 0 |
| video+500 | 7930000010 | 692571367 | `d5cf49ce7f27a9ae35012181e1098105` | `5a36a53980e5db3850c53d3eac31dd92` | 0 |
| films+4000 | 12110000010 | 719578922 | none | `53c367cd582f0cee8f116f4336a2d60b` | 24485 |
| menu+500 | 14004000010 | 903912417 | `b8db12ff2d481a0727ccd5f0f07d36c7` | `703c9ee5117f59fe45eff4de18c3ec56` | 8448 |
| pilots+500 | 15444000010 | 951460060 | `bed4350eb1defe8928a2b5328f5f8157` | `83aeccbc4304d29b339f3170284c816e` | 30208 |
| briefing+500 | 21712000010 | 1045775130 | `307ea35b661595d678439464197aeb82` | `53ee542286aa4c12a2b81416e4793f0d` | 32768 |
| level+3000 | 29240000003 | 1890676426 | `a221cab7e406e5190d235d1fe662665d` | `1050ddcc8a912255c24f3e949cfd4ffb` | 32768 |
| level+33000 | 59240000003 | 6333156700 | `0371415f44b1d949c4b2dcfa21a977a9` | `f7608b1f22ca379a5e9476864acf4480` | 28160 |
| level+63000 | 89240000003 | 10775706826 | `8e275f28216c8632ae12f512c9f04fe9` | `3040fea111861e01142901e0f3eb8281` | 24832 |
| level+113000 | 139240000003 | 18173553795 | `7927c08c46b33eebd68bf9a76718b4fc` | `9be9c707873d149385ba1952c39decd8` | 32768 |
| level+123000 | 149240000010 | 18570314430 | `cb308dcaa813e0967104fbb12666bb18` | `762405bde9b10c1a55d1e8b67f0f0402` | 13312 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| video | wait_frame | 7430000010 | 692570214 | 6420 |
| films | wait_mode | 8110000003 | 717281050 | 0 |
| menu | wait_frame | 13504895456 | 901480620 | 1214 |
| pilots | wait_frame | 14944488036 | 949777818 | 284 |
| briefing | wait_frame | 21212502396 | 1035728316 | 502 |
| level | wait_address | 26240000003 | 1446278379 | 3869 |
