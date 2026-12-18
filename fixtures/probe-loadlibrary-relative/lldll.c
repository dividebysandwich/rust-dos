/* LLDLL.DLL: an empty DLL for LLREL.EXE to load. Built without the C
   runtime (build.cmd). */
#include <windows.h>

BOOL WINAPI DllMain(HINSTANCE inst, DWORD reason, LPVOID reserved)
{
    return TRUE;
}
