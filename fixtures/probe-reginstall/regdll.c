/* REGDLL.DLL: a DLL with nothing but a REGINST resource, the INF that
   ADVPACK's RegInstall installs sections of. Built without the C
   runtime. */
#include <windows.h>

BOOL WINAPI start(HINSTANCE dll, DWORD reason, void *reserved)
{
    return TRUE;
}
