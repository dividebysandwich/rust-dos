/* NFLRUN16.EXE (Win16), started from WIN.INI's run= line: waits 20 s
   for Windows to settle, logs "ready" and "done" to C:\NFLRUN.LOG,
   which tells capture.py to start grabbing 86Box's window, waits 15 s
   more (SMARTDrive holds writes for up to 5 s, and capture.py reads the
   log from the disk image), then starts C:\NFL\NFL.EXE with C:\NFL as
   the current folder, logs WinExec's result and ends. It ends before
   the game draws anything, so it takes no processor time from it. */
#include <windows.h>
#include <direct.h>
#include <dos.h>

static void put(const char *s)
{
    HFILE f = _lopen("C:\\NFLRUN.LOG", OF_WRITE);
    if (f == HFILE_ERROR)
        f = _lcreat("C:\\NFLRUN.LOG", 0);
    if (f == HFILE_ERROR)
        return;
    _llseek(f, 0, 2);
    _lwrite(f, s, lstrlen(s));
    _lclose(f);
}

static void idle(DWORD ms)
{
    DWORD start = GetTickCount();
    MSG msg;
    while (GetTickCount() - start < ms) {
        while (PeekMessage(&msg, 0, 0, 0, PM_REMOVE))
            DispatchMessage(&msg);
        Yield();
    }
}

int PASCAL WinMain(HINSTANCE i, HINSTANCE p, LPSTR c, int s)
{
    char line[128];
    unsigned drives;
    UINT e;
    (void)i; (void)p; (void)c; (void)s;
    idle(20000);
    wsprintf(line, "ready tick=%lu\r\ndone\r\n", GetTickCount());
    put(line);
    idle(15000);
    _dos_setdrive(3, &drives);
    chdir("C:\\NFL");
    e = WinExec("C:\\NFL\\NFL.EXE", SW_SHOWNORMAL);
    wsprintf(line, "winexec=%u tick=%lu\r\n", e, GetTickCount());
    put(line);
    return 0;
}
