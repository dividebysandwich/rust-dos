/* Time sources' steps on Windows 98 SE (pull request 2734). For each of
 * GetSystemTimeAsFileTime, GetSystemTime, GetLocalTime, GetTickCount
 * and timeGetTime, spins for a second and records the steps it takes,
 * first without and then with timeBeginPeriod(1). Writes TRES3.TXT
 * beside the program. Built with i686-w64-mingw32-gcc -O1 -o TRES3.EXE
 * win98-time-steps.c -lwinmm -static-libgcc.
 *
 * Run on Windows 98 SE booted in rust-dos (svga_voodoo3, pentium_iii),
 * the steps in 100 ns:
 *
 *   without timeBeginPeriod, and the same with timeBeginPeriod(1):
 *     GetSystemTimeAsFileTime  500000 600000 500000 600000 ...
 *     GetSystemTime            600000 500000 600000 500000 ...
 *     GetLocalTime             500000 600000 500000 600000 ...
 *     timeGetTime              10000 10000 10000 ...
 *   GetTickCount               50000 50000 ... without timeBeginPeriod,
 *                              10000 10000 ... with it
 *
 * The system time steps at the BIOS timer's ticks (54.9 ms), in whole
 * hundredths of a second. GetTickCount steps by 5 ms until a program
 * asks for a period of 1 ms.
 */
#include <windows.h>
#include <mmsystem.h>
#include <stdio.h>
#include <string.h>

#define N 24

static ULONGLONG ft_now(void)
{
    FILETIME ft;
    GetSystemTimeAsFileTime(&ft);
    return ((ULONGLONG)ft.dwHighDateTime << 32) | ft.dwLowDateTime;
}

/* SYSTEMTIME as milliseconds of the day. */
static ULONGLONG st_ms(const SYSTEMTIME *st)
{
    return ((st->wHour * 60 + st->wMinute) * 60 + st->wSecond) * 1000ULL + st->wMilliseconds;
}

static ULONGLONG sys_now(void)
{
    SYSTEMTIME st;
    GetSystemTime(&st);
    return st_ms(&st) * 10000;
}

static ULONGLONG local_now(void)
{
    SYSTEMTIME st;
    GetLocalTime(&st);
    return st_ms(&st) * 10000;
}

static ULONGLONG tick_now(void) { return GetTickCount() * 10000ULL; }
static ULONGLONG mm_now(void) { return timeGetTime() * 10000ULL; }

/* The steps of `f` (in 100 ns) over a second, and its last value. */
static void steps(FILE *o, const char *name, ULONGLONG (*f)(void))
{
    ULONGLONG v0 = f(), v, s[N];
    DWORD start = GetTickCount();
    int n = 0, i;
    while (GetTickCount() - start < 1000) {
        v = f();
        if (v != v0 && n < N)
            s[n++] = v - v0;
        v0 = v;
    }
    fprintf(o, "%s: last %lu, steps (100 ns):", name, (unsigned long)(v0 % 10000000));
    for (i = 0; i < n; i++)
        fprintf(o, " %lu", (unsigned long)s[i]);
    fprintf(o, "\n");
}

static void measure(FILE *o)
{
    steps(o, "GetSystemTimeAsFileTime", ft_now);
    steps(o, "GetSystemTime", sys_now);
    steps(o, "GetLocalTime", local_now);
    steps(o, "GetTickCount", tick_now);
    steps(o, "timeGetTime", mm_now);
}

int main(void)
{
    char path[MAX_PATH], *slash;
    FILE *o;
    GetModuleFileNameA(0, path, sizeof path);
    slash = strrchr(path, '\\');
    strcpy(slash ? slash + 1 : path, "TRES3.TXT");
    o = fopen(path, "w");
    fprintf(o, "== without timeBeginPeriod\n");
    measure(o);
    timeBeginPeriod(1);
    fprintf(o, "== with timeBeginPeriod(1)\n");
    measure(o);
    timeEndPeriod(1);
    fclose(o);
    return 0;
}
