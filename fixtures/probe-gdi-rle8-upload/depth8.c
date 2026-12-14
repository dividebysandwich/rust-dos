#include <windows.h>
#include <stdio.h>
#include <string.h>

int WINAPI WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    DEVMODE mode;
    LONG result;
    FILE *log;
    (void)instance;
    (void)previous;
    (void)cmd;
    (void)show;
    memset(&mode, 0, sizeof(mode));
    mode.dmSize = sizeof(mode);
    if (!EnumDisplaySettings(NULL, ENUM_CURRENT_SETTINGS, &mode))
        return 1;
    mode.dmBitsPerPel = 8;
    mode.dmFields = DM_BITSPERPEL | DM_PELSWIDTH | DM_PELSHEIGHT;
    result = ChangeDisplaySettings(&mode, 0);
    log = fopen("C:\\DEPTH.LOG", "w");
    if (log) {
        fprintf(log, "ChangeDisplaySettings=%ld\n", result);
        fclose(log);
    }
    if (result != DISP_CHANGE_SUCCESSFUL)
        return 2;
    Sleep(2000);
    return WinExec("C:\\BLIT.EXE", SW_SHOWNORMAL) > 31 ? 0 : 3;
}
