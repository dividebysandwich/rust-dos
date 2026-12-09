/* SUSPDLL.DLL: the DLL of SUSPRB.EXE's own that the child imports. Its
   entry point sets `attached` to 1 when a process attaches, so the
   parent can read from the child's memory whether it ran. Its base is
   fixed, so it is at the same address in both processes. */
#include <windows.h>

__declspec(dllexport) DWORD attached;

__declspec(dllexport) DWORD __stdcall susp_value(void)
{
    return attached;
}

BOOL __stdcall entry(HINSTANCE dll, DWORD reason, void *reserved)
{
    if (reason == DLL_PROCESS_ATTACH)
        attached = 1;
    return TRUE;
}
