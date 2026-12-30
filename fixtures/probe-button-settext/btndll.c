/* BTNDLL31.DLL and BTNDLL40.DLL: DLLs that do nothing, marked as made for
   Windows 3.10 and 4.0, for buttons with their instance (btncases.c). */
#include <windows.h>

BOOL WINAPI start(HINSTANCE inst, DWORD why, LPVOID more)
{
    return TRUE;
}
