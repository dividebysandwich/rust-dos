/* What KERNEL.515, GetProcAddress32W, gives a 16-bit program for
   KERNEL32's functions by ordinal and by name.
   Build with Open Watcom: wcl -bt=windows -l=windows -ml ord16.c */
#include <windows.h>

typedef DWORD (FAR PASCAL *Load)(LPCSTR, DWORD, DWORD);
typedef DWORD (FAR PASCAL *Find)(DWORD, LPCSTR);

static HFILE file;

static void put(LPCSTR line)
{
    _lwrite(file, line, lstrlen(line));
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    static const WORD ordinal[] = {1, 35, 326, 419, 476, 866, 5000};
    char line[80];
    HMODULE kernel = GetModuleHandle("KERNEL");
    Load load = (Load)GetProcAddress(kernel, "LOADLIBRARYEX32W");
    Find find = (Find)GetProcAddress(kernel, "GETPROCADDRESS32W");
    DWORD kernel32;
    int i;
    file = _lcreat("C:\\ORD16.TXT", 0);
    wsprintf(line, "version %08lX\r\n", GetVersion());
    put(line);
    if (load && find) {
        kernel32 = load("KERNEL32.DLL", 0, 0);
        wsprintf(line, "KERNEL32 loaded=%d\r\n", kernel32 != 0);
        put(line);
        for (i = 0; i < sizeof(ordinal) / sizeof(ordinal[0]); i++) {
            DWORD at = find(kernel32, (LPCSTR)MAKELONG(ordinal[i], 0));
            wsprintf(line, "ordinal %u present=%d\r\n", ordinal[i], at != 0);
            put(line);
        }
        wsprintf(line, "GetVersion present=%d\r\n",
                 find(kernel32, "GetVersion") != 0);
        put(line);
    } else put("no functions\r\n");
    put("done\r\n");
    _lclose(file);
    return 0;
}
