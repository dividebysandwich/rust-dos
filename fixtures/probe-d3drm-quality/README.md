# Retained Mode device quality settings

Run on Windows 98 SE with DirectX 6.1 and a Voodoo3 3000 PCI (driver
4.11.01.1151) in 86Box. For the slots see the Microsoft DirectX 7 SDK
(700.1), `include/d3drmobj.h`, IDirect3DRMDevice, IDirect3DRMDevice2
and IDirect3DRMDevice3, and `include/d3d.h`, IDirect3DDevice2.

The RGB cases create a 128 by 64 system-memory target. The first uses
the original Direct3D device obtained through Surface1. The second and
third wrap a Direct3D 2 device through Retained Mode 2 and 3. The HAL
case uses Retained Mode 2 and a 640 by 480 flip chain. Each case
releases the original wrapper reference and calls setters on views
1, 2 and 3 in turn. The next view reads the four properties back.

| Slot | Setter | Getter slot | Initial value |
|---|---|---|---|
| 19 | SetDither | 24 | 1 |
| 20 | SetShades | 25 | 32 |
| 21 | SetQuality | 30 | 0x88 |
| 22 | SetTextureQuality | 32 | 0 |

In `win98se.txt`, `value`, quality, texture and dither are hexadecimal.
The reported shade count is decimal. All four cases return S_OK on
SetQuality(0x89), then report 0x89. The same holds for quality flags
0x80000000 and 0x80000089 and dither values 0, 1, 2, 0xffffffff and
0x80000000. Texture modes 0 through 5 succeed. Modes 6 and 0x80000000
return 0x88760316, but GetTextureQuality still reports the value set.
SetShades accepts powers of two from 1 through 256. The other tested
counts, including 0, 63, 255, 257 and 512, return 0x88760316 and
leave the count unchanged.

Two wrappers around one RGB device start with the same defaults.
Compare `other live` and `first live` for their different settings.
After dropping the first wrapper, `other after` still reports the
second wrapper's settings. In the Direct3D 2 cases, GetRenderState
continues to report the same fill mode, shade mode, dither enable,
magnification filter and minification filter set before the series.
The probe reads scalar values only. It never renders a scene.

In an x86 Visual Studio developer shell, set `$root` to the checkout,
`$build` to an empty build folder, `$image` to the reference disk,
`$box` to 86Box and `$work` to a new private work directory.

```powershell
Push-Location $build
rust-dos-lock shared --name quality-build -- cmd.exe /c "$root/fixtures/probe-d3drm-quality/build.cmd"
Pop-Location
rust-dos-lock shared --name quality-test -- python "$root/tools/guest_probe.py" --kind windows --image $image --set Video.gfxcard=voodoo3_3k_pci --86box $box --put "$build/quality.exe=C:\QUALITY.EXE" --run 'C:\QUALITY.EXE' --log 'C:\QUALITY.TXT' --done done --work $work --out "$build/results.txt"
```
