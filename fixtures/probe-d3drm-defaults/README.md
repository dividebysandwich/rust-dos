# Retained Mode texture defaults

Run on Windows 98 SE with DirectX 6.1 and the Voodoo3 3000 PCI
(4.11.01.1151) in 86Box. The helper supplies a two by two RGB image.
See the Microsoft DirectX 7 SDK (700.1), include/d3drm.h for the
IDirect3DRM, IDirect3DRM2 and IDirect3DRM3 vtables, include/d3drmobj.h
for the corresponding texture interfaces and include/d3drmdef.h for
D3DRMIMAGE.

Root slots 28 and 29 set the color and shade counts. Each group first
keeps an old texture alive. After each change, the three samples are
fresh textures created in interface order 1, 2, 3. Texture slots 25 and
26 read the shade and color counts. Initial values are 16 shades and 8
colors. Only fresh textures pick up changes, even from a second root
(other). Changing a texture through slots 15 and 16 (instance) leaves
the next one (fresh) alone.

After releasing all root references and recreating the root in the
same process with the library still loaded, the defaults remain 64
shades and 128 colors (new). Both setters succeed and retain even the
zero and 512 values in the final series. The helper uses textures to
observe Windows' defaults. It does not test rendering.

Use an x86 Visual Studio developer shell. In PowerShell, set `$root`
to the checkout, `$image` to the Windows 98 SE reference disk, `$box`
to 86Box, `$build` to an empty build folder and `$work` to a new
private work directory.

```powershell
Push-Location $build
rust-dos-lock shared --name shades-build -- cmd.exe /c "$root/fixtures/probe-d3drm-defaults/build.cmd"
Pop-Location
rust-dos-lock shared --name shades-test -- python "$root/tools/guest_probe.py" --kind windows --image $image --set Video.gfxcard=voodoo3_3k_pci --86box $box --put "$build/shades.exe=C:\SHADES.EXE" --run 'C:\SHADES.EXE' --log 'C:\SHADES.TXT' --done done --work $work --out "$build/results.txt"
```
