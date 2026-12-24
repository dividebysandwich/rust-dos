# Vampire: The Masquerade - Redemption (CDs)

## Release and setup

The release of 2000 on two CDs, version 1.0, installed from them on the
built-in Windows 98 SE, then brought to version 1.1 with the publisher's
patch.

- `--arg installed=DIR` is C: after both setups: `C:\Program
  Files\Vampire The Masquerade - Redemption`, `REGISTRY.REG` and the
  `WINDOWS` folder. The game must not have been started in it:
  `files.json` checks that there is no `masquerade.ini`, which its first
  start writes, and that the registry is as the setups left it.
- `--arg disc=FILE` is the CUE sheet of the second CD, which is D:. The
  game asks for that CD if another one or none is in the drive.

## Scene: main-menu

    python fixtures/run.py \
        fixtures/vampire-the-masquerade-redemption/main-menu.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

- **What it runs:** the game's first start, with `TEMP=C:\`, the
  publisher's film and the opening film, both cut short with Escape, and
  the main menu. It ends at 32 s, with the menu's box for the CD key.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE, a Voodoo3 drawn
  in software (checked at every stop), `pentium_iii`, 128 MB. 300000
  cycles, from 2000-07-01 12:00:00.
- **What it reaches:** `GetPrivateProfileStructA` (#5237): the game reads
  its settings with it, and finds none at its first start. A build
  without the function ends the game there, and both pictures show the
  prompt. Also Bink films and Direct3D on the Voodoo3.
- **Limits:** the scene types no key, so it stops at the box. The
  pictures are compared, but no wait checks them.
