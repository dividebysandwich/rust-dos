@rem Builds the probe, twice with MinGW-w64 in WSL, its DLL with it, its
@rem DOS programs with FASM and its Windows 3.1 one with OpenWatcom, from
@rem this directory.
wsl.exe -- i686-w64-mingw32-gcc-win32 -march=i486 -O1 -s -mwindows -nostdlib -Wl,-e,_start -o doscmd.exe doscmd.c -lkernel32 -luser32
wsl.exe -- i686-w64-mingw32-gcc-win32 -march=i486 -O1 -s -mconsole -nostdlib -Wl,-e,_start -o doscon.exe doscmd.c -lkernel32 -luser32
wsl.exe -- i686-w64-mingw32-gcc-win32 -march=i486 -O1 -s -shared -nostdlib -Wl,-e,_entry@12 -o xlib.dll xlib.c
fasm tail.asm tail.com
fasm dexec.asm dexec.com
wcl -zq -bt=windows -l=windows -fe=w16.exe w16.c
