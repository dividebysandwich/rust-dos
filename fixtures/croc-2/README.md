# Croc 2 (PC)

## Release and setup

The English Windows release by Argonaut and Fox Interactive (1999), from
its CD, of an unknown version and without a patch. The CD's setup installed it on the emulator's built-in Windows
98 SE, into `C:\Program Files\Fox\Croc 2`. `files.json` has the XXH3-128
of `Croc2.exe`, of `ads.dll`, of the built-in Windows' registry file with
the game's settings, and of the CD image.

- `--arg game=DIR` is that C: drive. The run puts an overlay on it.
- `--arg disc=FILE` is the CD image, which is D:.

`voodoo3.conf` is the built-in Windows 98 SE with a Voodoo3 drawn in
software, `pentium_iii` and 128 MB, and starts the game. `toadforce.conf`
is the same with a ToadForce. Both plans run at 200000 cycles from
1999-08-01 12:00:00. The game draws with Direct3D at 640x480.

    python fixtures/run.py fixtures/croc-2/title.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

## Scene: title

- **What it runs:** the logos and the intro play until the title menu is
  up (`title`, 130 s). Down twice and Enter opens Options, where the
  cursor starts on Return To Main Menu. Up twice and Enter opens Sound
  Options, and up four times and Enter opens Volume Controls (`volume`,
  157 s), with its three bars.
- **What it reaches:** plain coloured triangles with a texture bound to
  stage 0, COLOROP DISABLE and an ALPHAOP that names the texture, in the
  title's sky and the volume bars (#4706).

## Scene: village

- **What it runs:** Enter at the title starts New Game, and Enter again
  takes the player's initials as they are. The game asks for a place to
  save: Right goes to the second, empty one. The film of Croc on the
  beach follows (`croc-close`, 200 s, and `croc-seesaw`, 230 s), and
  the game starts in Sailor Village (`village`, 280 s), where the first
  Gobbo talks to Croc.
- **What it reaches:** the same triangles on Croc's head and eyes, the
  film's and the village's textures and the text boxes.
- **Limits:** Croc isn't moved. All input is at fixed times, with no wait
  for each screen, so a build that reaches a screen at another time sends
  it to another one.

## Results

Main is 407b0836c. The branch is the fix for #4706 merged with main and
other open changes, as a local build. The picture is the XXH3-128 of the
screenshot's RGB pixels.

| Scene | Setup | Build | Stop | Instructions | Picture |
|---|---|---|---|---|---|
| title | voodoo3 | main | `title` | 9571818381 | `31379dc44cc804835c35e1c2636ab8df` |
| title | voodoo3 | main | `volume` | 10993322454 | `94ca625c7603e05643f62959960d54e6` |
| title | voodoo3 | branch | `title` | 9571818381 | `b7210be6e9002f958a8d7cfd6cf74119` |
| title | voodoo3 | branch | `volume` | 10993322454 | `37d1bc624443634b5abd57b966e514a1` |
| title | toadforce | branch | `title` | 9567704810 | `39a07d2928d4e098b5317160440f85ad` |
| title | toadforce | branch | `volume` | 10991625808 | `204e92ad7fc5ef5b12e7a3efb6e85aad` |
| village | voodoo3 | main | `croc-close` | 13975082979 | `250f6f79c19ceb4427aa37d52ad5ad23` |
| village | voodoo3 | main | `croc-seesaw` | 16129066040 | `c877158eff070b43dda2b7aaa783a94a` |
| village | voodoo3 | main | `village` | 20281015829 | `36d8261e641f3cc3f054af8fec2b2c13` |
| village | voodoo3 | branch | `croc-close` | 13975082979 | `a842687e7dc887c94680367bd6f306fd` |
| village | voodoo3 | branch | `croc-seesaw` | 16129066040 | `0965e2c1ea096dedde248bdab91b398e` |
| village | voodoo3 | branch | `village` | 20281015829 | `f6a7e501c2a398dca3c7ae4415f292f8` |
| village | toadforce | branch | `croc-close` | 13972569859 | `203647e3079c8fbb0d869b5f96d422a8` |
| village | toadforce | branch | `croc-seesaw` | 16126560610 | `468bd04d04a1dec6dfee65c201a55da1` |
| village | toadforce | branch | `village` | 20275619128 | `90c3626af6a86b98db68118a54b2eca4` |

On main the title's sky has a black band with pieces of another texture,
the three volume bars are streaks, and Croc's head and eyes have dark
patches. On the branch the Voodoo3 draws them as the ToadForce does.
