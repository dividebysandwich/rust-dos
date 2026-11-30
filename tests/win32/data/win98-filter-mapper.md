# DirectShow's first filter mapper on Windows 98 SE

`win98-filter-mapper.c` asks for the filter mapper of DirectShow's first
versions (CLSID_FilterMapper, IFilterMapper), calls all of its methods
but EnumMatchingFilters, and lists the registry keys under GUIDs it
makes up. `win98-filter-mapper.txt` has its results, with LF line
endings (the program writes CRLF). No test reads these files. Two tests
in `tests/win32/win32_dshow_tests.rs` use values from the results:
`the_first_filter_mapper_registers_a_filter_under_its_class` and
`the_first_filter_mapper_takes_a_filter_out_and_leaves_its_class`.

## The run

It ran once, on Windows 98 SE booted in rust-dos (commit 42aaf952) with
no network, and not on a real PC. The Windows installation isn't a fresh
one, so something installed on it earlier can have changed its
DirectShow. QUARTZ.DLL's version is 6.1.5.319. The program registers no
DLL. Windows shut down normally after it. The emulator was turned off
after that, but its exit code wasn't captured.

It was built with Open Watcom 2.0:

```sh
wcl386 -q -wx -bt=nt -l=nt_win -s -fe=MAPPRB.EXE win98-filter-mapper.c ole32.lib
```

The steps are numbered in both files. Steps 1 and 2 list the same keys
with no call between them, and step 6 makes the class with no call. A
class that isn't registered gives 80040154 (REGDB_E_CLASSNOTREG).

## What it doesn't show

- Step 11 has flags of 1, 2, 3 and 4 together with a filter and a pin to
  connect to, and returns E_INVALIDARG. It doesn't show which of them was
  refused. So what a call that connects the pin writes isn't known.
- No pin was registered with a flag of TRUE and the others FALSE, and
  none was registered while it was there already. Step 12 makes the pin
  that step 11 didn't.
- Step 21 says "the same" because neither call gave an instance.
- Steps 22 to 24 use an instance of zeros, since none was given. Step 5
  is the only one that takes out an instance with another GUID.
- A name that is empty or has a backslash wasn't tried, nor were
  registered filters in `IFilterMapper2`'s list.
