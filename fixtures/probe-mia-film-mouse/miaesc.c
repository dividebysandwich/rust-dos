/* MIAESC.EXE: M.I.A.: Missing in Action on its own: skips its four films
   with Esc, opens the folder, clicks Mission Briefing, presses Esc a while
   later, and then skips the film that follows. It does so for a wait of
   200 to 600 ms, three times each, starting the game anew as its debugger,
   and logs each exception that isn't a breakpoint to C:\MIAESC.LOG.
   MIAESC.EXE [FROM TO STEP TIMES] */
#include <windows.h>
#include <stdio.h>
#include <string.h>

static FILE *out;
static volatile int wait_ms;
static volatile DWORD live;

static void line(const char *s)
{
    fprintf(out, "%s\n", s);
    fflush(out);
}

static void esc(void)
{
    keybd_event(VK_ESCAPE, 1, 0, 0);
    Sleep(80);
    keybd_event(VK_ESCAPE, 1, KEYEVENTF_KEYUP, 0);
}

static void click(int x, int y)
{
    SetCursorPos(x, y);
    mouse_event(MOUSEEVENTF_MOVE, 1, 0, 0, 0);
    Sleep(300);
    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    Sleep(80);
    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
}

/* The game's own end or crash makes `live` another number. */
static int pass(DWORD me, int ms)
{
    int i;
    for (i = 0; i < ms; i += 100) {
        if (live != me)
            return 0;
        Sleep(100);
    }
    return 1;
}

static DWORD WINAPI keys(void *arg)
{
    DWORD me = (DWORD)arg;
    int i;
    for (i = 0; i < 4; ++i) {
        if (!pass(me, i ? 8000 : 14000))
            return 0;
        esc();
    }
    if (!pass(me, 9000))
        return 0;
    click(490, 315);
    if (!pass(me, 6000))
        return 0;
    click(486, 430);
    Sleep(wait_ms);
    esc();
    if (!pass(me, 6000))
        return 0;
    click(607, 434);
    if (!pass(me, 15000))
        return 0;
    esc();
    return 0;
}

static void run(DWORD n)
{
    STARTUPINFO si;
    PROCESS_INFORMATION pi;
    DEBUG_EVENT e;
    DWORD id, how, t = GetTickCount();
    char b[200], args[] = "C:\\MIA\\miarel.exe -avhpd";
    int crashed = 0, ended = 0;
    memset(&si, 0, sizeof si);
    si.cb = sizeof si;
    if (!CreateProcess("C:\\MIA\\miarel.exe", args, 0, 0, 0, DEBUG_ONLY_THIS_PROCESS, 0,
                       "C:\\MIA", &si, &pi)) {
        sprintf(b, "  CreateProcess: error %lu", GetLastError());
        line(b);
        return;
    }
    live = n;
    CloseHandle(CreateThread(0, 0, keys, (void *)n, 0, &id));
    while (GetTickCount() - t < 100000 && !crashed && !ended) {
        if (!WaitForDebugEvent(&e, 500))
            continue;
        how = DBG_CONTINUE;
        if (e.dwDebugEventCode == EXCEPTION_DEBUG_EVENT) {
            EXCEPTION_RECORD *r = &e.u.Exception.ExceptionRecord;
            if (r->ExceptionCode != EXCEPTION_BREAKPOINT) {
                how = DBG_EXCEPTION_NOT_HANDLED;
                sprintf(b, "  %lu s: %s chance exception %08lX at %08lX, address %08lX",
                        (GetTickCount() - t) / 1000,
                        e.u.Exception.dwFirstChance ? "first" : "second", r->ExceptionCode,
                        (DWORD)r->ExceptionAddress,
                        r->NumberParameters > 1 ? r->ExceptionInformation[1] : 0);
                line(b);
                crashed = !e.u.Exception.dwFirstChance;
            }
        } else if (e.dwDebugEventCode == EXIT_PROCESS_DEBUG_EVENT) {
            sprintf(b, "  %lu s: ended with %08lX", (GetTickCount() - t) / 1000,
                    e.u.ExitProcess.dwExitCode);
            line(b);
            ended = 1;
        }
        if (crashed)
            TerminateProcess(pi.hProcess, 0);
        ContinueDebugEvent(e.dwProcessId, e.dwThreadId, how);
    }
    live = 0;
    if (!crashed && !ended)
        line("  still running after 100 s");
    if (!ended) {
        TerminateProcess(pi.hProcess, 0);
        t = GetTickCount();
        while (GetTickCount() - t < 5000)
            if (WaitForDebugEvent(&e, 500)) {
                id = e.dwDebugEventCode;
                ContinueDebugEvent(e.dwProcessId, e.dwThreadId, DBG_CONTINUE);
                if (id == EXIT_PROCESS_DEBUG_EVENT)
                    break;
            }
    }
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
    ChangeDisplaySettings(0, 0);
    Sleep(3000);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    int from = 200, to = 600, step = 50, times = 3, i;
    DWORD n = 0;
    char b[80];
    sscanf(cmd, "%d %d %d %d", &from, &to, &step, &times);
    out = fopen("C:\\MIAESC.LOG", "w");
    /* Files whose names tools/guest_probe.py can't give them. */
    MoveFile("C:\\MIA\\LONG1", "C:\\MIA\\MIA_Missile.FRC");
    MoveFile("C:\\MIA\\GUI\\Gfx\\Static\\LONG2", "C:\\MIA\\GUI\\Gfx\\Static\\Slip_hi10.sur");
    MoveFile("C:\\MIA\\Skies\\LONG3", "C:\\MIA\\Skies\\sunhigh_s.SUR");
    WinExec("regedit /s C:\\MIA.REG", SW_SHOW);
    /* Windows 98's Welcome window would take the game's place. */
    for (i = 0; i < 60; ++i) {
        HWND w = FindWindow(0, "Welcome to Windows 98");
        if (w)
            PostMessage(w, WM_CLOSE, 0, 0);
        Sleep(1000);
    }
    while (times-- > 0)
        for (wait_ms = from; wait_ms <= to; wait_ms += step) {
            sprintf(b, "Esc %d ms after the click", wait_ms);
            line(b);
            run(++n);
        }
    line("done");
    fclose(out);
    return 0;
}
