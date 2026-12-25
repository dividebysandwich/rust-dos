# The pointers that Direct3D's EnumDevices gives

`enumptr.c` keeps the pointers that the callbacks of DirectDrawEnumerateA
and of IDirect3D's, IDirect3D2's and IDirect3D3's EnumDevices get. It looks
at them again after the list has ended, in a second list, after the
interface is released, after DirectDraw is, and after DDRAW is freed and
loaded again. For each it says which module or memory holds it, which one
before it has the same address, and whether the GUID, the name and the
description are still what the callback saw. `enumptr-win98se.txt` is its
log on Windows 98 SE with DirectX 6.1 and the Voodoo3 3000 PCI driver
4.11.01.1151 in 86Box.

In this folder, with MinGW-w64:

```sh
i686-w64-mingw32-gcc-win32 -O1 -mwindows -o "$build/enumptr.exe" enumptr.c -luuid
rust-dos-lock shared --name enumptr -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --set Video.gfxcard=voodoo3_3k_pci --put "$build/enumptr.exe=C:\ENUMPTR.EXE" --run 'C:\ENUMPTR.EXE' --log 'C:\ENUMPTR.TXT' --done done --work $work --out "$build/enumptr.txt"
```

- The GUID, the description and the name of each device are constants of
  D3DIM.DLL, in a place of their own. They stay as they are after the list,
  after the interface's release and after DirectDraw's. Another list and
  the other interfaces give the same pointers.
- Windows keeps D3DIM.DLL when the program frees DDRAW, so the pointers
  last beyond that, and after DDRAW is loaded again. In rust-dos they are in
  DDRAW, which stays mapped, and a load fills them again.
- The two device descriptions are on the stack.
- IDirect3D2 lists a fourth device after the card's, the MMX one
  (881949a1). The built-in Windows doesn't have it.
- DirectDrawEnumerateA's name for the display is in DDRAW.DLL, and its
  description on the stack. The built-in Windows has the name in memory
  that goes with the list.
