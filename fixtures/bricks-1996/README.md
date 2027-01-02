# Gryphon Bricks (1996)

Use the original CD and matching installed Win16 edition. Pass the
CD's CUE and a directory with `BRICKS\BRICKS.EXE`, its DLLs and assets.
The inputs are identified by their hashes in `files.json`. The installed
drive runs with an overlay and the CD is read-only.

    python fixtures/run.py fixtures/bricks-1996/startup.plan.json \
        --setup win98 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=FOLDER --arg disc=DISC.CUE --no-state-cache

The scene runs from power-on in built-in Windows 98 SE at 30,000 cycles.
It starts `BRICKS.EXE` at the DOS prompt and captures the display at
6.5 seconds of emulated time. Before #5667, Bricks reached missing
Win16 `OLE2.OleFlushClipboard` and exited to DOS.

Run `editor.plan.json` with the same arguments to select the red brick
tool, place two bricks and check the resulting picture. The scene
then closes Bricks, discards the unsaved model and returns to DOS.
Save As is tracked separately in #5672.

Run `copy.plan.json` and `copy-saved.plan.json` with the same arguments
on code commit 60b7ff60e. Both scenes place two bricks, select one with
the pointer and paste it into an empty document. They check the empty
board, the red brick placed in the destination and the return to DOS.
The saved scene first names the source model, so Copy also serializes
its file link. On main ec0d03e74, Copy exits to DOS at the missing
Win16 CreateILockBytesOnHGlobal export in both scenes.

Run `open-sample.plan.json` to open `SAMPLES\BIPLANE.BRK` from the File
menu and check its first paint in the new, restored-size document.
On code commit f8649e3c4 the first sampled frame at 12.5 seconds has
a visible Biplane model. On main 21db5a663 the canvas stays white and the
frame check times out. Windows 98 SE in 86Box draws the model in the
restored-size document.

The plans' hashes are of pictures with the text of Windows 98 (#5713) and
with closed frames around the panes of the status bar, which Bricks draws
with a PatBlt of negative size (`fixtures/probe-patblt-negative`). Earlier
builds draw neither, so a plan stops at its first wait there.
