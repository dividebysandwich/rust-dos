#include <windows.h>

extern WORD FAR PASCAL DllProbe(void);
static WORD dll_marker = 1;

int FAR PASCAL LibMain(HINSTANCE owner, WORD data, WORD heap, LPSTR cmd)
{
    (void)owner;
    (void)data;
    (void)heap;
    (void)cmd;
    return 1;
}

FARPROC FAR PASCAL __export __loadds GetProbe(WORD FAR *selector)
{
    *selector = HIWORD((DWORD)(WORD FAR *)&dll_marker);
    return (FARPROC)DllProbe;
}
