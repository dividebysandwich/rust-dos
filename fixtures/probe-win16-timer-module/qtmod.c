#include <windows.h>

static WORD caller_cs(void);
#pragma aux caller_cs = "mov ax,cs" value [ax]

typedef DWORD (FAR PASCAL *QUERY)(void);

static const char *names[] = {
    "TIMER", "timer", "TIMER.DRV", "TIMER.EXE",
    "C:\\WINDOWS\\SYSTEM\\TIMER", "C:\\WINDOWS\\SYSTEM\\TIMER.DRV",
    "TIMERX"
};

int PASCAL WinMain(HINSTANCE instance, HINSTANCE prior, LPSTR cmd, int show)
{
    char line[128];
    HFILE result = _lcreat("C:\\QTMOD.TXT", 0);
    unsigned i;
    HMODULE helper, timer;
    QUERY query;
    DWORD from_dll;
    if (result == HFILE_ERROR)
        return 1;
    wsprintf(line, "cs=%04X\r\n", caller_cs());
    _lwrite(result, line, lstrlen(line));
    for (i = 0; i < sizeof names / sizeof names[0]; ++i) {
        wsprintf(line, "%s=%04X\r\n", (LPCSTR)names[i], GetModuleHandle(names[i]));
        _lwrite(result, line, lstrlen(line));
    }
    helper = LoadLibrary("C:\\QTCALL.DLL");
    if (helper < 32)
        return 2;
    query = (QUERY)GetProcAddress(helper, "QUERYTIMER");
    if (!query)
        return 3;
    from_dll = query();
    wsprintf(line, "dll cs=%04X TIMER=%04X\r\n",
             HIWORD(from_dll), LOWORD(from_dll));
    _lwrite(result, line, lstrlen(line));

    timer = LoadLibrary("C:\\TIMER.DLL");
    if (timer < 32)
        return 4;
    wsprintf(line, "loaded TIMER=%04X TIMER.DLL=%04X\r\n",
             GetModuleHandle("TIMER"), GetModuleHandle("TIMER.DLL"));
    _lwrite(result, line, lstrlen(line));
    FreeLibrary(timer);
    FreeLibrary(helper);
    _lwrite(result, "done\r\n", 6);
    _lclose(result);
    return 0;
}
