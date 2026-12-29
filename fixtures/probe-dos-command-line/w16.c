/* W16.EXE: a Windows 3.1 program that adds WinMain's command line, the
 * command tail in its PSP and its GetModuleFileName to C:\PRB\DOSCMD.TXT,
 * in brackets. */
#include <windows.h>

static HFILE file;

static void put(const char FAR *text, int length)
{
    if (length)
        _lwrite(file, text, length);
}

int PASCAL WinMain(HINSTANCE self, HINSTANCE before, LPSTR line, int show)
{
    static char path[200];
    const char FAR *psp = (const char FAR *)MAKELP(GetCurrentPDB(), 0x80);
    file = _lopen("C:\\PRB\\DOSCMD.TXT", OF_WRITE);
    if (file == HFILE_ERROR)
        return 1;
    _llseek(file, 0, 2);
    put("  winmain [", 11);
    put(line, lstrlen(line));
    put("]\r\n  tail [", 11);
    put(psp + 1, psp[0]);
    put("]\r\n  from [", 11);
    put(path, GetModuleFileName(self, path, sizeof(path)));
    put("]\r\n", 3);
    _lclose(file);
    return 0;
}
