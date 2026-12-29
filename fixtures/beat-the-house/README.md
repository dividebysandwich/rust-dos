# Beat the House Win16 Blackjack callback

Use an unmodified Beat the House installation with the game's
CD directory on the C drive supplied as the installed argument.
The filenames and hashes in blackjack/files.json identify the
game executable and the CTL3DV2 module.

Run fixtures/run.py from the repository root with setup beat.
Pass the installation directory with --arg installed=DIR. Use
blackjack/baseline.plan.json on b38f7938d to check the return to
the DOS prompt. Use blackjack/blackjack.plan.json on the fix to
check the missing-player prompt. Both plans launch the original
program and choose Blackjack from the Game menu.

The Big One exercises the same Win16 CallWindowProc path. Use
big-one/big-one.plan.json with setup big-one and --arg game=DIR,
where DIR contains the original BIGONE directory. Both builds
open the title, dismiss it and open the Earthquake view. Compare
the two runs with fixtures/compare.py. The checkpoints use fixed
cycles and start time as recorded in the plans.
