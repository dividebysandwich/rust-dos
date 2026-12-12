/* What Windows' clocks read when the first program after boot starts.
   Run from WIN.INI's run= line, it logs GetTickCount, timeGetTime,
   timeGetSystemTime, QueryPerformanceCounter (in milliseconds), and the
   time of a message it posts to itself with GetMessageTime, to the file
   given as its argument (C:\UPTIME.TXT by default). */
#include <windows.h>
#include <mmsystem.h>
#include <stdio.h>

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    const char *name = (cmd && *cmd) ? cmd : "C:\\UPTIME.TXT";
    FILE *log = fopen(name, "w");
    DWORD tick = GetTickCount();
    DWORD mm = timeGetTime();
    MMTIME sys;
    LARGE_INTEGER count, rate;
    MSG msg;
    OSVERSIONINFO version;

    if (!log)
        return 1;
    sys.wType = TIME_MS;
    timeGetSystemTime(&sys, sizeof sys);
    version.dwOSVersionInfoSize = sizeof version;
    GetVersionEx(&version);
    fprintf(log, "Windows %lu.%02lu build %lu platform %lu\n",
            version.dwMajorVersion, version.dwMinorVersion,
            version.dwBuildNumber & 0xFFFF, version.dwPlatformId);
    fprintf(log, "GetTickCount %lu\n", tick);
    fprintf(log, "timeGetTime %lu\n", mm);
    fprintf(log, "timeGetSystemTime %lu (type %u)\n", sys.u.ms, sys.wType);
    if (QueryPerformanceFrequency(&rate) && QueryPerformanceCounter(&count))
        fprintf(log, "QueryPerformanceCounter %lu ms (rate %lu)\n",
                (DWORD)(count.QuadPart * 1000 / rate.QuadPart),
                (DWORD)rate.QuadPart);
    /* A thread has no message queue until it calls a USER function
       that makes one, and PostThreadMessage fails without it. */
    PeekMessage(&msg, NULL, 0, 0, PM_NOREMOVE);
    PostThreadMessage(GetCurrentThreadId(), WM_USER, 0, 0);
    if (PeekMessage(&msg, NULL, WM_USER, WM_USER, PM_REMOVE))
        fprintf(log, "posted message time %lu, GetMessageTime %lu, GetTickCount %lu\n",
                msg.time, (DWORD)GetMessageTime(), GetTickCount());
    else
        fprintf(log, "posted message not received\n");
    fprintf(log, "done\n");
    fclose(log);
    return 0;
}
