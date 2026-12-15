/* A Win16 program that starts STD.EXE, so that it logs what a Win32
   GUI program that a Windows 3.1 task starts gets. */
#include <windows.h>

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    (void)inst;
    (void)prev;
    (void)cmd;
    (void)show;
    WinExec("C:\\STD\\STD.EXE win16", SW_SHOWNORMAL);
    return 0;
}
