# Direct3D device interfaces queried through a surface

The helper runs on Windows 98 SE with DirectX 6.1 and the Voodoo3 3000
PCI (driver 4.11.01.1151) in 86Box. It checks an RGB device on a
system-memory surface and a HAL device on a 640 by 480 flip chain.
See the Microsoft DirectX 7 SDK (700.1), include/ddraw.h for surfaces
and include/d3d.h for device interfaces.

The birth column (born4) distinguishes a DirectDraw4-created target
from a DirectDraw-created one. The via column names the interface
queried for a device, Surface1 (1) or Surface4 (4). The control (2)
creates a device through Direct3D2 and queries that for Device1.
The a and b counts are those of Surface1 and Surface4.

Queries 0 to 5 from Device1 ask for IUnknown, Device1, Device2,
Device3, Surface1 and Surface4 respectively. In the Surface1 case,
IUnknown and Surface1 return the target address. AddRef on the
device increases the Surface1 count. Queries for the three device
interfaces return E_INVALIDARG. A Surface4 query for a device also
returns E_INVALIDARG, even on a surface originally made as Surface1.

The early cases release the caller’s Surface1 before the device. A
subsequent Surface1 query still succeeds. The final device release
returns zero except when the flip chain also owns that Surface1.

In the control the device has its own count. It can return Device1
and Device2. The control distinguishes the construction paths.

Use an x86 Visual Studio developer shell. In PowerShell, set `$root`
to the checkout, `$image` to the Windows 98 SE reference disk, `$box`
to 86Box, `$build` to an empty build folder and `$work` to a new
private work directory.

```powershell
Push-Location $build
rust-dos-lock shared --name devqi-build -- cmd.exe /c "$root/fixtures/probe-d3d-surface-device/build.cmd"
Pop-Location
rust-dos-lock shared --name devqi-test -- python "$root/tools/guest_probe.py" --kind windows --image $image --set Video.gfxcard=voodoo3_3k_pci --86box $box --put "$build/devqi.exe=C:\DEVQI.EXE" --run 'C:\DEVQI.EXE' --log 'C:\DEVQI.TXT' --done done --work $work --out "$build/results.txt"
```
