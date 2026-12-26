# Warhammer: Dark Omen (1998, CD)

## Release and setup

The English CD, installed with its own setup on the built-in Windows 98
SE. The game's exact version is unknown. The XXH3-128 of `ENGREL.EXE`
and of the disc image are in `files.json`. Nothing else in the install
is, so another install can give other results.

- `--arg game=DIR` is the folder that the install is in: C: in the
  machine, with `Program Files\Dark Omen` in it and the registry file
  `REGISTRY.REG` that the built-in Windows reads at the root. The
  install that the scene was recorded with had played on the ToadForce
  before, so its registry has the game's options; the plan picks the
  CPU renderer itself. Its save folder was empty.
- `--arg disc=FILE` is the game's CUE sheet, which is D:.

## Scene: cpu-tutorial

    python fixtures/run.py \
        fixtures/warhammer-dark-omen/cpu-tutorial.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `ENGREL.EXE`. Escape skips the intro at 30 s. The
  plan opens Options, picks CPU (software rendering), goes back to the
  main menu and starts the Tutorial. In the battle it scrolls up, ends
  the lesson with the banner's arrow and scrolls left. The stops go to
  66 s.
- **Setup:** `toadforce.conf`, the built-in Windows 98 SE, a ToadForce
  drawn in software (checked at every stop), `pentium_ii`, 128 MB, the
  install as C: with an overlay, and the disc as D:. 150000 cycles, from
  1998-09-01 12:00:00.
- **What it reaches:** the main menu at 36.5 s, Options at 40 s with
  CPU picked at 41.5 s, the menu again at 44 s, and the tutorial's
  battle from 54 to 66 s. The battle draws with Direct3D's Ramp device:
  `IDirect3D2_CreateDevice` is called twice with
  `IID_IDirect3DRampDevice` (`[W32]` lines in the log). By 54 and 66 s
  `activity.flips` is 1,044 and 1,764.
- **Limits:** the tutorial's first lesson ends a few seconds into the
  battle, so the stops show the field, not a fight.

### Results

Build: #3270 at d3f750b4e. One run of main at 03e0dec25 gave the same
results at every stop (`fixtures/compare.py`). Both were on one PC.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 30000 | 30000000003 | 4440829402 | none | `d9b7526c8b70e39497ad637603c65e5c` |
| 36000 | 36010153850 | 4623791930 | none | `53f5b3363a45ddfc4b8150cb10e482bd` |
| 36500 | 36500000003 | 4637151672 | `bda53a7ef0c0d6327be2c4b1ad67e21f` | `202372ca364ee158d52753708b01ad39` |
| 40000 | 40009123750 | 4732838491 | `251ea797b9e3a8f4565ba17406802b90` | `19264894fc42c903661a830444a9d85e` |
| 40300 | 40300273196 | 4740895312 | none | `b8058bf0107a8dcfaeb6a4ad03f1edd0` |
| 41500 | 41504150876 | 4772990629 | `a7008e07e508a8cfa405d558318223c7` | `ca1b05120ae3c9ccc7de281b21625258` |
| 41800 | 41809508836 | 4781214230 | none | `7ab24b1b19ab201b8ff66b1c63bf7130` |
| 44000 | 44009168890 | 4977969886 | `bc26f3349966c4eec6d355a122d246b1` | `71ef41010ac37075ccfbfe9414740c25` |
| 44300 | 44300000003 | 4985756234 | none | `c5a5aa37ee38a1a13f3aaac62d82e69f` |
| 54000 | 54000000003 | 5494332257 | `1c2e77e4dca080da77b71732e043ffdf` | `885155a44616833b365389de55fe9075` |
| 57000 | 57000000003 | 5533872575 | `912c8211ff4507a730b6173c716611a3` | `ab8df0f5413ff9a3725627ad10f35f30` |
| 57300 | 57300000003 | 5536293224 | none | `4d12cc3a2575f17bb2f989bfc7def24f` |
| 62000 | 62000008656 | 5581881463 | `dd28615351ba948718083a3225a4c931` | `e5f62504248dcab7ede9c4d4809ed856` |
| 66000 | 66000071270 | 5613829996 | `6a740bdced7528ab10e9c2927d503bed` | `fb65cf53ada9440e19e44e6dc7bfee4b` |
