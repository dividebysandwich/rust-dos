/* msgtime.c: the times Windows 3.1 gives a Win16 program's messages.
 * 1. 20 times: GetTickCount, PostAppMessage to its own task, then
 *    GetMessage: the message's time and GetMessageTime against
 *    GetTickCount before the post and after GetMessage, with timeGetTime.
 * 2. A timer of 10 ms with a callback, 20 calls: the time DispatchMessage
 *    gives the callback, the WM_TIMER's msg.time, GetTickCount in the
 *    callback.
 * 3. TOOLHELP's TimerCount: 40 changes in a row with their steps.
 * The results go to C:\MSGTIME.TXT, then Windows exits ("stay": it
 * stays).
 * Build: wcl -bt=windows -l=windows -zW msgtime.c mmsystem.lib toolhelp.lib */
#include <windows.h>
#include <mmsystem.h>
#include <toolhelp.h>

#define N 20

static char line[160];
static HFILE out;
static int calls;
static DWORD msgtime;

static void put(const char *s) { _lwrite(out, s, lstrlen(s)); }

void CALLBACK _export timer(HWND hwnd, UINT msg, UINT id, DWORD time)
{
    DWORD tick = GetTickCount();
    wsprintf(line, "timer dwTime=%lu msg.time=%lu GetMessageTime=%lu GetTickCount=%lu mm=%lu\r\n",
             time, msgtime, (DWORD)GetMessageTime(), tick, timeGetTime());
    put(line);
    calls++;
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    OFSTRUCT of;
    MSG msg;
    TIMERINFO ti;
    DWORD before, after, prevc;
    int i;
    UINT id;
    FARPROC proc;
    out = OpenFile("C:\\MSGTIME.TXT", &of, OF_CREATE | OF_WRITE);
    for (i = 0; i < N; i++) {
        before = GetTickCount();
        PostAppMessage(GetCurrentTask(), WM_USER, 0, 0);
        GetMessage(&msg, NULL, 0, 0);
        after = GetTickCount();
        wsprintf(line, "posted before=%lu msg.time=%lu GetMessageTime=%lu after=%lu mm=%lu\r\n",
                 before, msg.time, (DWORD)GetMessageTime(), after, timeGetTime());
        put(line);
        /* wait a few ms so the posts fall at different points of a tick */
        before = timeGetTime();
        while (timeGetTime() - before < 13) { }
    }
    proc = MakeProcInstance((FARPROC)timer, inst);
    id = SetTimer(NULL, 0, 10, (TIMERPROC)proc);
    while (calls < N && GetMessage(&msg, NULL, 0, 0)) {
        msgtime = msg.time;
        DispatchMessage(&msg);
    }
    KillTimer(NULL, id);
    ti.dwSize = sizeof ti;
    TimerCount(&ti);
    prevc = ti.dwmsSinceStart;
    for (i = 0; i < 40;) {
        TimerCount(&ti);
        if (ti.dwmsSinceStart != prevc) {
            wsprintf(line, "TimerCount %lu step=%lu vm=%lu tick=%lu\r\n", ti.dwmsSinceStart,
                     ti.dwmsSinceStart - prevc, ti.dwmsThisVM, GetTickCount());
            put(line);
            prevc = ti.dwmsSinceStart;
            i++;
        }
    }
    put("done\r\n");
    _lclose(out);
    if (lstrcmpi(cmd, "stay") != 0) ExitWindows(0, 0);
    return 0;
}
