# ThunkInitLS on Windows 98 SE

This probe is for Demise: Rise of the Ku'tan's InstallShield 6 setup.
Its engine, `IKERNEL.EXE`, loads the files it installs by their full
paths, among them the game folder's own `COMDLG32.DLL`, Windows 95's
4.00.950. Windows 98 SE loads such a copy as a module of its own, even
while its system `COMDLG32.DLL` is loaded. The copy's entry point
calls KERNEL32's ordinal 43, ThunkInitLS, with COMMDLG.DLL and the
16-bit thunk data `DlgThkConnectionDataLS`, and returns FALSE when it
gets 0. rust-dos had no ordinal 43, so `IKERNEL.EXE` ended there and
the setup stopped with "Setup failed to run installation:
(0x80010007)".

`thunkls.c` imports ThunkInitLS by its ordinal and calls it twice,
with the thunk set to 12345678h and the last error to ABCDh before
each: once with a 16-bit DLL that isn't there (`NOSUCH16.DLL`), once
with COMMDLG.DLL. Both calls name the thunk data `LS01`, which
COMMDLG.DLL doesn't export, and give a made-up name as the 32-bit
DLL's. It logs the return value, the thunk and the last error to
`C:\PRB\THUNKLS.TXT`. `build.sh` builds `THUNKLS.EXE` with Open Watcom
(`WATCOM` set to its folder), and makes the import library for the
ordinal, which Open Watcom's doesn't have.

`dllpath.c` copies the system `COMDLG32.DLL` to `C:\PRB\COPY` and
loads the copy by its full path with LOAD_WITH_ALTERED_SEARCH_PATH,
as `IKERNEL.EXE` does: first while no `COMDLG32.DLL` is loaded, then
after `LoadLibraryA("COMDLG32.DLL")`. It logs which file each module
is to `C:\PRB\DLLPATH.TXT`.

## The runs

`tools/guest_probe.py` ran it on Windows 98 SE in 86Box:

    python tools/guest_probe.py --kind windows --image W98SE.IMG \
        --put fixtures/probe-thunkinitls/THUNKLS.EXE='C:\PRB\THUNKLS.EXE' \
        --run 'C:\PRB\THUNKLS.EXE' --log 'C:\PRB\THUNKLS.TXT' \
        --done done --work WORK \
        --out fixtures/probe-thunkinitls/results-win98se-86box.txt

`dllpath.c` ran the same way. `results-win98se-86box.txt` and
`dllpath-results-win98se-86box.txt` are Windows 98 SE's logs, and
`dllpath-results-rust-dos-main.txt` rust-dos's on main e40e9acec.
`results-rust-dos-branch.txt` is rust-dos's on the pull request's build
(`--no-86box --rust-dos`), which matches it. On main the program ends
at its first call, as KERNEL32 has no ordinal 43, and its log stays
empty.

## Results

- **ThunkInitLS returns 0 and leaves the thunk as it was** when the
  16-bit DLL can't be loaded, with the last error 2
  (ERROR_FILE_NOT_FOUND).
- **It returns 0 and leaves the thunk as it was** when the 16-bit DLL
  has no export of the thunk data's name, and the last error stays as
  it was.
- **A full path to a copy of a system DLL loads the copy,** as a
  module of its own, both when no module of that name is loaded and
  while the system one is. rust-dos loads it in the first case, which
  is `IKERNEL.EXE`'s, and fails the load in the second (#3879).
