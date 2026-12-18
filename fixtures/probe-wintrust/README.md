# Windows 98 SE's WinVerifyTrust

This probe is for DirectX 9.0c's setup (October 2006 redistributable,
#2830). Its DSETUP32.DLL calls WINTRUST.DLL's WinVerifyTrust before it
opens each of its cabinets, and ends the install with "A cabinet file
necessary for installation cannot be trusted" when the DLL isn't there
or the answer is a failure. On rust-dos main the built-in Windows 98 SE
had no WINTRUST.DLL. The probe asks Windows 98 SE what WinVerifyTrust
answers when it is called as DSETUP32 calls it: no window
(INVALID_HANDLE_VALUE), WINTRUST_ACTION_GENERIC_VERIFY_V2, no UI, no
revocation check, a file by its path.

`wintrust.c` checks, in `C:\SATRUST`, and logs the result and the last
error of each to `C:\SATRUST\SATRUST.TXT`:

1. two signed cabinets and a signed program from DirectX 9.0c's
   redistributable (`SIGNED.CAB`, `BIG.CAB`, `SIGNED.EXE`, below);
2. copies of the signed cabinet and program with one byte changed
   (`BAD.CAB` at 2000h, `BAD.EXE` at 1200h), which the probe makes;
3. a cabinet without a signature (`PLAIN.CAB`, SMALL.TXT stored, made
   with makecab.exe from the probe's own text), the probe itself, which
   isn't signed, and a text file;
4. a file that isn't there, and the signed cabinet with an action that
   isn't one of Windows';
5. which parts the digest covers: copies of the signed cabinet with a
   byte changed at 4 (the header's first reserved field), 22h
   (iCabinet), 24h (cbCFHeader) and 38h (in the header's reserve area),
   copies of the signed program with its checksum changed and a byte of
   its PE header changed, and copies of both with 16 bytes appended
   after the signature;
6. whether the name or the content decides: the signed cabinet named
   `SIGNED.DAT`, text named `TEXT.CAB`, a DOS program's header without
   a PE header (`DOS.EXE`) and an empty `EMPTY.CAB`;
7. a file in a folder that isn't there, and a folder;
8. a file choice without a file (a NULL pFile).

With no WINTRUST_DATA at all, or no action (a NULL GUID pointer),
Windows 98 SE's WinVerifyTrust didn't return to the probe in earlier
runs, so the probe doesn't make those calls. In the run whose log is
here it didn't return at step 8 either, so the log ends before it. That
run's program also called WinVerifyTrustEx after step 8, which it never
reached, and which this source leaves out. In the run before, with the
same steps up to 8, step 8 returned 57h and left the last error as it
was (`no file: 00000057, error 4d`), and the next call, with no action,
didn't return. The log of that run isn't kept here, as its probe dropped
the call without an action.

The signed files aren't in the repository. They are files of DirectX
9.0c's October 2006 redistributable
(`directx_oct2006_redist.exe`, SHA-1
be873a14d21bd503ff02620d55ed0bd933a9acea), unpacked with 7-Zip:
`dxupdate.cab` as `SIGNED.CAB`, `OCT2006_d3dx9_31_x86.cab` as
`BIG.CAB` and `DXSETUP.exe` as `SIGNED.EXE`.

`build.cmd` builds `SATRUST.EXE` with Visual Studio 2019's compiler
(14.29) in an x86 developer command prompt, without the C runtime.

## The run

Windows 98 SE ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md), from a copy of a fresh
installed disk image. The program ran from the `run=` line of
`WIN.INI`. Its log is `results-win98se-86box.txt`, and that of the
built-in Windows on the same files, from a build of the branch, is
`results-rust-dos.txt`.

```
rust-dos-lock shared --name guest-probe-wintrust -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-wintrust/satrust.exe='C:\SATRUST\SATRUST.EXE' \
    --put REDIST/dxupdate.cab='C:\SATRUST\SIGNED.CAB' \
    --put REDIST/OCT2006_d3dx9_31_x86.cab='C:\SATRUST\BIG.CAB' \
    --put REDIST/DXSETUP.exe='C:\SATRUST\SIGNED.EXE' \
    --run 'C:\SATRUST\SATRUST.EXE' --log 'C:\SATRUST\SATRUST.TXT' \
    --done done --out fixtures/probe-wintrust/results-win98se-86box.txt \
    --rust-dos path/to/rust-dos.exe \
    --rust-dos-out fixtures/probe-wintrust/results-rust-dos.txt
```

## What it shows

- The signed cabinets and program are trusted: 0.
- With a byte changed, the cabinet and the program fail with
  TRUST_E_BAD_DIGEST (80096010h): the digest of the file no longer
  matches the one its signature signs.
- A cabinet or a program without a signature fails with
  TRUST_E_NOSIGNATURE (800B0100h), and a file that is neither with
  TRUST_E_SUBJECT_FORM_UNKNOWN (800B0003h).
- A file that isn't there fails with CRYPT_E_FILE_ERROR (80092003h),
  and the last error is ERROR_FILE_NOT_FOUND. An unknown action fails
  with TRUST_E_PROVIDER_UNKNOWN (800B0001h) and leaves the last error
  as it was (77, which the probe sets before each call). Each other
  check sets it to 0.

- The digest leaves out a cabinet's first reserved field and its
  header's reserve area, and a program's checksum: changing those keeps
  the file trusted. It covers iCabinet, the PE header, and bytes after
  the signature: changing or adding those gives TRUST_E_BAD_DIGEST. A
  changed cbCFHeader (24h) moves where the rest of the cabinet starts,
  so its failure doesn't show whether the digest covers it; the
  redistributable's signed cabinets match their digests only with it
  left out.
- The content decides the form, not the name: the signed cabinet named
  `.DAT` is trusted, and text named `.CAB` fails with
  TRUST_E_SUBJECT_FORM_UNKNOWN, as do a DOS program's header without a
  PE header and an empty file.
- A file in a folder that isn't there fails with CRYPT_E_FILE_ERROR and
  ERROR_PATH_NOT_FOUND, a folder with CRYPT_E_FILE_ERROR and
  ERROR_ACCESS_DENIED.
- A file choice without a file returned 57h, ERROR_INVALID_PARAMETER
  as the result itself, and left the last error as it was, in one run;
  in another it didn't return (above). The built-in one returns 57h.
- WinVerifyTrustEx wasn't probed, and the built-in WINTRUST.DLL
  doesn't have it (#4588).

The cabinets and the program were signed in 2006 with certificates
that have since expired, and their signatures are timestamped. The
probe doesn't show how Windows checks the certificates: a test of that
needs files signed with certificates that fail in each way (#4585).
