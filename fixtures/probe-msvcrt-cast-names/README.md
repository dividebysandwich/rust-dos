# How far MSVCRT's dynamic_cast reads type names

This probe is for #5247. `__RTDynamicCast` compares the decorated name
of the type a cast is to with that of each base of the object's class.
The built-in MSVCRT read both names whole before it compared them. So a
name that ran into a page the program can't read made the cast throw
`__non_rtti_object`, also when the names differ before that page, and so
did names of 4,096 characters and more.

`castprb.c` loads `MSVCRT.DLL` by name, so the system's copy runs, and
lays out the type information of a class D that derives from B as Visual
C++ does. It casts a D from B to a type whose descriptor is D's or has a
name of its own, places that name or D's own against the end of a page,
with the next page readable or not (`VirtualProtect` with
`PAGE_NOACCESS`), and logs what the cast gives: the object ("found"), 0,
or the exception's code with its object's message. Each case runs with
the hierarchy marked as single, multiple and virtual inheritance, since
the DLL has a search for each. The program writes `CASTPRB.TXT` beside
itself and quits.

`build.cmd` builds `CASTPRB.EXE` with Visual Studio 2019's compiler
(14.29) in an x86 developer command prompt, without the C runtime.

## The run

`tools/guest_probe.py --kind windows` ran it on Windows 98 SE
(GetVersion C0000A04, its own MSVCRT.DLL) in 86Box 6.0, on the script's
standard machine:

```
rust-dos-lock shared --name guest-probe-castprb -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-msvcrt-cast-names/castprb.exe='C:\CASTPRB\CASTPRB.EXE' \
    --run 'C:\CASTPRB\CASTPRB.EXE' --log 'C:\CASTPRB\CASTPRB.TXT' --done done \
    --out fixtures/probe-msvcrt-cast-names/results-win98se-86box.txt
```

The log is `results-win98se-86box.txt`, with CRLF turned into LF. It
holds no handles or addresses, which would change between runs. On
Windows 11 the probe gives the same lines but for `GetVersion`, with
that system's MSVCRT.DLL and with the Visual C++ 6 one that Star Wars:
Force Commander installs, loaded from a renamed copy (`/DCRT=` in
`cl`'s options names it).

`results-rust-dos-main.txt` and `results-rust-dos-branch.txt` are the
same probe on the built-in Windows 98 SE, run with `--no-86box`: on main
at a81dbaa1e, and on #5247's branch at 66320adb4, which compares the
names side by side.

## Results

- The names are compared as `strcmp` does, from the first character to
  the first one that differs or the end. A name that differs before the
  page that can't be read gives 0, up to the page's last byte.
- Names that are the same up to that page throw `__non_rtti_object`
  ("Access violation - no RTTI data!"), whichever of the two runs into
  it, and also when they differ at its first byte.
- The same descriptor is the same type without a read of its name:
  single and multiple inheritance find it when the name can't be read.
  The search for virtual inheritance goes on to the other bases after it
  finds the target, reads the name there and throws.
- A name's length has no limit: two of 5,000 characters are the same,
  and differ when only the last one does.
- Main throws where the names differ before the page that can't be read,
  whichever of the two runs into it, and in both cases of 5,000
  characters. The branch's log is the same as Windows 98 SE's, line for
  line.
