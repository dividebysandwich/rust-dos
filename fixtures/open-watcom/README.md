# Open Watcom C/C++ 2.0

This scene uses the x86 Windows console driver and compiler. Make a
private input folder with WCL386.EXE, WCC386.EXE and WCCD386.DLL in
`WATCOM/BINNT`, from the same Open Watcom installation. Copy this
folder's `SAMPLE.C` to the input drive's root. The fixture overlays the
input drive and leaves the object the compiler writes in the run.

```sh
python fixtures/run.py fixtures/open-watcom/compile.plan.json --setup builtin \
    --exe RUST_DOS --work OUTPUT_DIRECTORY --name compile --arg watcom=INPUT_DRIVE
```

WCL386 starts the console WCC386 child with CreateProcessA and the
default creation flags. Both programs return exit code 0 and produce
`SAMPLE.obj` on main at `c089430eab251d4586f99391cd877ff05a02ff43`.
The object is 281 bytes. Its XXH3-128 hash is
`ec059a46a647a83a76562cf2eb41ab20`.

| Stop (ms) | Emulated time (ns) | Instructions | Picture |
|---|---|---|---|
| 5000 | 5000000010 | 1615238 | `bc6806485de3d820f6bbc2a1dc9c75d8` |

The reviewed build `66bcc93a547c559341cccf1af0d41843f3ea256e` produces
the same output object, frame and status. It executes 1,615,239
instructions, one more for the inherited-console process entry.
