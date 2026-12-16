#include <windows.h>
#include <stdio.h>

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    FILE *out;
    MSG m;
    UINT timer;
    DWORD boot = GetTickCount(), start, end, status;
    while (GetTickCount() - boot < 16000)
        Yield();
    out = fopen("C:\\PROBE.TXT", "w");
    while (PeekMessage(&m, NULL, 0, 0, PM_REMOVE))
        DispatchMessage(&m);
    GetQueueStatus(QS_ALLINPUT);
    timer = SetTimer(NULL, 0, 350, NULL);
    start = GetTickCount();
    WaitMessage();
    end = GetTickCount();
    status = GetQueueStatus(QS_TIMER);
    fprintf(out, "timer-created=%d elapsed=%d queue=%08lx timer=%d\n",
        timer != 0, end - start >= 250, status,
        !!PeekMessage(&m, NULL, WM_TIMER, WM_TIMER, PM_REMOVE));
    KillTimer(NULL, timer);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
