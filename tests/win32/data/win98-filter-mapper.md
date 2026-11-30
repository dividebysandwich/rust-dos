# DirectShow's first filter mapper on Windows 98 SE

`win98-filter-mapper.c` asks for the filter mapper of DirectShow's first
versions (CLSID_FilterMapper, IFilterMapper), calls all of its methods
but EnumMatchingFilters, and lists the registry keys under GUIDs it
makes up. `win98-filter-mapper-2.c`, the second probe, calls RegisterPin
and RegisterFilter again with one argument changed at a time. The
`.txt` files of the same names have their results, with LF line endings
(the programs write CRLF). No test reads these files. Three tests in
`tests/win32/win32_dshow_tests.rs` use values from the results:
`the_first_filter_mapper_registers_a_filter_under_its_class`,
`the_first_filter_mapper_takes_a_filter_out_and_leaves_its_class` and
`the_first_filter_mapper_writes_pins_as_windows_98_does`.

`win98-filter-mapper-expected.md` and `win98-filter-mapper-2-expected.md`
have what was expected, as it was written before each program was
compiled or run. Not all of it was right. For example,
RegisterFilterInstance was expected to give a new GUID each time or to
fail, and it fails. Steps 3 to 5 and 17 to 19 of the first probe had no
guess.

## The runs

Each probe ran once, on Windows 98 SE booted in rust-dos (commit
42aaf952) with no network, and not on a real PC, from a new overlay on
the same image. The Windows installation isn't a fresh one, so something
installed on it earlier can have changed its DirectShow. QUARTZ.DLL's
version is 6.1.5.319. The programs register no DLL. Windows shut down
normally after each. The emulator was turned off after that. Its exit
code wasn't captured after the first probe, and was 0 after the second.

They were built with Open Watcom 2.0:

```sh
wcl386 -q -wx -bt=nt -l=nt_win -s -fe=MAPPRB.EXE win98-filter-mapper.c ole32.lib
wcl386 -q -wx -bt=nt -l=nt_win -s -fe=MAPPRB2.EXE win98-filter-mapper-2.c ole32.lib
```

The first probe's steps are numbered in both of its files. Steps 1 and 2
list the same keys with no call between them, and step 6 makes the class
with no call. A class that isn't registered gives 80040154
(REGDB_E_CLASSNOTREG).

The second probe's steps have letters. Each step from A to Q takes the
pin Out out, registers it again with one change to the first probe's
step 12, and lists the filter's keys. N and Q aren't in the tests: N
gives what M gives, with this filter's pin In, and Q what A gives.

## What they show

- A flag that isn't 0 is written as 1 (B to E, with 2).
- All four flags at 1 (J), and the first probe's step 11 (the second
  probe's O), return E_INVALIDARG and write nothing. Each flag alone
  works.
- A pin to connect to is written as `ConnectsToPin`, and a filter to
  connect to as `ConnectsToFilter`, only when it isn't zeros (K, M). An
  empty pin name with no filter writes neither (L). A filter to connect
  to with an empty pin name (P) or NULL (V) gives E_INVALIDARG.
- Registering a pin that is there again keeps its types and writes the
  new flags (R, S). Registering a filter that is there again keeps its
  pins (T).
- A pin with an empty name has its values and `Types` key in the `Pins`
  key itself (U).

## What they don't show

- Which flags together are refused: only all four at once were tried.
- Whether a pin registered again keeps a `ConnectsToFilter` or
  `ConnectsToPin` that the new call doesn't give: each step that
  connected a pin made it anew.
- Step 21 of the first probe says "the same" because neither call gave
  an instance.
- Steps 23 and 24 of the first probe pass an instance of zeros, since
  none was given. Only step 5 passes another GUID, which no call gave.
- RegisterPinType and UnregisterPin with an empty name, a name with a
  backslash, and registered filters in `IFilterMapper2`'s list weren't
  tried.
