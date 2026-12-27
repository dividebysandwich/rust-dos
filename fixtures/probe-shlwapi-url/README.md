# SHLWAPI's URL and path functions on Windows 98 SE

This probe was for #3906, Etherlords II, which loads its resources
through MSXML 3 by relative paths such as `.\resources\Effects.xml`.
For such a path msxml3.dll calls SHLWAPI's PathIsURLW, UrlUnescapeW,
PathSearchAndQualifyW and UrlCreateFromPathW, in that order, and it
imports more of the same kind.

`urlprobe.c` logs, one line a call, what each of these returns and
writes for a list of inputs, with the last error, which it sets to 1234
before each call:

- PathIsURLW, on paths, URLs with known and unknown schemes, a scheme
  of one letter and an empty string;
- UrlUnescapeW, on escapes of two hex digits, broken ones, "%25", a
  byte from 80h, '+', a query and a fragment with and without
  URL_DONT_UNESCAPE_EXTRA_INFO, buffers one character too small and
  just big enough, and URL_UNESCAPE_INPLACE;
- PathSearchAndQualifyW, on relative paths to a file that is there and
  to one that isn't, bare file names in the program's folder, in the
  Windows folder and nowhere, absolute paths with "..", without a drive
  and in lower case, a buffer too small and an empty path;
- UrlCreateFromPathW, on paths with a drive, spaces, the characters a
  URL escapes, a byte from 80h, '/', a root, a UNC path, a relative
  path, URLs and an empty path, and a buffer one character too small;
- PathCreateFromUrlW, on file URLs with "///", "//" before a drive, no
  slashes, '|' for ':', a server, a fragment, "FILE:" and escapes, an
  http URL, a path, and a buffer one character too small;
- UrlCanonicalizeW, UrlIsW (each kind from URLIS_URL to URLIS_HASQUERY),
  UrlGetLocationW, PathFindExtensionW and PathFindFileNameW, on a few
  inputs each;
- ordinal 52, which Wine names CreateFileWrapW, on a relative path, a
  file that isn't there, a new file and an empty name, beside
  CreateFileA on the same names;
- StrCmpNW, StrCmpW, StrCmpIW, StrCmpNIW, StrCmpNA and StrCmpNIA, on
  pairs that differ in case, in a hyphen, in length, in an accented
  letter and in punctuation, with counts of 0 and -1 for the N forms;
- ordinal 45, which Wine names CompareStringWrapW, beside CompareStringA
  on the same strings, with and without NORM_IGNORECASE and
  SORT_STRINGSORT, a length of 3 for a longer string, and a flag
  CompareStringA refuses.

It runs in its own folder, which is also the current folder, and makes
`SUB\THERE.XML` there first. The log is `URLPROBE.TXT` next to the
program. No test reads the results. The unit tests in
`src/win32/shlwapi.rs` check the cases of the functions that work on the
strings alone: PathIsURLW, UrlUnescapeW, UrlCreateFromPathW,
PathCreateFromUrlW, UrlIsW, UrlGetLocationW, PathFindExtensionW,
PathFindFileNameW and the StrCmp forms. PathSearchAndQualifyW, the
buffers that are too small, ordinals 52 and 45 and CreateFileA have only
the probe's runs.

`build.cmd` builds it with Visual Studio 2022's compiler (14.44) in an
x86 developer command prompt, without the C runtime, and sets its
subsystem version to 4.0 with `subsys.py` of `probe-kernel32-win98`.

## The runs

`tools/guest_probe.py --kind windows` ran the probe on the Windows 98
SE image in 86Box (`results-win98se.txt`) and on the built-in Windows
98 SE of this branch's build (`results-rust-dos.txt`), with
`--put urlprobe.exe=C:\URLPROBE\URLPROBE.EXE`.

The built-in Windows has UrlCanonicalizeW as a missing function still:
MSXML 3 didn't call it for Etherlords II, and the probe's lines for it
are what a fix needs (#3919). All the other lines match.
