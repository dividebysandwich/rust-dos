/* TICKPRB: the steps in which Windows 98 SE's GetTickCount and
 * timeGetTime move on, with no timer period asked for, with the one
 * Hardcore 4x4 asks for (timeBeginPeriod(50) and a periodic
 * timeSetEvent of 50 ms, resolution 10), and with a period of 1 ms, for
 * #2809.
 *
 * Hardcore 4x4 takes a frame's length from GetTickCount / 5, times 0.3,
 * and one of its palette fades divides by that truncated to a whole
 * number, times 4. So a frame of 1 to 3 steps, which by GetTickCount
 * can be 1 to 19 ms long, divides by 0. Whether that can happen depends
 * on the steps GetTickCount takes.
 *
 * In each phase, the program reads both clocks in a loop for about two
 * seconds, and logs how many times each step (a change from one read to
 * the next) came, for steps of 1 to 199 ms, and the count of longer
 * ones.
 *
 * The log is this program's own path with its last three letters
 * changed to TXT. A run adds its lines to the end.
 *
 * Built with Open Watcom 2.0 beta (2026-10-01):
 *   wcl386 -q -bt=nt -l=nt_win -fe=TICKPRB.EXE tickprb.c winmm.lib
 */
#include <stdarg.h>
#include <windows.h>
#include <mmsystem.h>

static HANDLE log_file = INVALID_HANDLE_VALUE;
static char line[2048];
static volatile LONG events;

/* Writes `line` and a line end to the log, and flushes it. */
static void put(void)
{
    DWORD written;

    lstrcatA(line, "\r\n");
    WriteFile(log_file, line, lstrlenA(line), &written, NULL);
    FlushFileBuffers(log_file);
}

/* Formats a whole line and writes it. */
static void say(const char *format, ...)
{
    va_list args;

    va_start(args, format);
    wvsprintfA(line, format, args);
    va_end(args);
    put();
}

/* Opens the log beside the program. */
static int open_log(void)
{
    char path[MAX_PATH];
    DWORD n = GetModuleFileNameA(NULL, path, MAX_PATH);

    if (n < 4 || n >= MAX_PATH)
        return 0;
    lstrcpyA(path + n - 3, "TXT");
    log_file = CreateFileA(path, GENERIC_WRITE, FILE_SHARE_READ, NULL,
                           OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (log_file == INVALID_HANDLE_VALUE)
        return 0;
    SetFilePointer(log_file, 0, NULL, FILE_END);
    return 1;
}

/* The game's timer callback does its work; this one only counts. */
static void CALLBACK on_event(UINT id, UINT msg, DWORD user, DWORD a,
                              DWORD b)
{
    (void)id;
    (void)msg;
    (void)user;
    (void)a;
    (void)b;
    InterlockedIncrement((LPLONG)&events);
}

/* Logs the steps of one clock in `counts`. */
static void log_steps(const char *phase, const char *clock,
                      const DWORD *counts, DWORD reads)
{
    DWORD k;

    wsprintfA(line, "%s %s: reads %lu steps", phase, clock, reads);
    for (k = 1; k < 201; k++)
        if (counts[k])
            wsprintfA(line + lstrlenA(line), " %lu:%lu", k, counts[k]);
    put();
}

/* Reads both clocks for about two seconds by GetTickCount. */
static void measure(const char *phase)
{
    static DWORD ticks[201], times[201];
    DWORD start, last_tick, last_time, now, t, d, reads = 0;

    ZeroMemory(ticks, sizeof ticks);
    ZeroMemory(times, sizeof times);
    start = last_tick = GetTickCount();
    last_time = timeGetTime();
    do {
        now = GetTickCount();
        t = timeGetTime();
        reads++;
        d = now - last_tick;
        if (d)
            ticks[d < 200 ? d : 200]++;
        d = t - last_time;
        if (d)
            times[d < 200 ? d : 200]++;
        last_tick = now;
        last_time = t;
    } while (now - start < 2000);
    log_steps(phase, "GetTickCount", ticks, reads);
    log_steps(phase, "timeGetTime", times, reads);
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR command,
                   int show)
{
    OSVERSIONINFOA version;
    MMRESULT r;
    UINT id;

    (void)instance;
    (void)previous;
    (void)command;
    (void)show;
    if (!open_log())
        return 1;
    version.dwOSVersionInfoSize = sizeof version;
    GetVersionExA(&version);
    say("== start: Windows %lu.%lu build %lu platform %lu",
        version.dwMajorVersion, version.dwMinorVersion,
        version.dwBuildNumber & 0xFFFF, version.dwPlatformId);
    say("(steps are ms:count; 200 counts the steps of 200 ms and more)");
    measure("1 none");

    r = timeBeginPeriod(50);
    id = timeSetEvent(50, 10, on_event, 0, TIME_PERIODIC);
    say("2: timeBeginPeriod(50) %u, timeSetEvent %08lX", r, (DWORD)id);
    measure("2 game");
    say("2: events %ld", events);
    if (id)
        timeKillEvent(id);
    timeEndPeriod(50);

    r = timeBeginPeriod(1);
    say("3: timeBeginPeriod(1) %u", r);
    measure("3 period 1");
    timeEndPeriod(1);

    measure("4 none again");
    say("== done");
    CloseHandle(log_file);
    return 0;
}
