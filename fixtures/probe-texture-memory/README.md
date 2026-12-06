# Texture memory on an AGP card

This probe is for #3291. The Sims 2 offers screens larger than 800x600
only when the first `IDirect3DDevice9::GetAvailableTextureMem` it calls
gives 64 MB or more. A driver for an AGP card counts AGP memory there,
along with the card's own, and puts `D3DPOOL_DEFAULT` textures in AGP
memory once its own is full. The probe measures both on a real system.

`texmem.c` writes `C:\TEXMEM\RESULTS.TXT`:

- `IDirectDraw7::GetCaps`, with `dwCaps2`'s `DDCAPS2_NONLOCALVIDMEM`
  and the video memory's total and free bytes;
- `IDirectDraw7::GetAvailableVidMem` for video memory, local and
  non-local (AGP), and for textures in each;
- the Direct3D 9 adapter and its driver's version;
- `GetAvailableTextureMem` on a windowed HAL device before any
  resource is made;
- `GetAvailableTextureMem` after every 4 MB of 256x256 `X8R8G8B8`
  textures in `D3DPOOL_DEFAULT`, made until one fails or 256 MB are
  made, and which error the failure gave.

It uses no C runtime, so it runs on Windows 98 SE with DirectX 9.0c.
With MSVC's x86 tools (`vcvars32.bat`):

```
cl /nologo /Od /GS- texmem.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib uuid.lib dxguid.lib /OUT:texmem.exe
```

Windows 98 then needs the executable's subsystem version set to 4.0 (the
linker writes 6.0, which Windows 98 refuses).

## Results

None yet. It needs Windows 98 SE with DirectX 9.0c on an AGP card whose
driver has a Direct3D 9 HAL, such as a GeForce4 MX. 86Box 6.0 emulates
no such card. Windows 98 SE found no driver on its CD for 86Box's S3
ViRGE/GX2 (AGP), and installed only its standard VGA driver. On the PCI
ViRGE, which it has a driver for, the image's DirectX 6.1 has no
`DirectDrawCreateEx` or `Direct3DCreate9`, and the card has no AGP
memory.
