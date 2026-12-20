# Retained Mode texture defaults

Run on Windows 98 SE with DirectX 6.1 and the Voodoo3 3000 PCI
(4.11.01.1151) in 86Box. The helper supplies a two by two RGB image.
See the Microsoft DirectX 7 SDK (700.1), include/d3drm.h for the
IDirect3DRM, IDirect3DRM2 and IDirect3DRM3 vtables, include/d3drmobj.h
for the corresponding texture interfaces and include/d3drmdef.h for
D3DRMIMAGE.

Root slots 28 and 29 set the color and shade counts. Texture slots
25 and 26 read the shade and color counts. Initial values are 16
shades and 8 colors. The first root requests 32 shades as LEGO Island
does. The second and third interfaces request 64 and 128 respectively.

Each group keeps an old texture alive. The separate root sees the new
shade count immediately (other-shades), before the color count changes.
Each set of three samples (shades or both) uses fresh textures created
in interface order 1, 2, 3. Only fresh textures pick up changes.
Changing one texture through slots 15 and 16 (instance) leaves the next
one (fresh) alone.

After releasing all root references and recreating the root in the
same process with the library still loaded, the defaults remain 128
shades and 64 colors (new). The final series uses IDirect3DRM version
1 only. Both setters succeed and retain even the zero and 512 values
tested there. The helper does not test rendering.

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
