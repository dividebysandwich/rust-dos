# Legacy DirectDraw alpha edge flag

On Windows 98 SE with DirectX 7, a legacy IDirectDrawSurface blit
with DDBLT_ALPHAEDGEBLEND copied both test words from system
memory to video memory and from system memory to system memory.
Both surfaces inherited the RGB555 display format from the S3 ViRGE.
The source words were F81F and 07E0 and the destination started
with 001F in both positions.

For each destination, the first two rows use the edge flag with
and without DDBLT_WAIT and pass a null DDBLTFX. The third is a
plain DDBLT_WAIT control. The fourth and fifth use DDBLTFX with
an 8-bit edge blend value of 128, first on the full surface and
then on only the two test pixels. The last three rows probe the
adjacent alpha flags as controls.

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