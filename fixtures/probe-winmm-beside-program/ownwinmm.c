/* A winmm.dll of our own: timeGetTime gives a number that Windows' own
 * never gives twice in a row, and marker says whose DLL it is. */
#include <windows.h>
__declspec(dllexport) DWORD WINAPI timeGetTime(void) { return 0x0BADCAFE; }
__declspec(dllexport) DWORD WINAPI marker(void) { return 1; }
BOOL WINAPI DllMainCRTStartup(HINSTANCE h, DWORD why, LPVOID r) { return TRUE; }
