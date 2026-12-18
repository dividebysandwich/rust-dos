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
   isn't one of Windows'.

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

The cabinets and the program were signed in 2006 with certificates
that have since expired, and their signatures are timestamped. The
probe doesn't show how Windows checks the certificates: a test of that
needs files signed with certificates that fail in each way (#4585).
