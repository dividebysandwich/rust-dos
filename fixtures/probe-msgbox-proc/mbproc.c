/* Open Watcom: wcl -bt=windows -l=windows -zW mbproc.c */
#include <windows.h>
#include <stdio.h>

static int present, color, visible;

void CALLBACK _export check(HWND window, UINT msg, UINT id, DWORD ticks)
{
    HWND box = FindWindow("#32770", "BoxProc");
    HWND button;
    DLGPROC proc;
    HDC dc;
    if (!box)
        return;
    KillTimer(NULL, id);
    button = GetDlgItem(box, IDOK);
    proc = (DLGPROC)GetWindowLong(box, DWL_DLGPROC);
    present = proc != NULL;
    if (proc) {
        dc = GetDC(button);
        color = !!proc(box, WM_CTLCOLOR, (WPARAM)dc, MAKELONG(button, CTLCOLOR_BTN));
        ReleaseDC(button, dc);
        visible = !!IsWindowVisible(box);
    }
    if (IsWindowVisible(box))
        EndDialog(box, 42);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    int result;
    FILE *f;
    TIMERPROC timer = (TIMERPROC)MakeProcInstance((FARPROC)check, inst);
    SetTimer(NULL, 0, 1000, timer);
    result = MessageBox(NULL, "Test", "BoxProc", MB_OKCANCEL | MB_ICONQUESTION);
    f = fopen("C:\\MBPROC.TXT", "w");
    if (!f)
        return 1;
    fprintf(f, "proc=%d color=%d visible=%d result=%d\n",
            present, color, visible, result);
    fprintf(f, "done\n");
    fclose(f);
    return 0;
}
