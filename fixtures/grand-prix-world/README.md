# Grand Prix World

The Australian qualifying scene uses a stock Normal installation
from the original English Grand Prix World CD, executable version
`00.25.02.2000`. Install with `D:\SETUP.EXE` under built-in Windows
98 SE and accept the default destination and program folder. Choose
Normal on the Setup Type page. Start the scene from the installed
drive without running DirectX setup or copying a DLL. The file
manifest checks the executable and models and requires `D3DXOF.DLL`
to be absent in the application and system directories. The disc
stays mounted read-only and the runner gives the installation a
private writable overlay.

Run with the `voodoo3` setup, a Pentium II, 64 MiB, and an 800x600
16-bit desktop. The plan enters the Australian weekend, sends both
cars onto the track and switches the TV camera while leaving a driver
view open. Compare the named frames and the Voodoo triangle and
DirectDraw flip counters.

```sh
python fixtures/run.py fixtures/grand-prix-world/australia-qualifying.plan.json \
    --setup voodoo3 --exe "$RUST_DOS" --work "$RUNS" --name stock \
    --arg "game=$INSTALLED_C" --arg "disc=$ORIGINAL_CD"
```

Main at `57f00d887` exits at the first launch with code 1 and reports
that it needs `d3dxof.dll`. The supported run reaches the qualifying
screen and draws the TV and driver views. Baseline and updated-build
results are recorded in the pull request.
