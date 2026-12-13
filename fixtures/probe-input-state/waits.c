#include <windows.h>
#include <stdio.h>

enum { KEY, POST, EVENT_FIRST, KEY_FIRST, KEY_AND_EVENT };
static HWND window;
static HANDLE event;
static HANDLE main_thread;
static FILE *out;
static volatile DWORD apc_calls, apc_argument;
static void checkpoint(const char *label)
{
    fprintf(out, "start %s\n", label);
    fclose(out);
    out = fopen("C:\\PROBE.TXT", "a");
    setvbuf(out, NULL, _IONBF, 0);
}

static DWORD entered;
static volatile DWORD arrival;

static void CALLBACK apc_proc(ULONG_PTR argument)
{
    apc_calls++;
    apc_argument = (DWORD)argument;
}

static DWORD WINAPI apc_producer(LPVOID arg)
{
    Sleep(200);
    QueueUserAPC(apc_proc, main_thread, 0x5678);
    return 0;
}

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

static void invalid_handle_case(void)
{
    HANDLE invalid = (HANDLE)0xdeadbeef;
    DWORD result, error, status;
    checkpoint("all+available invalid handle");
    reset();
    keybd_event('B', 48, 0, 0);
    Sleep(80);
    SetLastError(0);
    result = MsgWaitForMultipleObjectsEx(1, &invalid, 0, QS_KEY,
        MWMO_WAITALL | MWMO_INPUTAVAILABLE);
    error = GetLastError();
    status = GetQueueStatus(QS_KEY);
    fprintf(out,
        "all+available invalid handle result=%lu error=%lu key=%08lx\n",
        result, error, status);
    SetLastError(0);
    result = MsgWaitForMultipleObjectsEx(1, &invalid, 0, QS_KEY,
        MWMO_WAITALL | MWMO_INPUTAVAILABLE | MWMO_ALERTABLE);
    error = GetLastError();
    status = GetQueueStatus(QS_KEY);
    fprintf(out,
        "alertable all+available invalid handle result=%lu error=%lu "
        "key=%08lx\n", result, error, status);
}

static void legacy_posted_case(void)
{
    DWORD result, state, status, tid = GetCurrentThreadId();
    checkpoint("legacy ready posted and event");
    reset();
    SetEvent(event);
    Sleep(80);
    PostThreadMessage(tid, WM_APP, 0, 0);
    SetLastError(0);
    result = MsgWaitForMultipleObjects(1, &event, FALSE, 0, QS_ALLINPUT);
    state = WaitForSingleObject(event, 0);
    status = GetQueueStatus(QS_ALLINPUT);
    fprintf(out,
        "legacy ready posted and event result=%lu event=%lu key=%08lx\n",
        result, state, status);
}

static void apc_entry_case(void)
{
    DWORD result, state;
    checkpoint("alertable APC on entry");
    reset();
    apc_calls = apc_argument = 0;
    QueueUserAPC(apc_proc, GetCurrentThread(), 0x1234);
    result = MsgWaitForMultipleObjectsEx(1, &event, 0, 0, MWMO_ALERTABLE);
    state = WaitForSingleObject(event, 0);
    fprintf(out, "alertable APC on entry result=%lu calls=%lu argument=%lu event=%lu\n",
        result, apc_calls, apc_argument, state);
}

static void apc_ready_case(void)
{
    MSG m;
    BOOL key;
    DWORD result, state, status;
    checkpoint("alertable APC with input and event");
    reset();
    keybd_event('B', 48, 0, 0);
    Sleep(80);
    SetEvent(event);
    apc_calls = apc_argument = 0;
    QueueUserAPC(apc_proc, GetCurrentThread(), 0x2345);
    result = MsgWaitForMultipleObjectsEx(1, &event, 0, QS_KEY,
        MWMO_ALERTABLE | MWMO_WAITALL | MWMO_INPUTAVAILABLE);
    state = WaitForSingleObject(event, 0);
    status = GetQueueStatus(QS_KEY);
    key = PeekMessage(&m, NULL, WM_KEYDOWN, WM_KEYDOWN, PM_NOREMOVE);
    fprintf(out, "alertable APC with input and event result=%lu event=%lu "
        "key=%d calls=%lu argument=%lu status=%08lx\n",
        result, state, !!key, apc_calls, apc_argument, status);
}

