# Windows 98 SE's SetupCopyOEMInfA and SetupDi functions

This probe is for DirectX 9.0c's setup (October 2006 redistributable,
#2830, #4590). Its DXUPDATE.DLL loads SETUPAPI.DLL and gives up on it,
and on the install, unless it finds SetupCopyOEMInfA,
SetupDiGetClassDevsA, SetupDiEnumDeviceInfo,
SetupDiGetDeviceRegistryPropertyA, SetupDiSetDeviceRegistryPropertyA
and SetupDiDestroyDeviceInfoList beside the functions the other SETUPAPI
probes cover. It calls SetupCopyOEMInfA(path, NULL, SPOST_PATH, 0,
buffer, MAX_PATH, NULL, NULL) for a driver's INF, and lists every
class's devices (DIGCF_ALLCLASSES) to find one by an ID from the
package's INF, reading HardwareID with a size query first, and setting
bit 20h of its ConfigFlags. On Windows 98 SE, the October 2006 package
installed without either: its plug-ins didn't ask for them. The probe
asks Windows 98 SE what the six functions do, and
SetupDiGetDeviceInstanceIdA, which the probe itself uses to name the
devices.

`setupdev.c` writes INF files of its own to `C:\SADEV` and logs to
`C:\SADEV\SADEV.TXT`:

1. SetupCopyOEMInfA as DXUPDATE.DLL calls it; of an INF, again, again
   with SP_COPY_NOOVERWRITE, of another file with the same name, of one
   with no provider, with SPOST_NONE, SPOST_URL and a media type that
   isn't one (7), without a buffer, with a buffer of 5, of a file and a
   folder that aren't there, of a relative name, of an INF that is in
   `C:\WINDOWS\INF` already (Windows' own MOTOWN.INF, and one the probe
   writes there), the last also with SP_COPY_NOOVERWRITE. It logs the
   result, the last error, the name, the size and the component pointer,
   whether the copy has the source's bytes, and the `OEM*.INF` files of
   the INF folder before and after;
2. SetupDiGetClassDevsA with every class (DIGCF_ALLCLASSES), with
   DIGCF_PRESENT too, with no class and no flags, of the System class
   (alone, present, and with DIGCF_ALLCLASSES), of the enumerator BIOS
   (in both cases, with every class and with the System class) and one
   that isn't there, with flag 40h, DIGCF_DEVICEINTERFACE and
   DIGCF_PROFILE, and with DIGCF_DEFAULT; the number of devices and the
   first and last one's instance ID;
3. SetupDiEnumDeviceInfo over the present devices and over every one,
   with each device's class, whether DevInst and Reserved are set, and
   its properties HardwareID, ConfigFlags, CompatibleIDs, DeviceDesc,
   Class, ClassGUID, Driver and Mfg, each by a size query and then into
   a buffer of 400h (a zero is logged as `|`); then cbSize 0 and 32, an
   index past the end, a set that isn't one and INVALID_HANDLE_VALUE;
4. SetupDiGetDeviceRegistryPropertyA with buffers of every size around
   the queried one, for HardwareID of two devices, DeviceDesc and
   ConfigFlags; without a buffer and a size of 100, without the type and
   size pointers, of property 1000h, of UINumber, which the devices
   don't have, and with cbSize 0;
5. SetupDiSetDeviceRegistryPropertyA of ConfigFlags with bit 20h, of 2
   bytes, without a buffer, of HardwareID from 4 bytes and from a list
   of two IDs, of DeviceDesc, FriendlyName and Mfg, of property 1000h
   and of Class, and with cbSize 0, each with what the device's key in
   `HKLM\Enum` holds after it; ConfigFlags is set back last;
6. SetupDiGetDeviceInstanceIdA without a buffer, with one of 512 and of
   8 bytes, and with cbSize 0;
7. SetupDiDestroyDeviceInfoList of both sets, of the first again, and of
   INVALID_HANDLE_VALUE.

The probe logs paths, numbers, registry data and its own text: Windows'
own text stays out of the log, apart from the device descriptions and
manufacturers in the registry. `build.cmd` builds `SADEV.EXE` with
Visual Studio 2019's compiler (14.29) in an x86 developer command
prompt, without the C runtime.

## The run

Windows 98 SE ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md), from a copy of a fresh
installed disk image. The program ran from the `run=` line of
`WIN.INI`. Its log is `results-win98se-86box.txt`, and that of the
built-in Windows, from a build of the branch, is `results-rust-dos.txt`.

```
rust-dos-lock shared --name guest-probe-setupapi-devices -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-setupapi-devices/sadev.exe='C:\SADEV\SADEV.EXE' \
    --run 'C:\SADEV\SADEV.EXE' --log 'C:\SADEV\SADEV.TXT' --done done \
    --out fixtures/probe-setupapi-devices/results-win98se-86box.txt \
    --rust-dos path/to/rust-dos.exe \
    --rust-dos-out fixtures/probe-setupapi-devices/results-rust-dos.txt
```

