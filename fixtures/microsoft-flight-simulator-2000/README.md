# Microsoft Flight Simulator 2000

The European edition on two CDs, with Microsoft's Second Update, 2.0b,
installed.

## Setup

- `disc2` is the CUE sheet of the second disc, with its raw BIN beside
  it. The disc check needs whole 2352-byte sectors.
- `installed` is C: from the built-in Windows 98 SE. Start with an empty
  writable folder, run `SETUP.EXE` of disc 1 and take the typical
  installation, with disc 2 when it asks. Then run the update, restart,
  start the game once until its opening screen shows (it builds index
  files), and leave it. The plan uses an overlay on this folder.

## The menus

    python fixtures/run.py \
        fixtures/microsoft-flight-simulator-2000/menus.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc2=FILE

The plan clicks Fly Now! on the opening screen, waits for the cockpit and
opens the menus: World by a click, Options with the Right key and Views
with Alt+V. The game gives its window a new menu bar each time a menu is
about to open (WM_ENTERMENULOOP). Each menu has to open under its title.
Before the fix they all opened in the window's top left corner.
