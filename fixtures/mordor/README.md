# Mordor: The Depths of Dejenol

Use the public limited version 1.1. Install it normally and supply
the installed C drive, including its Windows runtime files. The
opening scene acknowledges the Public Version dialog, opens the
MDI main menu and uses the focused Create a Character button.

```sh
python fixtures/run.py fixtures/mordor/opening.plan.json --setup mordor \
    --exe RUST_DOS --work WORK --name RUN --arg install=INSTALLED_C
```

The Win16 Visual Basic application reaches `WM_MDIGETACTIVE` through
`MDIClientWndProc` and uses `DefMDIChildProc`. This is a Tier 2 check
of a program already using the changed translation path on main.

Release builds `0385a72c09db99172a4c2f7b7eedd97eb9a6e679` (main) and
`1526504f336ba78d885524b769e24655d73bebf7` delivered input at the
same emulated times and produced identical frames at all stops.

| Stop (ms) | Frame XXH3-128 | Main instructions | Branch instructions |
| ---: | --- | ---: | ---: |
| 1000 | `406206c73bab0882dd6dafcbdcd0b9d8` | 21922351 | 21922351 |
| 4000 | `d431807d1f3ad09ba112b3e6c3ae13a0` | 54864455 | 54864455 |
| 8000 | `6d45daf9915ff26b437229f697f831f9` | 56263124 | 56274117 |
| 14000 | `27aa13d3c6596833802f2f2e7385f8bd` | 61575929 | 61586922 |
