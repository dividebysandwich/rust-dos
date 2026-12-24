/* The 16-bit program: common.h's commands. mciexe32.c starts it. */
#include <windows.h>
#include "common.h"

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show) {
    all("MMSYSTEM.DLL");
    texts("MMSYSTEM.DLL", "mciGetErrorString");
    _lclose(_lcreat(OVER, 0));
    return 0;
}
