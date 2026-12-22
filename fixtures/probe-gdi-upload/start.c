/* The entry point of the probes that MinGW builds (build-mingw.sh):
   Windows 98's MSVCRT.DLL lacks what MinGW's own startup code needs, so
   they link without it and call WinMain from here. */
#include <windows.h>

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show);

void start(void)
{
    ExitProcess((UINT)WinMain(GetModuleHandleA(NULL), NULL, "", SW_SHOWNORMAL));
}
