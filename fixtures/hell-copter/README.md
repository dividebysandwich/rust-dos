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
software, `pentium_iii` and 128 MB, and starts the game. It has a 16-bit
desktop, as the plan waits for a picture of it. 150000 cycles, from
1999-06-01 12:00:00. The game draws with Direct3D at 640x480.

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

## Results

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
