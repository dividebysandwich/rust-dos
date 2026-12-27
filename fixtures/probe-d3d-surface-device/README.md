# Direct3D device interfaces queried through a surface

The helper runs on Windows 98 SE in 86Box. `win98se.txt` uses DirectX
6.1 and a Voodoo3 3000 PCI (driver 4.11.01.1151). The second run,
`win98se-trio64.txt`, uses an S3 Trio64. Direct3D2 enumerates a HAL
only on the Voodoo3. Both runs ask for an RGB device on a system-memory
surface (`hal=0`) and a HAL device on a 640 by 480 flip chain (`hal=1`).
The last cases (`hal=2`) request the HAL on a 64 by 64 offscreen
surface in the same display mode, with no explicit memory pool or
pixel format, as in the Direct3D regression tests.
See the Microsoft DirectX 7 SDK (700.1), include/ddraw.h for surfaces
and include/d3d.h for device interfaces.

The birth column (born4) distinguishes a DirectDraw4-created target
from a DirectDraw-created one. The via column names the interface
queried for a device, Surface1 (1) or Surface4 (4). The control (2)
creates a device through Direct3D2 and queries that for Device1.
The a and b counts are those of Surface1 and Surface4.

Queries 0 to 5 from Device1 ask for IUnknown, Device1, Device2,
Device3, Surface1 and Surface4 respectively. On a successful device
request through Surface1, IUnknown and Surface1 return the target
address. AddRef on the device increases the Surface1 count. Queries
for the three device interfaces return E_INVALIDARG. A Surface4 query
for a device also returns E_INVALIDARG, even on a surface originally
made as Surface1.

On the Trio64 a HAL request through Surface1 returns E_NOINTERFACE,
while Surface4 still reports E_INVALIDARG. For device requests on
surfaces and queries 0 to 5, the helper puts the calling interface
in the output slot. Failures clear it (`cleared=1` or `present=0`).

Each case requests one device. The helper checks whether the Surface4
query succeeds and what count it returns, without comparing Surface4
addresses. It does not request another device while the first is live.

The early cases with a device release the caller’s Surface1 before
the device. A subsequent Surface1 query still succeeds. The last
device Release returns the remaining Surface1 count. The helper keeps
the front surface alive throughout. These results do not describe
destruction of the chain first.

Where the control creates a device, it has its own count and can
return Device1 and Device2. On the Trio64, creating the HAL through
Direct3D2 returns E_NOINTERFACE.

Use an x86 Visual Studio developer shell. In PowerShell, set `$root`
to the checkout, `$image` to the Windows 98 SE reference disk, `$box`
to 86Box, `$build` to an empty build folder and `$work` to a new
private work directory. For the second run use the Trio64 reference
disk and replace `voodoo3_3k_pci` with `s3_trio64_pci` below.

```powershell
Push-Location $build
rust-dos-lock shared --name devqi-build -- cmd.exe /c "$root/fixtures/probe-d3d-surface-device/build.cmd"
Pop-Location
rust-dos-lock shared --name devqi-test -- python "$root/tools/guest_probe.py" --kind windows --image $image --set Video.gfxcard=voodoo3_3k_pci --86box $box --put "$build/devqi.exe=C:\DEVQI.EXE" --run 'C:\DEVQI.EXE' --log 'C:\DEVQI.TXT' --done done --work $work --out "$build/results.txt"
```
