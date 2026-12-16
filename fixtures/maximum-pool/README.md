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

On main 0385a72c0, the 27 to 32 s interval at the menu has 74,351,427
unlinked recompiler exits and no successful idle proofs. The two
menu captures have the same XXH3-128 hash
`e1415777ca087546d27d274c0f643d97`. The table at 47 s is
`ebb6532f60d2548b531e091334d7ece6`, the break at 48.6 s is
`b3687597677e585cd97a543467c07f60` and the settled table at 60 s is
`500ec4578cc6c5a45e20891a36799fde`. Win32 call totals include the
passes that the idle evaluator accounts for when it skips them.
