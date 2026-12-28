/* SELFN.EXE: a program that Windows loads itself and that imports the
 * function DUNZIP from DUNZIP.DLL, which loads its own segments. It logs
 * the address its import got and what GetProcAddress gives. */
#include <windows.h>
#include <string.h>

extern int FAR PASCAL DUNZIP(LPVOID);

#ifdef SELFDLL
/* SELFDE.DLL and SELFD2.DLL, ordinary libraries: log the entry point. */
int FAR PASCAL LibMain(HINSTANCE inst, WORD data, WORD heap, LPSTR cmd)
{
    char line[80];
    HFILE f;
    wsprintf(line, "LibMain instance=%04X import=%08lX", (WORD)inst,
             (DWORD)(FARPROC)DUNZIP);
    f = _lopen("C:\\PRB\\SELF.TXT", OF_WRITE);
    _llseek(f, 0, 2);
    _lwrite(f, line, lstrlen(line));
    _lwrite(f, "\r\n", 2);
    _lclose(f);
    return 1;
}
#else
int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    char line[80];
    HFILE f;

#ifdef SELFSTK
    /* SELFN1.EXE to SELFN3.EXE import nothing from DUNZIP.DLL: they
     * yield, while their parent logs their stack. SELFN3's data leaves
     * no room for a stack of 5 KB beside its heap. */
#ifdef SELFBIG
    static char __near big[0xEE00];
#endif
    int n;
#ifdef SELFBIG
    big[0] = 1;
#endif
    for (n = 0; n < 100; n++)
        Yield();
    return 0;
#else
#ifdef SELFO
    /* SELFO.EXE imports ordinal 1 of SELFD.DLL, which has no exports, and
     * SELFOE.EXE that of SELFLE.DLL. SELFD's loader leaves its blocks to
     * the task: SELFO yields, while its parent logs who owns them. */
    int i;
    FARPROC kept = (FARPROC)DUNZIP;
    wsprintf(line, "SELFO task=%04X import=%08lX\r\n",
             (WORD)GetCurrentTask(), (DWORD)kept);
    f = _lopen("C:\\PRB\\SELF.TXT", OF_WRITE);
    _llseek(f, 0, 2);
    _lwrite(f, line, strlen(line));
    _lclose(f);
    for (i = 0; i < 100; i++)
        Yield();
    return 0;
#endif
    wsprintf(line, "SELFN import=%08lX GetProcAddress=%08lX\r\n",
             (DWORD)(FARPROC)DUNZIP,
             (DWORD)GetProcAddress(GetModuleHandle("DUNZIP"), "DUNZIP"));
    f = _lopen("C:\\PRB\\SELF.TXT", OF_WRITE);
    _llseek(f, 0, 2);
    _lwrite(f, line, strlen(line));
    _lclose(f);
    return 0;
#endif
}
#endif
