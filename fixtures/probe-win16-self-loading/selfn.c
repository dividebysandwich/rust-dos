/* SELFN.EXE: a program that Windows loads itself and that imports the
 * function DUNZIP from DUNZIP.DLL, which loads its own segments. It logs
 * the address its import got and what GetProcAddress gives. */
#include <windows.h>
#include <string.h>

extern int FAR PASCAL DUNZIP(LPVOID);

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    char line[80];
    HFILE f;

    wsprintf(line, "SELFN import=%08lX GetProcAddress=%08lX\r\n",
             (DWORD)(FARPROC)DUNZIP,
             (DWORD)GetProcAddress(GetModuleHandle("DUNZIP"), "DUNZIP"));
    f = _lopen("C:\\PRB\\SELF.TXT", OF_WRITE);
    _llseek(f, 0, 2);
    _lwrite(f, line, strlen(line));
    _lclose(f);
    return 0;
}
