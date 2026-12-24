# How far MSVCRT reads the type names it compares

This probe is for #5247. `__RTDynamicCast` compares the decorated name
of the type a cast is to with that of each base of the object's class,
and `type_info`'s `==`, `!=` and `before()` compare two such names. The
built-in MSVCRT read both names whole before it compared them. So when a
name ran into a page the program can't read, a cast threw
`__non_rtti_object` and `type_info` faulted, also when the names differ
before that page. A cast threw for names of 4,096 characters and more,
too.

`castprb.c` loads `MSVCRT.DLL` by name, so the system's copy runs, and logs
the DLL's version. It lays out the type information of a class D that
derives from B as Visual C++ does and casts a D from B to a type whose
descriptor is D's or has a name of its own. It places that name or D's own
against the end of a page, with the next page readable or not
(`VirtualProtect` with `PAGE_NOACCESS`), and logs what the cast gives: the
object ("found"), 0, or the exception's code with its object's message. Each
case runs with the hierarchy marked as single, multiple and virtual
inheritance. Other cases give the type cast from a descriptor of its own, or
cast to a reference. The last ones call the three `type_info` functions on
names placed in the same way, some of them with a page that can't be read
for each name, and log the result, or the fault's code and address from the
start of the first such page (the second one is 8192 bytes on). The program
writes `CASTPRB.TXT` beside itself and quits.

`build.cmd` builds `CASTPRB.EXE` with Visual Studio 2019's compiler
(14.29) in an x86 developer command prompt, without the C runtime.

## The run

`tools/guest_probe.py --kind windows` ran it on Windows 98 SE
(GetVersion C0000A04, its own MSVCRT.DLL 6.0.8397.0) in 86Box 6.0, on
the script's standard machine:

```
rust-dos-lock shared --name guest-probe-castprb -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-msvcrt-cast-names/castprb.exe='C:\CASTPRB\CASTPRB.EXE' \
    --run 'C:\CASTPRB\CASTPRB.EXE' --log 'C:\CASTPRB\CASTPRB.TXT' --done done \
    --out fixtures/probe-msvcrt-cast-names/results-win98se-86box.txt
```

The log is `results-win98se-86box.txt`, with CRLF turned into LF. It
holds no handles or addresses, which would change between runs.

`results-rust-dos-main.txt` and `results-rust-dos-branch.txt` are the
same probe on the built-in Windows 98 SE, run with `--no-86box`: on main
at 042a5a6aa, and on #5247's branch, which compares the names side by
side.

## Results

- The names are compared as `strcmp` does, from the first character to
  the first one that differs or the end. A target's name that differs
  before the page that can't be read gives 0, up to the page's last
  byte, and a cast to a reference throws `bad_cast` ("Bad
  dynamic_cast!") as it does for names in readable memory.
- Names that are the same up to that page throw `__non_rtti_object`
  ("Access violation - no RTTI data!"), whichever of the two runs into
  it, also when they differ at its first byte, and in a cast to a
  reference too.
- The same descriptor is the same type without a read of its name, in
  all three kinds of hierarchy: D's own descriptor is found as the
  target when its name runs into the page. The search for virtual
  inheritance goes on to the other bases after it finds the target. It
  reads the name there, and throws when no character of D's name can be
  read to tell it from B's.
- The type cast from is compared in the same way, with multiple and
  virtual inheritance only. A name that is B's up to the page throws,
  and one that differs before it isn't B. The cases with D marked as an
  ambiguous base show it: the cast then finds D only when the type cast
  from is B, and otherwise gives 0.
- Names of 5,000 characters are compared whole, for the type cast to and
  the type cast from: two are the same, and differ when only the last
  one does.
- `type_info`'s `==`, `!=` and `before()` compare from the name's second
  character on, also as `strcmp` does with unsigned characters. They
  give a result when the names differ before the page that can't be
  read. When they don't, the page that comes first in the names faults,
  also for one descriptor compared with itself. Where both names run
  into such a page at the same character, the argument's faults.
- Main throws or faults where names differ before the page that can't be
  read, whichever of the two runs into it, and a cast throws for all
  names of 5,000 characters. `type_info` reads its own name whole first
  there, and faults at that one's page. The branch's log is the same as
  Windows 98 SE's but for the DLL's version, which the built-in one
  gives as 6.0.8168.0.
