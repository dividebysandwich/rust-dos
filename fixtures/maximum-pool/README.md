# Sierra Sports Maximum Pool

The Eight Ball opening uses the retail v1.0 CD, whose readme is dated
May 15, 2000. Install from the CD on built-in Windows 98 SE with the
Small option and the default destination, then keep the CD mounted as
D:. Use a fresh install for this scene. The fixture starts the game
with no saved preferences, so Quick Start picks Eight Ball and shows
the first Quick Tip.

Run the fixture with the installed drive root as `installed` and the
CD image as `disc`:

```sh
python fixtures/run.py fixtures/maximum-pool/eight-ball.plan.json --setup voodoo3 --exe "$BIN" --work "$WORK" --name eight-ball --arg "installed=$INSTALLED" --arg "disc=$DISC"
```

The Voodoo3 setup uses software rendering, built-in Windows 98 SE,
800×600 at 16 bits, and 150,000 fixed cycles. It waits at the menu,
selects Quick Start, dismisses the tip, then pulls back the cue and
breaks the rack. The stationary menu exercises the Win32 idle proof:
it polls for messages, reads the active window and its minimized
state, and checks the multimedia clock.

The menu, Quick Tip and pre-break table waits use the stable frame
hashes of the screens the player acts on. On main 0385a72c0, the
waits were met at 9.544, 18.380 and 19.000 emulated seconds.

Between one and six emulated seconds after the menu wait, main records
74,351,499 unlinked recompiler exits and no successful idle proofs.
The two menu captures have the same XXH3-128 hash
`e1415777ca087546d27d274c0f643d97`. The table one second after its
wait is `4f6c86a426b64e12064bddc6bd6be819`, the break after 2.6 s
is `bbdc0c4bc62c2a6dfafd083ad5f1e3cc` and the settled table after
14 s is `4ebaf98f6f564831d213de330abf6e57`. Win32 call totals include
the passes that the idle evaluator accounts for when it skips them.
