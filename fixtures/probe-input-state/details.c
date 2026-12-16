#include <windows.h>
#include <stdio.h>

#define WM_SYSTIMER 0x0118
typedef UINT (WINAPI *TimerFn)(HWND, UINT, UINT, TIMERPROC);
typedef BOOL (WINAPI *KillFn)(HWND, UINT);

static FILE *out;
static HWND root, a, b, c;
static HANDLE mutex;

static LRESULT CALLBACK proc(HWND window, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_PAINT) {
        ValidateRect(window, NULL);
        return 0;
    }
    return DefWindowProc(window, msg, wp, lp);
}

static DWORD WINAPI acquire(LPVOID unused)
{
    return WaitForSingleObject(mutex, INFINITE);
}

static void drain(void)
{
    MSG m;
    while (PeekMessage(&m, NULL, 0, 0, PM_REMOVE))
        DispatchMessage(&m);
    GetQueueStatus(QS_ALLINPUT);
}

static void focus_case(int destroy)
{
    MSG m;
    BOOL got;
    DWORD status;
    SetFocus(a);
    drain();
    keybd_event('A', 30, 0, 0);
    Sleep(100);
    SetFocus(b);
    if (destroy)
        DestroyWindow(a);
    SetFocus(c);
    status = GetQueueStatus(QS_KEY);
    got = PeekMessage(&m, NULL, WM_KEYDOWN, WM_KEYDOWN, PM_REMOVE);
    fprintf(out, "%s focus=%d queue=%08lx got=%d target=%c\n",
        destroy ? "destroy child" : "live child", GetFocus() == c,
        status, !!got, !got ? '?' : m.hwnd == a ? 'A' : m.hwnd == b ? 'B' :
        m.hwnd == c ? 'C' : 'X');
    keybd_event('A', 30, KEYEVENTF_KEYUP, 0);
    Sleep(80);
    drain();
}

static void timer_case(const char *name, UINT message, TimerFn set, KillFn kill)
{
    MSG m;
    UINT id;
    DWORD before, after, available, after_kill;
    BOOL got, again, killed;
    drain();
    id = set(root, 3, 300, NULL);
    Sleep(390);
    before = GetQueueStatus(QS_TIMER | QS_POSTMESSAGE);
    got = PeekMessage(&m, root, message, message, PM_NOREMOVE);
    after = GetQueueStatus(QS_TIMER | QS_POSTMESSAGE);
    available = MsgWaitForMultipleObjectsEx(0, NULL, 0, QS_TIMER,
        MWMO_INPUTAVAILABLE);
    killed = kill(root, id);
    after_kill = GetQueueStatus(QS_TIMER | QS_POSTMESSAGE);
    again = PeekMessage(&m, root, message, message, PM_REMOVE);
    fprintf(out, "%s setup=%d before=%08lx peek=%d after=%08lx available=%lu "
        "kill=%d after-kill=%08lx remove=%d\n",
        name, id != 0, before, !!got, after, available, !!killed, after_kill, !!again);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASS wc;
    TimerFn set_system;
    KillFn kill_system;
    HANDLE thread;
    DWORD tid, first, control;
    Sleep(16000);
    out = fopen("C:\\PROBE.TXT", "w");
    ZeroMemory(&wc, sizeof(wc));
    wc.hInstance = inst;
    wc.lpszClassName = "RepeatDetails";
    wc.lpfnWndProc = proc;
    RegisterClass(&wc);
    root = CreateWindow("RepeatDetails", "Root", WS_VISIBLE | WS_POPUP,
        0, 0, 500, 300, NULL, NULL, inst, NULL);
    a = CreateWindow("RepeatDetails", "A", WS_VISIBLE | WS_CHILD,
        0, 0, 100, 100, root, NULL, inst, NULL);
    b = CreateWindow("RepeatDetails", "B", WS_VISIBLE | WS_CHILD,
        110, 0, 100, 100, root, NULL, inst, NULL);
    c = CreateWindow("RepeatDetails", "C", WS_VISIBLE | WS_CHILD,
        220, 0, 100, 100, root, NULL, inst, NULL);
    SetForegroundWindow(root);
    SetCursorPos(450, 320);
    Sleep(240);
    drain();
    InvalidateRect(a, NULL, FALSE);
    first = GetQueueStatus(QS_PAINT);
    InvalidateRect(b, NULL, FALSE);
    fprintf(out, "new dirty window first=%08lx later=%08lx\n",
        first, GetQueueStatus(QS_PAINT));
    focus_case(0);
    focus_case(1);
    timer_case("window timer", WM_TIMER, SetTimer, KillTimer);
    set_system = (TimerFn)GetProcAddress(GetModuleHandle("USER32"), "SetSystemTimer");
    kill_system = (KillFn)GetProcAddress(GetModuleHandle("USER32"), "KillSystemTimer");
    if (set_system && kill_system)
        timer_case("system timer", WM_SYSTIMER, set_system, kill_system);
    else
        fprintf(out, "system timer exports unavailable\n");
    mutex = CreateMutex(NULL, FALSE, NULL);
    thread = CreateThread(NULL, 0, acquire, NULL, 0, &tid);
    WaitForSingleObject(thread, INFINITE);
    control = WaitForSingleObject(mutex, 0);
    fprintf(out, "abandoned standard wait=%lu\n", control);
    CloseHandle(thread);
    CloseHandle(mutex);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