## What it shows

- SetupCopyOEMInfA copies the INF to `C:\WINDOWS\INF\oemN.inf`, with
  the first N from 0 that no file has, in lower case, and gives that
  path and its size with its zero (24). A file whose bytes an `oem*.inf`
  there has already isn't copied again: that file's path is the answer.
  Another file with the same name gets the next number. An INF in the
  INF folder already isn't copied: the answer is its path as given. In
  both cases SP_COPY_NOOVERWRITE fails with ERROR_FILE_EXISTS, with the
  path and size written all the same. The component pointer is never
  written.
- Without a buffer it succeeds and gives the size; a buffer too small
  fails with ERROR_INSUFFICIENT_BUFFER and gives the size. A media type
  above SPOST_URL fails with ERROR_INVALID_PARAMETER, a file that isn't
  there or a relative name with ERROR_FILE_NOT_FOUND, a folder that
  isn't there with ERROR_PATH_NOT_FOUND, none of them writing the size.
- SetupDiGetClassDevsA with DIGCF_ALLCLASSES gives every device in
  `HKLM\Enum` (three levels down: enumerator, device, instance), absent
  ones included, in the registry's order; with DIGCF_PRESENT too, only
  those that have a devnode, in the devnodes' order. A class GUID keeps
  that class's devices, and is ignored with DIGCF_ALLCLASSES. An
  enumerator keeps its devices, in any case; one that isn't there gives
  an empty set. Flag 40h and DIGCF_PROFILE change nothing, and
  DIGCF_DEVICEINTERFACE gave two devices. No class without
  DIGCF_ALLCLASSES, and DIGCF_DEFAULT, fail with
  ERROR_INVALID_PARAMETER and INVALID_HANDLE_VALUE.
- SetupDiEnumDeviceInfo writes the device's class GUID (zeros for none)
  and sets DevInst and Reserved. A cbSize other than 28 fails with
  ERROR_INVALID_USER_BUFFER, an index past the end with
  ERROR_NO_MORE_ITEMS, a set that isn't one with ERROR_INVALID_HANDLE.
- SetupDiGetDeviceRegistryPropertyA gives the registry value's own type
  (REG_SZ for HardwareID). A value that isn't there fails with
  ERROR_INVALID_DATA, type 0 and the size not written; so does a buffer
  of NULL with a size. Property 1000h fails with
  ERROR_INVALID_REG_PROPERTY (E0000209h), cbSize 0 with
  ERROR_INVALID_PARAMETER.
- For a property that isn't a list, the size is the value's: a smaller
  buffer fails with ERROR_INSUFFICIENT_BUFFER, and a buffer of that size
  or more gets the value.
- HardwareID and CompatibleIDs are lists: a REG_SZ value with commas
  comes out with a zero for each comma and one more zero at the end.
  With D the value's bytes with its zero, the size query gives D + 1
  and succeeds. A buffer smaller than D fails with
  ERROR_INSUFFICIENT_BUFFER, the size given as the needed one and the
  buffer untouched; one of D or D + 1 fails the same way, needing D + 2,
  with the value written and zeros in its last two bytes; one of D + 2
  or more succeeds, giving the buffer's size as the needed one.
- SetupDiSetDeviceRegistryPropertyA writes ConfigFlags as REG_BINARY of
  the bytes given, DeviceDesc and FriendlyName as REG_SZ, and HardwareID
  as a REG_MULTI_SZ of its first ID and a comma, with no zero. Mfg
  succeeds. Class and property 1000h fail with
  ERROR_INVALID_REG_PROPERTY, no buffer with ERROR_INVALID_DATA, cbSize
  0 with ERROR_INVALID_PARAMETER.
- SetupDiGetDeviceInstanceIdA gives the device's key under `HKLM\Enum`
  and its size with its zero. Without a buffer, or with one too small,
  it fails with ERROR_INSUFFICIENT_BUFFER and gives the size; cbSize 0
  fails with ERROR_INVALID_PARAMETER.
- SetupDiDestroyDeviceInfoList succeeds, and fails with
  ERROR_INVALID_HANDLE for a set destroyed already or
  INVALID_HANDLE_VALUE.

The two logs differ in these places:

- the devices: the built-in Windows' registry has two in `HKLM\Enum`
  (the sound card and the video card), none of the System class and
  none of the BIOS enumerator, where Windows 98 SE has 71, of them 48
  present;
- `MOTOWN.INF` and `OEMCPL.INF`, which Windows 98 SE has in its INF
  folder and the built-in Windows doesn't;
- DIGCF_DEVICEINTERFACE, which gives an empty set on the built-in
  Windows: what Windows 98 SE's two devices have in common wasn't
  probed;
- the value ConfigFlags held before the probe set bit 20h, so the bytes
  the probe then wrote as a HardwareID (`0,` and ` ,`).
