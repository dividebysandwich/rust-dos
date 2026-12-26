/* X.DLL for win95-same-name-dlls.c (issue 2681): Which returns WHICH.
 * Built with OpenWatcom, once with WHICH=1 for A\X.DLL and once with
 * WHICH=2 for B\X.DLL, both linked at base 0x10000000:
 *   wcc386 -bt=nt -bd -DWHICH=1 win95-same-name-dlls-x.c
 *   wlink op q system nt_dll op offset=0x10000000
 *         file win95-same-name-dlls-x name A\X.DLL
 * Watcom exports Which as _Which@0.
 */
#include <windows.h>
#ifndef WHICH
#define WHICH 1
#endif
__declspec(dllexport) int __stdcall Which(void) { return WHICH; }
BOOL WINAPI DllMain(HINSTANCE h, DWORD r, LPVOID p) { return TRUE; }
