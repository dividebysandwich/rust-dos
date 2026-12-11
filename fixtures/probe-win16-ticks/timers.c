/* timers.c: how often Windows 3.1's SetTimer timers come, by period.
 * For periods of 1, 10, 54, 55, 56, 60, 100, 110, 120, 150, 165 and
 * 1000 ms: a timer with a callback, 12 calls, each with the time
 * DispatchMessage gives it, GetTickCount and timeGetTime, and the step
 * of each from the call before. The first call's line gives the time
 * from SetTimer. Writes C:\TIMERS.TXT, then exits Windows ("stay": it
 * stays).
 * Build: wcl -bt=windows -l=windows -zW timers.c mmsystem.lib */
#include <windows.h>
#include <mmsystem.h>

static char line[160];
static HFILE out;
static int calls;
static DWORD last_time, last_mm;

static void put(const char *s) { _lwrite(out, s, lstrlen(s)); }

void CALLBACK _export timer(HWND hwnd, UINT msg, UINT id, DWORD time)
{
    DWORD mm = timeGetTime();
    wsprintf(line, "  dwTime=%lu step=%lu tick=%lu mm=%lu mmstep=%lu\r\n", time,
             time - last_time, GetTickCount(), mm, mm - last_mm);
    put(line);
    last_time = time;
    last_mm = mm;
    calls++;
}

static const UINT periods[] = {1, 10, 54, 55, 56, 60, 100, 110, 120, 150, 165, 1000};

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    OFSTRUCT of;
    MSG msg;
    FARPROC proc;
    UINT id;
    int i;
    out = OpenFile("C:\\TIMERS.TXT", &of, OF_CREATE | OF_WRITE);
    proc = MakeProcInstance((FARPROC)timer, inst);
    for (i = 0; i < sizeof periods / sizeof periods[0]; i++) {
        calls = 0;
        last_time = GetTickCount();
        last_mm = timeGetTime();
        wsprintf(line, "period %u: set at tick=%lu mm=%lu\r\n", periods[i], last_time, last_mm);
        put(line);
        id = SetTimer(NULL, 0, periods[i], (TIMERPROC)proc);
        while (calls < 12 && GetMessage(&msg, NULL, 0, 0)) DispatchMessage(&msg);
        KillTimer(NULL, id);
    }
    put("done\r\n");
    _lclose(out);
    if (lstrcmpi(cmd, "stay") != 0) ExitWindows(0, 0);
    return 0;
}
