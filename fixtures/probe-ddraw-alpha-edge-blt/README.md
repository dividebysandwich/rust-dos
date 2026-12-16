# DirectDraw Blt alpha flags

The Windows 98 SE DirectX 7 probe uses the S3 ViRGE PCI in 86Box.
Both surfaces inherit the RGB555 display format. The source is in
system memory, and the destination is tested in both video memory
(caps 00004000) and system memory (caps 00000800).

For each pair the probe calls Blt on IDirectDrawSurface and revisions
2, 3, 4 and 7. The result columns are the effects case, Blt flags,
Blt HRESULT, read-back HRESULT and the two destination words. Case 0
passes no DDBLTFX, case 1 supplies the correct size, case 2 sets
dwSize to zero, and case 3 adds surface pointers to the correctly
sized structure for flags that specify a surface override.

For every revision and both destination memory types, the individual
and combined alpha flags tested copy the source words F81F and 07E0
with a correctly sized DDBLTFX. With a null DDBLTFX, each of the four
override bits (02, 08, 40 and 100 hex) requires it. Other alpha flags,
including 10 hex on its own or with WAIT, copy with a null pointer.
A supplied DDBLTFX with size zero fails even for the plain WAIT blit.
Validation failures return 80070057 and leave both destination words
at their initialized value 001F.

Build the C probe with Open Watcom on Windows, with WATCOM and
INCLUDE set for the Windows compiler and headers.

```text
wcc386 -bt=nt -s probe.c
wlink system nt_win option start=entry_ name atvblt.exe file probe.obj library ddraw.lib
```

On an installed Windows 98 SE DirectX 7 probe image, run under
the shared machine lock. The default S3 ViRGE PCI machine needs
no additional driver installation.

```sh
rust-dos-lock shared --name ddraw-edge -- python tools/guest_probe.py \
    --kind windows --image w98se-dx7.img --put atvblt.exe=ATVBLT.EXE \
    --run 'C:\ATVBLT.EXE' --log ATVBLT.LOG --done done --out results.txt
```
