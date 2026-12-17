# What ShellExecute leaves when it can't open a file

This probe is for #4048. Metal Gear Solid's setup asks Windows for the
message of the last error when `ShellExecuteExA` can't open its readme.
The built-in Windows left 31, the SE_ERR code, as the last error, where
Windows leaves 1155 (ERROR_NO_ASSOCIATION).

`shellerr.c` opens 15 files that can't be opened, each with
`ShellExecuteExA` without and with SEE_MASK_FLAG_NO_UI and with
`ShellExecuteA`. It sets the last error to 1234 before each call, and
writes what the call returned, hInstApp, the last error and the dialog
boxes that Windows showed, which it cancels. The types `.zz1` to `.zz4`
are the probe's own. Build it with `build.cmd`, and run it as
[probe-document-classes](../probe-document-classes/README.md) says, with
`SHELLERR` in place of `DOCCLASS`.

## What Windows 98 SE does

hInstApp and the last error of `ShellExecuteExA` with
SEE_MASK_FLAG_NO_UI, then what `ShellExecuteA` returns and its last
error:

| File | ShellExecuteExA | ShellExecuteA |
| --- | --- | --- |
| no key for the extension, no extension, a type without verbs | 42, 0 | 31, 1155 |
| the type that the extension names has no key | 5, 5 | 31, 1155 |
| the type's program isn't there | 5, 5 | 1, 1223 |
| the type's program, or the file itself, is no program | 5, 5 | 11, 11 |
| the type lacks the verb | 31, 1155 | 31, 1155 |
| the file or its folder isn't there | 2, 2 | 2, 2 |

- In the first row `ShellExecuteExA` starts "Open With", which is a
  program, and so succeeds. With SEE_MASK_NOCLOSEPROCESS too, it fails
  with 31 and 1155 (`.log` and `.zzq` in
  [probe-document-classes](../probe-document-classes/README.md)).
- In the third row Windows asks where the program is, and 1223 is
  ERROR_CANCELLED for the probe's Cancel.
- Without SEE_MASK_FLAG_NO_UI `ShellExecuteExA` shows message boxes
  before it returns. `ShellExecuteA` shows none but that of the third
  row.

Windows 95 OSR2.5 gave the same results and errors. Only the boxes that
the probe saw differ.

`shell_execute_failures_set_the_last_error` in
`tests/win32/win32_shell_tests.rs` checks the built-in Windows. It has
no "Open With" and shows none of the boxes (#4405): the first row gives
31 and 1155 in both functions, and the third row 2 and 2 in
`ShellExecuteA`.
