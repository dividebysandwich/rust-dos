#include <windows.h>
#include <stdio.h>

enum { KEY, POST, EVENT_FIRST, KEY_FIRST, KEY_AND_EVENT };
static HWND window;
static HANDLE event;
static FILE *out;
static void checkpoint(const char *label)
{
    fprintf(out, "start %s\n", label);
    fclose(out);
    out = fopen("C:\\PROBE.TXT", "a");
    setvbuf(out, NULL, _IONBF, 0);
}

static DWORD entered;
static volatile DWORD arrival;

static void drain(void)
{
    MSG m;
    while (PeekMessage(&m, NULL, 0, 0, PM_REMOVE))
        DispatchMessage(&m);
    GetQueueStatus(QS_ALLINPUT);
}

static DWORD WINAPI producer(LPVOID arg)
{
    int kind = (int)arg;
    Sleep(200);
    arrival = GetTickCount();
    if (kind == EVENT_FIRST) {
        SetEvent(event);
        Sleep(180);
    }
    if (kind == POST)
        PostMessage(window, WM_APP, 0, 0);
    else
        keybd_event('B', 48, 0, 0);
    if (kind == KEY_FIRST)
        Sleep(180);
    if (kind == KEY_FIRST || kind == KEY_AND_EVENT)
        SetEvent(event);
    return 0;
}

static void reset(void)
{
    keybd_event('A', 30, KEYEVENTF_KEYUP, 0);
    keybd_event('B', 48, KEYEVENTF_KEYUP, 0);
    Sleep(80);
    drain();
    ResetEvent(event);
}

static void wait_message_case(const char *name, int kind, int blocked)
{
    MSG m;
    DWORD result, status, old_key, new_key = 0, post;
    HANDLE worker = NULL;
    UINT fallback;
    DWORD error = 0, id;
    DWORD elapsed;
    checkpoint(name);
    reset();
    keybd_event('A', 30, 0, 0);
    Sleep(80);
    GetInputState();
    if (blocked) {
        worker = CreateThread(NULL, 65536, producer, (LPVOID)kind, 0, &id);
        if (!worker)
            error = GetLastError();
    }
    else if (kind == KEY) {
        keybd_event('B', 48, 0, 0);
        Sleep(80);
    } else {
        PostMessage(window, WM_APP, 0, 0);
    }
    fallback = blocked ? SetTimer(NULL, 0, 750, NULL) : 0;
    entered = GetTickCount();
    result = WaitMessage();
    elapsed = GetTickCount() - entered;
    fprintf(out, "%s ok=%d worker=%d error=%lu after-entry=%d before-fallback=%d ",
        name, !!result, !!worker, error, blocked && arrival - entered >= 100 &&
        arrival - entered <= elapsed, !blocked || elapsed < 600);
    if (fallback)
        KillTimer(NULL, fallback);
    status = GetQueueStatus(QS_KEY | QS_POSTMESSAGE);
    old_key = PeekMessage(&m, NULL, WM_KEYDOWN, WM_KEYDOWN, PM_REMOVE)
        ? m.wParam : 0;
    new_key = PeekMessage(&m, NULL, WM_KEYDOWN, WM_KEYDOWN, PM_REMOVE)
        ? m.wParam : 0;
    post = PeekMessage(&m, NULL, WM_APP, WM_APP, PM_REMOVE);
    fprintf(out, "status=%08lx keys=%lu,%lu post=%d\n",
        status, old_key, new_key, !!post);
    if (worker) {
        WaitForSingleObject(worker, INFINITE);
        CloseHandle(worker);
    }
}

static void object_case(const char *name, int kind, DWORD flags, int legacy)
{
    HANDLE worker;
    DWORD result, status, state, id;
    checkpoint(name);
    reset();
    if (kind < 0) {
        if (kind == -1)
            keybd_event('B', 48, 0, 0);
        Sleep(80);
        SetEvent(event);
        worker = NULL;
    } else {
        worker = CreateThread(NULL, 65536, producer, (LPVOID)kind, 0, &id);
    }
    entered = GetTickCount();
    if (legacy)
        result = MsgWaitForMultipleObjects(1, &event, !!flags,
            worker ? 900 : 0, QS_KEY);
    else
        result = MsgWaitForMultipleObjectsEx(1, &event,
            worker ? 900 : 0, QS_KEY, flags);
    state = WaitForSingleObject(event, 0);
    status = GetQueueStatus(QS_KEY);
    fprintf(out, "%s result=%lu event=%lu key=%08lx before-second=%d\n",
        name, result, state, status, worker && GetTickCount() - entered < 330);
    if (worker) {
        WaitForSingleObject(worker, INFINITE);
        CloseHandle(worker);
    }
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    Sleep(16000);
    out = fopen("C:\\PROBE.TXT", "w");
    setvbuf(out, NULL, _IONBF, 0);
    checkpoint("window");
    window = CreateWindow("STATIC", "Input", WS_VISIBLE | WS_POPUP,
        0, 0, 500, 400, NULL, NULL, inst, NULL);
    SetForegroundWindow(window);
    SetFocus(window);
    SetCapture(window);
    event = CreateEvent(NULL, FALSE, FALSE, NULL);
    wait_message_case("ready key", KEY, 0);
    wait_message_case("ready post", POST, 0);
    wait_message_case("blocked key", KEY, 1);
    wait_message_case("blocked post", POST, 1);
    {
        UINT timer;
        MSG m;
        BOOL result;
        DWORD status;
        checkpoint("timer");
        reset();
        keybd_event('A', 30, 0, 0);
        Sleep(80);
        GetInputState();
        entered = GetTickCount();
        timer = SetTimer(NULL, 0, 300, NULL);
        result = WaitMessage();
        status = GetQueueStatus(QS_KEY | QS_TIMER);
        fprintf(out, "blocked timer ok=%d delayed=%d status=%08lx",
            !!result, GetTickCount() - entered >= 200, status);
        fprintf(out, " again=%08lx", GetQueueStatus(QS_KEY | QS_TIMER));
        fprintf(out, " timer=%d", !!PeekMessage(&m, NULL, WM_TIMER, WM_TIMER,
            PM_REMOVE));
        fprintf(out, " old key=%d\n", !!PeekMessage(&m, NULL, WM_KEYDOWN,
            WM_KEYDOWN, PM_REMOVE));
        KillTimer(NULL, timer);
    }
    object_case("ready any", -1, 0, 0);
    object_case("ready any only event", -2, 0, 0);
    object_case("ready all only event", -2, MWMO_WAITALL, 0);
    object_case("any event then key", EVENT_FIRST, 0, 0);
    object_case("any key then event", KEY_FIRST, 0, 0);
    object_case("any key and event", KEY_AND_EVENT, 0, 0);
    object_case("ready all", -1, MWMO_WAITALL, 0);
    object_case("all event then key", EVENT_FIRST, MWMO_WAITALL, 0);
    object_case("all key then event", KEY_FIRST, MWMO_WAITALL, 0);
    object_case("all+available event then key", EVENT_FIRST,
        MWMO_WAITALL | MWMO_INPUTAVAILABLE, 0);
    object_case("all+available key then event", KEY_FIRST,
        MWMO_WAITALL | MWMO_INPUTAVAILABLE, 0);
    object_case("all+available key and event", KEY_AND_EVENT,
        MWMO_WAITALL | MWMO_INPUTAVAILABLE, 0);
    object_case("legacy all event then key", EVENT_FIRST, 1, 1);
    object_case("legacy all key then event", KEY_FIRST, 1, 1);
    CloseHandle(event);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
