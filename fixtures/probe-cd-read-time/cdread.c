/* CDREAD.EXE: how long a Win32 program's reads from a CD take (#1389).
   Times ReadFile with QueryPerformanceCounter, in microseconds, and with
   timeGetTime, in ms, on the disc of make_disc.py. Finds the CD drive
   itself and writes C:\PRB\CDREAD.TXT. Built without the C runtime. */
#include <windows.h>
#include <mmsystem.h>

static HANDLE out;
static char root[] = "?:\\";
static char buf[1024 * 1024];
static LARGE_INTEGER freq;

static void put(const char *fmt, ...)
{
    char line[512];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(out, line, n, &w, 0);
}

static DWORD micro(LARGE_INTEGER a, LARGE_INTEGER b)
{
    /* No 64-bit division without the C runtime. */
    return (DWORD)MulDiv((int)(b.LowPart - a.LowPart), 1000000, (int)freq.LowPart);
}

static HANDLE open(const char *name)
{
    char path[64];
    HANDLE h;
    wsprintfA(path, "%s%s", root, name);
    h = CreateFileA(path, GENERIC_READ, FILE_SHARE_READ, 0, OPEN_EXISTING, 0, 0);
    if (h == INVALID_HANDLE_VALUE) put("can't open %s: %lu\r\n", path, GetLastError());
    return h;
}

static DWORD us, ms, first;

/* Reads n bytes at `at`, or on from the last read if it is -1. */
static void timed(HANDLE h, LONG at, DWORD n)
{
    LARGE_INTEGER a, b;
    DWORD got = 0, t;
    if (at >= 0) SetFilePointer(h, at, 0, FILE_BEGIN);
    t = timeGetTime();
    QueryPerformanceCounter(&a);
    ReadFile(h, buf, n, &got, 0);
    QueryPerformanceCounter(&b);
    ms = timeGetTime() - t;
    us = micro(a, b);
    first = *(DWORD *)buf;
    if (got != n) put("short read: %lu of %lu\r\n", got, n);
}

static void show(const char *what)
{
    put("%s: %lu us, timeGetTime %lu ms, sector %lu\r\n", what, us, ms, first);
}

static volatile LONG spins, stop;

static DWORD WINAPI spinner(LPVOID unused)
{
    while (!stop) spins++;
    return 0;
}

void start(void)
{
    HANDLE a, b, c, d, e, s[3], th;
    DWORD id, i, n, total, longest, slow, t;
    LONG before;
    static const char *names[3] = {"S1.BIN", "S2.BIN", "S3.BIN"};

    out = CreateFileA("C:\\PRB\\CDREAD.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    QueryPerformanceFrequency(&freq);
    put("GetVersion %08lX, counter %lu Hz\r\n", GetVersion(), freq.LowPart);
    for (root[0] = 'C'; root[0] <= 'Z'; root[0]++)
        if (GetDriveTypeA(root) == DRIVE_CDROM) break;
    put("CD drive %s\r\n", root);
    timeBeginPeriod(1);
    Sleep(3000);

    a = open("A.BIN"); b = open("B.BIN"); c = open("C.BIN");
    d = open("D.BIN"); e = open("E.BIN");
    for (i = 0; i < 3; i++) s[i] = open(names[i]);

    timed(a, 0, 4096); show("A at 0, first read, 4 KB");
    for (i = 0; i < 8; i++) { timed(a, -1, 4096); show("A, reads on, 4 KB"); }
    timed(a, 0, 4096); show("A at 0 again");
    timed(b, 0, 4096); show("B at 0, first read");
    timed(a, 0, 4096); show("A at 0, after B");
    timed(b, 0, 4096); show("B at 0, after A");
    timed(a, 1048576, 4096); show("A at 1 MB, new");
    timed(b, 1048576, 4096); show("B at 1 MB, new");
    timed(a, 1048576, 4096); show("A at 1 MB again, after B");
    timed(b, 1048576, 4096); show("B at 1 MB again, after A");

    for (i = 0; i < 3; i++) { timed(s[i], 0, 10240); show(names[i]); }
    for (i = 0; i < 3; i++) { timed(s[i], 0, 10240); show("the same again"); }

    timed(d, 0, 2048); show("D at 0, 2 KB");
    timed(d, 0, 25600); show("D at 0, 25600 bytes");

    total = longest = slow = 0;
    t = timeGetTime();
    SetFilePointer(c, 0, 0, FILE_BEGIN);
    for (n = 0; n < 512; n++) {
        timed(c, -1, 2048);
        total += us;
        if (us > longest) longest = us;
        if (us >= 1000) slow++;
    }
    put("C, 512 reads of 2 KB one after the other: %lu us, longest %lu, %lu of 1 ms or more, timeGetTime %lu ms\r\n",
        total, longest, slow, timeGetTime() - t);
    timed(a, 0, 4096); show("A at 0, after 1 MB of C");
    total = 0;
    SetFilePointer(c, 0, 0, FILE_BEGIN);
    for (n = 0; n < 512; n++) { timed(c, -1, 2048); total += us; }
    put("C, the 512 reads again: %lu us\r\n", total);

    th = CreateThread(0, 0, spinner, 0, 0, &id);
    Sleep(200);
    before = spins; t = timeGetTime();
    Sleep(1000);
    t = timeGetTime() - t; n = spins - before;
    put("a second thread counts %lu in %lu ms while this one sleeps\r\n", n, t);
    before = spins;
    timed(e, 0, 1048576);
    n = spins - before;
    put("and %lu in the %lu ms of a 1 MB read\r\n", n, ms);
    before = spins;
    timed(e, 4194304, 2048);
    n = spins - before;
    put("and %lu in the %lu us of a 2 KB read elsewhere\r\n", n, us);
    stop = 1;
    WaitForSingleObject(th, 2000);
    timeEndPeriod(1);
    put("done\r\n");
    CloseHandle(out);
    ExitProcess(0);
}
