/* DEPTH<BITS>.EXE: sets the desktop's colour depth to BITS, keeping
   its size, then starts C:\CAL.EXE. Records the result in C:\DEPTH.LOG.
   The size comes from GetSystemMetrics: Windows 95 has no
   ENUM_CURRENT_SETTINGS. A desktop already at BITS is left alone. */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int WINAPI WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    DEVMODE mode;
    LONG result = DISP_CHANGE_SUCCESSFUL;
    FILE *log;
    HDC screen;
    int bits;
    (void)instance;
    (void)previous;
    (void)show;
    (void)cmd;
    memset(&mode, 0, sizeof(mode));
    mode.dmSize = sizeof(mode);
    mode.dmPelsWidth = GetSystemMetrics(SM_CXSCREEN);
    mode.dmPelsHeight = GetSystemMetrics(SM_CYSCREEN);
    mode.dmBitsPerPel = BITS;
    mode.dmFields = DM_BITSPERPEL | DM_PELSWIDTH | DM_PELSHEIGHT;
    screen = GetDC(NULL);
    bits = GetDeviceCaps(screen, BITSPIXEL) * GetDeviceCaps(screen, PLANES);
    ReleaseDC(NULL, screen);
    if (bits != BITS)
        result = ChangeDisplaySettings(&mode, 0);
    log = fopen("C:\\DEPTH.LOG", "w");
    if (log) {
        fprintf(log, "ChangeDisplaySettings(%lu bits, %lux%lu)=%ld\n", mode.dmBitsPerPel,
                mode.dmPelsWidth, mode.dmPelsHeight, result);
        fclose(log);
    }
    if (result != DISP_CHANGE_SUCCESSFUL)
        return 2;
    Sleep(2000);
    return WinExec("C:\\CAL.EXE", SW_SHOWNORMAL) > 31 ? 0 : 3;
}
