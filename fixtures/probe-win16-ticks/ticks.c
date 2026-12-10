/* ticks.c: how GetTickCount and GetCurrentTime move on Windows 3.1.
 * Records 40 changes of GetTickCount in a row: each new value, the step
 * from the one before, and timeGetTime (1 ms) when it was seen; then
 * the same for GetCurrentTime and SYSTEM.DRV's GetSystemMSecCount
 * (ordinal 6), and over 2 s of timeGetTime how far each
 * moved. The results go to C:\TICKS.TXT, then Windows exits; with the
 * command line "w98", to C:\PRB\T16.TXT, and Windows stays.
 * Build: wcl -bt=windows -l=windows -zW ticks.c mmsystem.lib */
#include <windows.h>
#include <mmsystem.h>

#define N 40

static char line[120];
static HFILE out;

static void put(const char *s) { _lwrite(out, s, lstrlen(s)); }

typedef DWORD (FAR PASCAL *CLOCK)(void);

static void changes(const char *name, CLOCK clock)
{
    DWORD prev = clock(), t;
    int i;
    for (i = 0; i < N;) {
        t = clock();
        if (t != prev) {
            wsprintf(line, "%s %lu step=%lu mm=%lu\r\n", (LPSTR)name, t, t - prev, timeGetTime());
            put(line);
            prev = t;
            i++;
        }
    }
}

static DWORD FAR PASCAL tick(void) { return GetTickCount(); }
static DWORD FAR PASCAL current(void) { return GetCurrentTime(); }
static CLOCK msec_count;
static DWORD FAR PASCAL msec(void) { return msec_count(); }

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    OFSTRUCT of;
    DWORD m0, t0, c0;
    out = OpenFile(lstrcmpi(cmd, "w98") == 0 ? "C:\\PRB\\T16.TXT" : "C:\\TICKS.TXT", &of, OF_CREATE | OF_WRITE);
    changes("GetTickCount", tick);
    changes("GetCurrentTime", current);
    msec_count = (CLOCK)GetProcAddress(GetModuleHandle("SYSTEM"), MAKEINTRESOURCE(6));
    if (msec_count) changes("GetSystemMSecCount", msec);
    else put("no SYSTEM.6\r\n");
    m0 = timeGetTime(); t0 = GetTickCount(); c0 = GetCurrentTime();
    while (timeGetTime() - m0 < 2000) { }
    wsprintf(line, "over timeGetTime %lu: GetTickCount %lu GetCurrentTime %lu\r\n",
             timeGetTime() - m0, GetTickCount() - t0, GetCurrentTime() - c0);
    put(line);
    put("done\r\n");
    _lclose(out);
    if (lstrcmpi(cmd, "stay") != 0 && lstrcmpi(cmd, "w98") != 0) ExitWindows(0, 0);
    return 0;
}
