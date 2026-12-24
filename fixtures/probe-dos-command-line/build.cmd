@rem Builds the probe twice with MinGW-w64 in WSL, from this directory.
wsl.exe -- i686-w64-mingw32-gcc-win32 -march=i486 -O1 -s -mwindows -nostdlib -Wl,-e,_start -o doscmd.exe doscmd.c -lkernel32 -luser32
wsl.exe -- i686-w64-mingw32-gcc-win32 -march=i486 -O1 -s -mconsole -nostdlib -Wl,-e,_start -o doscon.exe doscmd.c -lkernel32 -luser32
