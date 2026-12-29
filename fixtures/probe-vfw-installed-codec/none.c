/* PRBNONE.DLL: a DLL with no DriverProc, which a [drivers32] line names. */
#include <windows.h>
BOOL WINAPI entry(HINSTANCE h, DWORD why, void *p) { return TRUE; }
__declspec(dllexport) void nothing(void) {}
