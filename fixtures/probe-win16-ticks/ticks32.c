/* ticks32.c: how GetTickCount and timeGetTime move for a Win32 program
 * on Windows 98. Records 40 changes in a row of GetTickCount, then of
 * timeGetTime, each with its step; then the same for GetTickCount after
 * timeBeginPeriod(1). Then runs the Win16 probe (TICKS.EXE w98), waits
 * for it, and copies its log (C:\PRB\T16.TXT) after its own. Log:
 * C:\PRB\TICKS.TXT, ending with "done".
 * Build: wcl386 -bt=nt -l=nt_win ticks32.c winmm.lib, then subsystem 4.0 */
#include <windows.h>
#include <mmsystem.h>
#include <stdio.h>

#define N 40

static FILE *out;

static void changes(const char *name, DWORD (WINAPI *clock)(void))
{
    DWORD prev = clock(), t, min = 0xFFFFFFFF;
    int i;
    for (i = 0; i < N;) {
        t = clock();
        if (t != prev) {
            fprintf(out, "%s %lu step=%lu\n", name, t, t - prev);
            if (t - prev < min) min = t - prev;
            prev = t;
            i++;
        }
    }
    fprintf(out, "%s min_step=%lu\n", name, min);
}

static DWORD WINAPI tick(void) { return GetTickCount(); }
static DWORD WINAPI mm(void) { return timeGetTime(); }

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    STARTUPINFO si;
    PROCESS_INFORMATION pi;
    FILE *in;
    char line[200];
    DWORD m0, t0;
    out = fopen("C:\\PRB\\TICKS.TXT", "w");
    fprintf(out, "win32 GetVersion=%08lX\n", GetVersion());
    changes("GetTickCount", tick);
    changes("timeGetTime", mm);
    m0 = timeGetTime(); t0 = GetTickCount();
    while (timeGetTime() - m0 < 2000) { }
    fprintf(out, "over timeGetTime %lu: GetTickCount %lu\n", timeGetTime() - m0, GetTickCount() - t0);
    timeBeginPeriod(1);
    changes("GetTickCount_period1", tick);
    changes("timeGetTime_period1", mm);
    timeEndPeriod(1);
    fflush(out);
    memset(&si, 0, sizeof si);
    si.cb = sizeof si;
    if (CreateProcess(NULL, "C:\\PRB\\TICKS.EXE w98", NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) {
        WaitForSingleObject(pi.hProcess, 60000);
        Sleep(500);
        fprintf(out, "win16:\n");
        in = fopen("C:\\PRB\\T16.TXT", "r");
        if (in) {
            while (fgets(line, sizeof line, in)) fputs(line, out);
            fclose(in);
        } else {
            fprintf(out, "no T16.TXT\n");
        }
    } else {
        fprintf(out, "CreateProcess failed %lu\n", GetLastError());
    }
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
