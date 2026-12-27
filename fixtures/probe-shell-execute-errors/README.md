# What ShellExecute leaves when it can't open a file

This probe is for #4048. Metal Gear Solid's setup asks Windows for the
message of the last error when `ShellExecuteExA` can't open its readme.
The built-in Windows left 31, the SE_ERR code, as the last error, where
Windows leaves 1155 (ERROR_NO_ASSOCIATION).

`shellerr.c` opens files that can't be opened with `ShellExecuteExA`,
with fMask 0, SEE_MASK_FLAG_NO_UI (400h), SEE_MASK_NOCLOSEPROCESS (40h)
and both, then with `ShellExecuteA` and, without a verb, with
`FindExecutableA`. It sets the last error to 1234 before each call, and
writes what the call returned, hInstApp, the last error and the dialog
boxes that Windows showed, which it cancels. The types `.zz1` to `.zz6`
are the probe's own. At the end it lists which common URL schemes have
an open command. Build it with `build.cmd`, and run it as
[probe-document-classes](../probe-document-classes/README.md) says, with
`SHELLERR` in place of `DOCCLASS`.

## What Windows 98 SE does

hInstApp and the last error of `ShellExecuteExA` without and with
SEE_MASK_NOCLOSEPROCESS, then what `ShellExecuteA` returns and its last
error, all for calls that give no verb, but for the row of the missing
one. SEE_MASK_FLAG_NO_UI changes none of them:

| File | ShellExecuteExA | with NOCLOSEPROCESS | ShellExecuteA |
| --- | --- | --- | --- |
| no key for the extension, no extension, a type without verbs | 42, 0 | 31, 1155 | 31, 1155 |
| the type that the extension names has no key | 5, 5 | 31, 1155 | 31, 1155 |
| the type's program isn't there | 5, 5 | 1, 1223 | 1, 1223 |
| the type's program, or the file itself, is no program | 5, 5 | 11, 11 | 11, 11 |
| the type's program, or the file itself, lacks a DLL | 5, 5 | 32, 1157 | 32, 1157 |
| the type lacks the verb | 31, 1155 | 31, 1155 | 31, 1155 |
| the file, a program too, or its folder isn't there | 2, 2 | 2, 2 | 2, 2 |
| a URL of a scheme that nothing registers | 5, 5 | 5, 5 | 5, 5 |
| a shortcut to a program that isn't there | 42, 0 | 42, 0 | 42, 0 |

- `ShellExecuteExA` returns TRUE where hInstApp is above 32. In the
  first row it shows no message box then, and one with
  SEE_MASK_NOCLOSEPROCESS alone; `.log` and `.zzq` in
  [probe-document-classes](../probe-document-classes/README.md) are such
  files too. In the last row Windows says in a box that there is a
  problem with the shortcut.
- In the third row Windows asks where the program is, also with
  SEE_MASK_FLAG_NO_UI, and 1223 is ERROR_CANCELLED for the probe's
  Cancel.
- Without SEE_MASK_FLAG_NO_UI most failures of `ShellExecuteExA` show
  message boxes. `ShellExecuteA` shows none but those of the third and
  the last row.
- With SEE_MASK_CLASSNAME a class without a key gives 31 and 1155, and
  one whose program isn't there 1 and 1223, whatever the other flags.
- `FindExecutableA` names the program of the third row's type with a
  result of 33, though it isn't there.

Windows 95 OSR2.5 gave the same, but for the URL, which gave 42 and 14,
the shortcut, which left 2 as the last error in all but the first call,
the last errors of `FindExecutableA`, the boxes that the probe saw, and
the scheme `mms`, which it has no command for.

`shell_execute_failures_set_the_last_error` in
`tests/win32/win32_shell_tests.rs` checks the built-in Windows. It has
no "Open With" and shows none of the boxes (#4405), so it differs in
these:

- the first row gives 31 and 1155 in every call;
- a program that isn't there, the type's, the class's or the shortcut's,
  gives 2 and 2 where the table has 1 or 42;
- a type or URL scheme that Windows has and the built-in Windows doesn't,
  such as that of `.bmp`, gives 31 and 1155: nothing here opens it;
- a program that lacks a DLL fails as one that is no program does, with
  11 and 11 where the table has 32 and 1157 (#4424);
- a URL of a scheme that nothing registers gives 5 and 5 as Windows 95
  too, where that gives 42 and 14;
- `FindExecutableA` leaves the last error as it was.
