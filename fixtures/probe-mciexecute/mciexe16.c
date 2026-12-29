/* The 16-bit program: common.h's commands. mciexe32.c starts it. */
#include <windows.h>
#include "common.h"

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show) {
    HINSTANCE mm = LoadLibrary("MMSYSTEM.DLL");
    put(GetProcAddress(mm, MAKEINTRESOURCE(712)) == GetProcAddress(mm, "mciExecute")
            ? "712 is mciExecute"
            : "712 is another");
    all("MMSYSTEM.DLL");
    texts("MMSYSTEM.DLL", "mciGetErrorString");
    device_texts("MMSYSTEM.DLL", "waveOutGetErrorText");
    device_texts("MMSYSTEM.DLL", "waveInGetErrorText");
    device_texts("MMSYSTEM.DLL", "midiOutGetErrorText");
    device_texts("MMSYSTEM.DLL", "midiInGetErrorText");
    _lclose(_lcreat(OVER, 0));
    return 0;
}
