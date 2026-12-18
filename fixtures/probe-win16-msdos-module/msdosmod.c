#include <windows.h>

static WORD caller_cs(void);
#pragma aux caller_cs = "mov ax,cs" value [ax]

int PASCAL WinMain(HINSTANCE instance, HINSTANCE prior, LPSTR cmd, int show)
{
    static const char *names[] = {
        "MSDOS", "TIMER", "timer", "TIMER.EXE", "TIMER.DLL", "C:\\TIMER",
        "msdos", "MSDOS.EXE", "MSDOS.DLL", "C:\\MSDOS",
        "MSDOSX", "MSDOSMOD", "MSDOSMOD.EXE", "C:\\MSDOSMOD.EXE",
        "C:\\OTHER\\MSDOSMOD.EXE", "MODQUERY", "MODQUERY.EXE",
        "C:\\MODQUERY", "DOS", "KERNEL"
    };
    HFILE result = _lcreat("C:\\MSDOSMOD.TXT", 0);
    char line[160];
    char path[80];
    unsigned i;
    UINT length;
    UINT usage;
    HMODULE handle;

    if (result == HFILE_ERROR)
        return 1;
    wsprintf(line, "cs=%04X instance=%04X\r\n", caller_cs(), instance);
    _lwrite(result, line, lstrlen(line));
    for (i = 0; i < sizeof names / sizeof names[0]; ++i) {
        handle = GetModuleHandle(names[i]);
        wsprintf(line, "%s=%04X\r\n", (LPCSTR)names[i], handle);
        _lwrite(result, line, lstrlen(line));
    }
    handle = GetModuleHandle("MSDOS");
    lstrcpy(path, "unchanged");
    length = GetModuleFileName(handle, path, sizeof path);
    usage = GetModuleUsage(handle);
    wsprintf(line, "usage=%04X file_length=%u file=%s\r\n",
             usage, length, (LPCSTR)path);
    _lwrite(result, line, lstrlen(line));
    _lwrite(result, "done\r\n", 6);
    _lclose(result);
    return 0;
}