static void apc_ready_without_apc_case(void)
{
    MSG m;
    DWORD result, state, status;
    checkpoint("alertable input and event without APC");
    reset();
    keybd_event('B', 48, 0, 0);
    Sleep(80);
    SetEvent(event);
    result = MsgWaitForMultipleObjectsEx(1, &event, 0, QS_KEY,
        MWMO_ALERTABLE | MWMO_WAITALL | MWMO_INPUTAVAILABLE);
    state = WaitForSingleObject(event, 0);
    status = GetQueueStatus(QS_KEY);
    PeekMessage(&m, NULL, WM_KEYDOWN, WM_KEYDOWN, PM_NOREMOVE);
    fprintf(out, "alertable input and event without APC result=%lu "
        "event=%lu key=%08lx\n", result, state, status);
}

static void apc_input_without_event_case(void)
{
    DWORD result, calls, argument, status;
    checkpoint("alertable input and APC without event");
    reset();
    keybd_event('B', 48, 0, 0);
    Sleep(80);
    apc_calls = apc_argument = 0;
    QueueUserAPC(apc_proc, GetCurrentThread(), 0x4567);
    result = MsgWaitForMultipleObjectsEx(0, NULL, 0, QS_KEY,
        MWMO_ALERTABLE);
    calls = apc_calls;
    argument = apc_argument;
    status = GetQueueStatus(QS_KEY);
    fprintf(out, "alertable input and APC without event result=%lu "
        "calls=%lu argument=%lu key=%08lx\n", result, calls, argument,
        status);
    MsgWaitForMultipleObjectsEx(0, NULL, 0, 0, MWMO_ALERTABLE);
}

static void apc_event_case(const char *name, DWORD flags)
{
    DWORD result, state, calls, argument, follow;
    checkpoint(name);
    reset();
    SetEvent(event);
    apc_calls = apc_argument = 0;
    QueueUserAPC(apc_proc, GetCurrentThread(), 0x3456);
    result = MsgWaitForMultipleObjectsEx(1, &event, 0, 0,
        MWMO_ALERTABLE | flags);
    state = WaitForSingleObject(event, 0);
    calls = apc_calls;
    argument = apc_argument;
    follow = MsgWaitForMultipleObjectsEx(0, NULL, 0, 0,
        MWMO_ALERTABLE);
    fprintf(out, "%s result=%lu event=%lu calls=%lu argument=%lu "
        "follow=%lu follow-calls=%lu follow-argument=%lu\n", name,
        result, state, calls, argument, follow, apc_calls, apc_argument);
}

static void apc_blocked_case(void)
{
    HANDLE worker;
    DWORD result, error = 0, id;
    checkpoint("alertable APC during wait");
    reset();
    apc_calls = apc_argument = 0;
    if (!DuplicateHandle(GetCurrentProcess(), GetCurrentThread(),
        GetCurrentProcess(), &main_thread, THREAD_SET_CONTEXT, FALSE, 0))
        error = GetLastError();
    worker = error ? NULL : CreateThread(NULL, 65536, apc_producer, NULL, 0, &id);
    result = worker ? MsgWaitForMultipleObjectsEx(0, NULL, 1000, 0,
        MWMO_ALERTABLE) : WAIT_FAILED;
    if (worker) {
        WaitForSingleObject(worker, INFINITE);
        CloseHandle(worker);
        CloseHandle(main_thread);
    }
    fprintf(out, "alertable APC during wait result=%lu error=%lu calls=%lu "
        "argument=%lu\n", result, error, apc_calls, apc_argument);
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
    object_case("alertable all+available key and event", KEY_AND_EVENT,
        MWMO_ALERTABLE | MWMO_WAITALL | MWMO_INPUTAVAILABLE, 0);
    object_case("legacy all event then key", EVENT_FIRST, 1, 1);
    object_case("legacy all key then event", KEY_FIRST, 1, 1);
    object_case("ready legacy any", -1, 0, 1);
    object_case("ready legacy all", -1, 1, 1);
    legacy_posted_case();
    apc_entry_case();
    apc_event_case("alertable APC with wait-any event", 0);
    apc_event_case("alertable APC with wait-all event", MWMO_WAITALL);
    apc_blocked_case();
    apc_ready_without_apc_case();
    apc_input_without_event_case();
    apc_ready_case();
    invalid_handle_case();
    CloseHandle(event);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
