# GetAdaptersInfo on Windows 98 SE

The guest in 86Box had Dial-Up Networking and no active connection.
The probe compares the function by name with ordinal 17 and lists the
imports of the loaded library. Its buffer starts filled with CC in hex.
Each call reports the result, the resulting length and the last error
(initially 12345). Only bytes differing from the following expectations
are listed, in decimal. Failure leaves the buffer intact. Success fills
the given length with zeros, leaving the rest untouched.

Cases 0 and 1 pass a null buffer, cases 2 and 3 a short buffer, case 4
exactly one adapter and case 5 extra space. Case 6 omits the pointer to
the length. Case 7 uses 800 bytes. The test in win32_tests.rs checks
the size negotiation, selected fields and the ends of the cleared and
untouched regions. The final lines give the fixed versions and the
two version strings on the English installation, checked in verdll.rs.

Copy prb.c to a private folder and build there with x86 MSVC. Set repo
to the checkout root and use docs/guest-probes.md to set up the image
and 86Box. Run the following in a shell with MSVC on the path.

```sh
rust-dos-lock shared --name adapters-build -- cl /nologo /Od /GS- prb.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib version.lib
python "$repo/fixtures/probe-kernel32-win98/subsys.py" prb.exe
rust-dos-lock shared --name adapters -- python "$repo/tools/guest_probe.py" --kind windows --image "$image" --86box "$box" --put 'prb.exe=C:\PRB.EXE' --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --work "$work" --out "$output"
```

## Loading and releasing the DLL

Build load.c as above with the name load in place of prb and without
version.lib. Keep the guest paths the same. Add /DCONTROL when compiling
the second executable. Run each executable on a new private copy of
the same Windows 98 SE image. The ordinary run produced load.txt, and
the WS2_32 control produced control.txt.

Each row records the success of the call, the Toolhelp module count and
one GetModuleHandleA presence bit per library in the order of the names
array. The last three fields say whether the unhandled exception filter
is the program's marker, null or inside the MSVCRT image. The probe
restores the observed filter after reading it. It raises no exception.

After two loads of IPHLPAPI and one release, the second handle still
kept the DLL loaded. The final release removed IPHLPAPI, ICMP, DHCPCSVC
and IPCFGDLL. MSVCRT, WS2_32, WS2HELP, MSAFD, WSOCK32, MSWSOCK, WININET
and SHLWAPI remained. The filter still belonged to MSVCRT. A further
load and release gave the same result. Loading WS2_32 alone and freeing
it instead returned the module count and filter to their initial values.

The built-in IPHLPAPI keeps the available built-in network modules and
the runtime loaded. The probe establishes presence through the end of
the check. Keeping these references for the process lifetime is an
emulator choice. It does not show the reference counts Windows uses or
what happens with supplied replacement DLLs.
