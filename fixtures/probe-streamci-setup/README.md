# STREAMCI.DLL's StreamingDeviceSetup on Windows 98 SE

This probe is for #4151. DirectX's setups leave six RunOnce commands
for the next boot, one for each broadcast codec (MPE, STREAMIP, SLIP,
CCDECODE, NABTSFEC and WSTCODEC): 9.0c's on the image below, and 8.1's
in Devastation's installed copy, whose registry has them.

    rundll32.exe streamci,StreamingDeviceSetup <device>,GLOBAL,<class>,<inf>,<section>

The probe shows what STREAMCI.DLL does with such a command: what it
returns, which windows it shows, and what it adds to and removes from
the registry and the system's folders.

`stci.c` is a Windows program. Its header comment lists what it calls
and logs. It writes `C:\STCI\STCI.TXT` and would end it with `done`.
Build it from an x86 developer command prompt of Visual Studio 2019
with `build.cmd`, which links it without the C runtime and sets its
subsystem version to 4.0 with `probe-dpnh-win98/subsys.py`.

## The runs

Two images of Windows 98 SE (4.10.2222 A) on the standard machine of
[guest-probes.md](../../docs/guest-probes.md) in 86Box 6.0, nothing
changed by `--set`:

- `results-win98se-dx9c-86box.txt`: with DirectX 9.0c installed
  (4.09.00.0904) and restarted, so the boot had run the six RunOnce
  commands;
- `results-win98se-86box.txt`: as it installs (DirectX 4.06.03.0518),
  where STREAMCI.DLL and SWENUM.SYS are there but the codecs' infs
  aren't.

```
rust-dos-lock shared --name guest-probe-stci -- \
    python tools/guest_probe.py --kind windows --image IMAGE \
    --put fixtures/probe-streamci-setup/stci.exe='C:\STCI\STCI.EXE' \
    --run 'C:\STCI\STCI.EXE' --log 'C:\STCI\STCI.TXT' --done done \
    --out OUT --timeout 2400
```

On both images the call for "new: the BDA receivers' class" (a new
device ID of the class {FD0A5AF4-B41D-11d2-9C95-00C04F7971E0}, with
MPE's inf and section) didn't return within the 40 minutes, so the log
ends there, with no `done`, and the cases after it didn't run: an
empty section, a trailing comma, StreamingDeviceSetupA and
StreamingDeviceSetupW, the class installer and an inf named without
its folder. #4892 lists what is left unprobed.

The images have DirectX 9.0c or the 6.1 that Windows 98 SE comes with;
Devastation installs DirectX 8.1, which wasn't probed. STREAMCI.DLL is
Windows' own: on both images it has the same version and date, and
DirectX 8.1's setup puts no STREAMCI.DLL in Devastation's copy.

## The DLL's exports

The probe's calls of StreamingDeviceSetupA and StreamingDeviceSetupW
come after the hang. Reading the DLL shows what to probe; it isn't
evidence of what they do. STREAMCI.DLL from the
image with DirectX 9.0c (SHA-256 318c9ebd4c2e3c8a3b66da05c0348570025696a3
0eb70b15d575cf276c0fc97c, image base 77760000h), read with Visual
Studio 2019's `dumpbin /exports` and `dumpbin /disasm`:

| Ordinal | Name                          | RVA      |
|---------|-------------------------------|----------|
| 1       | StreamingDeviceClassInstaller | 000017E8 |
| 2       | StreamingDeviceSetup          | 000015DA |
| 3       | StreamingDeviceSetupA         | 000015DA |
| 4       | StreamingDeviceSetupW         | 000015D7 |

StreamingDeviceSetupA has StreamingDeviceSetup's address. At
StreamingDeviceSetupW's address there is a `ret 10h` (C2 10 00), just
before StreamingDeviceSetup's code.

## What it shows

The same on both images, apart from the codecs' own lines, which the
plain image doesn't have:

- STREAMCI.DLL is in `C:\WINDOWS\SYSTEM`, file version 5.0.2020.1. It
  exports StreamingDeviceClassInstaller, StreamingDeviceSetup,
  StreamingDeviceSetupA and StreamingDeviceSetupW at ordinals 1 to 4,
  and imports SETUPAPI, ole32, MSVCRT, ADVAPI32 and KERNEL32.
- Every call that returned returned 1 in EAX and took its four
  arguments off the stack, and showed no window, in the probe's process
  or in another. The probe looks for other processes' windows only
  after a call returns, so it can't say whether the call that didn't
  return was waiting on one.
- The last error is 8 for a command with fewer than three fields, and
  is left as it was (1234h) for a device or class that isn't a GUID in
  braces, a blank after a comma, an empty reference string (`,,`, so
  the class's field holds the inf) and a sixth field. None of these
  registers anything. Otherwise it is 0, whether the inf and section
  are there or not.
- A new device of a made-up class adds, under
  `HKLM\System\CurrentControlSet\Control\DeviceClasses\{class}`, the key
  `##.#0000000000000000#{class}` with DeviceInstance
  `ROOT\SWENUM\0000` and RefCount 1, and below it
  `#{device}&<reference>` with SymbolicLink
  `\\.\0000000000000000#{class}\{device}&<reference>` and
  `Control\Linked` = 1. The GUIDs are in small letters; the reference
  string keeps its case. RefCount went up by one with each interface
  added, and down when one was unlinked.
- With an inf it can open, the interface's key gets `Device Parameters`,
  even when the section is missing or not named. The section's AddReg
  lines are written there, HKR standing for that key: the codec's CLSID
  and FriendlyName, and Merit where the inf has it. With an inf that
  isn't there, or none, there is no `Device Parameters`.
- SWENUM and Plug and Play add more: `HKLM\Enum\SW\{DEVICE}\<reference>`
  (an Unknown Device), the device under
  `Services\Class\System\0001\Devices`, and for an inf whose hardware
  ID matches, a Media class driver key and `ASD\Prob` values. In the
  "new:" calls, the interface of the made-up device before was unlinked
  (`Linked` = 0) by the time of the next call, and its class's RefCount
  dropped. The six codecs got their drivers and stay linked.
- Calling a line again changes nothing.
- After the probe deleted the keys that name the codecs' device IDs,
  the five other codecs' lines registered their interfaces again, but
  MPE's didn't, on both images.
