#define STRICT
#include <windows.h>

typedef LONG (WINAPI *DebugStateProc)(void);

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show) {
    HMODULE user = GetModuleHandle("USER");
    DebugStateProc state =
        (DebugStateProc)GetProcAddress(user, MAKEINTRESOURCE(231));
    HFILE output;
    char line[80];
    (void)instance;
    (void)previous;
    (void)show;
    (void)cmd;
    if (!state) return 1;

    wsprintf(line, "helper known=%02X\r\n",
             (unsigned)((DWORD)state() & 0x001f));
    output = _lopen("C:\\PRB\\DBGCRS.TXT", OF_WRITE);
    if (output == HFILE_ERROR) return 2;
    _llseek(output, 0, 2);
    _lwrite(output, line, lstrlen(line));
    _lclose(output);
    return 0;
}
