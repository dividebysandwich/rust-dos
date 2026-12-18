#include <windows.h>
#include <stdio.h>

enum {
    KEY,
    POST,
    EVENT_FIRST,
    KEY_FIRST,
    KEY_AND_EVENT,
    APC_POST_AND_EVENT,
    APC_MOUSE_AND_EVENT,
    APC_PAINT_AND_EVENT,
    APC_TIMER_AND_EVENT,
    APC_POST_NO_EVENT,
    APC_TIMER_DUE_AND_EVENT,
    APC_TIMER_DUE_NO_EVENT,
    APC_POST_DELAYED_EVENT
};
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
    if (kind == APC_POST_AND_EVENT) {
        PostMessage(window, WM_APP, 0, 0);
        QueueUserAPC(apc_proc, main_thread, 0x6789);
        SetEvent(event);
        return 0;
    }
    if (kind == APC_POST_DELAYED_EVENT) {
        PostMessage(window, WM_APP, 0, 0);
        QueueUserAPC(apc_proc, main_thread, 0x6795);
        Sleep(100);
        SetEvent(event);
        return 0;
    }
    if (kind == APC_POST_NO_EVENT) {
        PostMessage(window, WM_APP, 0, 0);
        QueueUserAPC(apc_proc, main_thread, 0x6793);
        return 0;
    }
    if (kind == APC_MOUSE_AND_EVENT) {
        mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
        QueueUserAPC(apc_proc, main_thread, 0x6790);
        SetEvent(event);
        return 0;
    }
    if (kind == APC_PAINT_AND_EVENT) {
        InvalidateRect(window, NULL, TRUE);
        QueueUserAPC(apc_proc, main_thread, 0x6791);
        SetEvent(event);
        return 0;
    }
    if (kind == APC_TIMER_AND_EVENT) {
        SetTimer(window, 0x987, 1, NULL);
        QueueUserAPC(apc_proc, main_thread, 0x6792);
        SetEvent(event);
        return 0;
    }
    if (kind == APC_TIMER_DUE_AND_EVENT || kind == APC_TIMER_DUE_NO_EVENT) {
        SetTimer(window, 0x988, 20, NULL);
        Sleep(100);
        QueueUserAPC(apc_proc, main_thread, 0x6794);
        if (kind == APC_TIMER_DUE_AND_EVENT)
            SetEvent(event);
        return 0;
    }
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
    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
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

enum { READY_MOUSE, READY_POSTED, READY_PAINT, READY_TIMER };

static void apc_queue_case(const char *name, int kind)
{
    MSG m;
    DWORD mask, result, after_wait, follow, after_follow;
    UINT timer = 0;
    checkpoint(name);
    reset();
    if (kind == READY_MOUSE) {
        mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
        mask = QS_MOUSE;
    } else if (kind == READY_POSTED) {
        PostMessage(window, WM_APP, 0, 0);
        mask = QS_POSTMESSAGE;
    } else if (kind == READY_PAINT) {
        InvalidateRect(window, NULL, TRUE);
        mask = QS_PAINT;
    } else {
        timer = SetTimer(NULL, 0, 1, NULL);
        Sleep(80);
        mask = QS_TIMER;
    }
    apc_calls = apc_argument = 0;
    QueueUserAPC(apc_proc, GetCurrentThread(), 0x6000 + kind);
    result = MsgWaitForMultipleObjectsEx(0, NULL, 0, mask, MWMO_ALERTABLE);
    after_wait = apc_calls;
    if (kind == READY_MOUSE) {
        PeekMessage(&m, window, WM_LBUTTONDOWN, WM_LBUTTONDOWN, PM_REMOVE);
    } else if (kind == READY_POSTED) {
        PeekMessage(&m, window, WM_APP, WM_APP, PM_REMOVE);
    } else if (kind == READY_PAINT) {
        if (PeekMessage(&m, window, WM_PAINT, WM_PAINT, PM_REMOVE))
            DispatchMessage(&m);
    } else {
        PeekMessage(&m, NULL, WM_TIMER, WM_TIMER, PM_REMOVE);
        KillTimer(NULL, timer);
    }
    if (kind == READY_MOUSE)
        mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    follow = MsgWaitForMultipleObjectsEx(0, NULL, 0, 0, MWMO_ALERTABLE);
    after_follow = apc_calls;
    fprintf(out, "%s result=%lu calls-after=%lu follow=%lu "
        "calls-final=%lu argument=%lu\n", name, result, after_wait,
        follow, after_follow, apc_argument);
}

static volatile DWORD sent_calls;
static volatile DWORD sender_ready;

static LRESULT CALLBACK probe_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_APP + 1) {
        sent_calls++;
        return 0;
    }
    return DefWindowProc(hwnd, msg, wp, lp);
}

static DWORD WINAPI sender(LPVOID arg)
{
    sender_ready = 1;
    SendMessage(window, WM_APP + 1, 0, 0);
    return 0;
}

static DWORD WINAPI blocked_sender(LPVOID arg)
{
    Sleep(200);
    sender_ready = 1;
    SendMessage(window, WM_APP + 1, 0, 0);
    return 0;
}

static DWORD WINAPI late_apc_and_event(LPVOID arg)
{
    Sleep(400);
    QueueUserAPC(apc_proc, main_thread, 0x7001);
    SetEvent(event);
    return 0;
}

static DWORD WINAPI late_apc_without_event(LPVOID arg)
{
    Sleep(400);
    QueueUserAPC(apc_proc, main_thread, 0x7002);
    return 0;
}

static void apc_sent_case(void)
{
    HANDLE worker;
    DWORD id, result, after_wait, follow;
    MSG m;
    checkpoint("alertable sent message and APC");
    reset();
    sent_calls = sender_ready = 0;
    worker = CreateThread(NULL, 65536, sender, NULL, 0, &id);
    while (!sender_ready)
        Sleep(1);
    Sleep(50);
    apc_calls = apc_argument = 0;
    QueueUserAPC(apc_proc, GetCurrentThread(), 0x7000);
    result = MsgWaitForMultipleObjectsEx(0, NULL, 500, QS_SENDMESSAGE,
        MWMO_ALERTABLE);
    after_wait = apc_calls;
    PeekMessage(&m, NULL, 0, 0, PM_NOREMOVE);
    WaitForSingleObject(worker, INFINITE);
    CloseHandle(worker);
    follow = MsgWaitForMultipleObjectsEx(0, NULL, 0, 0, MWMO_ALERTABLE);
    fprintf(out, "alertable sent message and APC result=%lu calls-after=%lu "
        "sent=%lu follow=%lu calls-final=%lu argument=%lu\n", result,
        after_wait, sent_calls, follow, apc_calls, apc_argument);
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

static void apc_blocked_message_and_event_case(const char *name, int kind)
{
    HANDLE worker;
    MSG m;
    DWORD result, state, after_worker, status, calls, argument, follow;
    DWORD error = 0, id;
    checkpoint(name);
    reset();
    apc_calls = apc_argument = 0;
    if (!DuplicateHandle(GetCurrentProcess(), GetCurrentThread(),
        GetCurrentProcess(), &main_thread, THREAD_SET_CONTEXT, FALSE, 0))
        error = GetLastError();
    worker = error ? NULL : CreateThread(NULL, 65536, producer,
        (LPVOID)kind, 0, &id);
    result = worker ? MsgWaitForMultipleObjectsEx(1, &event, 1000,
        QS_POSTMESSAGE, MWMO_ALERTABLE | MWMO_WAITALL | MWMO_INPUTAVAILABLE)
        : WAIT_FAILED;
    state = WaitForSingleObject(event, 0);
    calls = apc_calls;
    argument = apc_argument;
    status = GetQueueStatus(QS_POSTMESSAGE);
    PeekMessage(&m, window, WM_APP, WM_APP, PM_REMOVE);
    if (worker) {
        WaitForSingleObject(worker, INFINITE);
        CloseHandle(worker);
        CloseHandle(main_thread);
    }
    after_worker = WaitForSingleObject(event, 0);
    follow = MsgWaitForMultipleObjectsEx(0, NULL, 0, 0, MWMO_ALERTABLE);
    fprintf(out, "%s "
        "result=%lu event=%lu event-after-worker=%lu calls=%lu "
        "argument=%lu status=%08lx "
        "follow=%lu follow-calls=%lu error=%lu\n", name, result, state,
        after_worker, calls, argument, status, follow, apc_calls, error);
}

static void apc_blocked_queue_and_event_case(const char *name, int kind,
    DWORD mask)
{
    HANDLE worker;
    MSG m;
    DWORD result, state, status, calls, argument, follow, error = 0, id;
    checkpoint(name);
    reset();
    apc_calls = apc_argument = 0;
    if (!DuplicateHandle(GetCurrentProcess(), GetCurrentThread(),
        GetCurrentProcess(), &main_thread, THREAD_SET_CONTEXT, FALSE, 0))
        error = GetLastError();
    worker = error ? NULL : CreateThread(NULL, 65536, producer,
        (LPVOID)kind, 0, &id);
    result = worker ? MsgWaitForMultipleObjectsEx(1, &event, 1000, mask,
        MWMO_ALERTABLE | MWMO_WAITALL | MWMO_INPUTAVAILABLE) : WAIT_FAILED;
    state = WaitForSingleObject(event, 0);
    calls = apc_calls;
    argument = apc_argument;
    status = GetQueueStatus(mask);
    if (kind == APC_POST_AND_EVENT)
        PeekMessage(&m, window, WM_APP, WM_APP, PM_REMOVE);
    else if (kind == APC_PAINT_AND_EVENT) {
        if (PeekMessage(&m, window, WM_PAINT, WM_PAINT, PM_REMOVE))
            DispatchMessage(&m);
    } else if (kind == APC_TIMER_AND_EVENT) {
        PeekMessage(&m, NULL, WM_TIMER, WM_TIMER, PM_REMOVE);
        KillTimer(window, 0x987);
    } else {
        mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
        drain();
    }
    if (worker) {
        WaitForSingleObject(worker, INFINITE);
        CloseHandle(worker);
        CloseHandle(main_thread);
    }
    follow = MsgWaitForMultipleObjectsEx(0, NULL, 0, 0, MWMO_ALERTABLE);
    fprintf(out, "%s result=%lu event=%lu calls=%lu argument=%lu "
        "status=%08lx follow=%lu follow-calls=%lu error=%lu\n", name,
        result, state, calls, argument, status, follow, apc_calls, error);
}

static void apc_blocked_due_timer_case(const char *name, int kind)
{
    HANDLE worker;
    MSG m;
    DWORD result, state, status, calls, argument, follow, error = 0, id;
    checkpoint(name);
    reset();
    apc_calls = apc_argument = 0;
    if (!DuplicateHandle(GetCurrentProcess(), GetCurrentThread(),
        GetCurrentProcess(), &main_thread, THREAD_SET_CONTEXT, FALSE, 0))
        error = GetLastError();
    worker = error ? NULL : CreateThread(NULL, 65536, producer,
        (LPVOID)kind, 0, &id);
    result = worker ? MsgWaitForMultipleObjectsEx(1, &event, 1000, QS_TIMER,
        MWMO_ALERTABLE | MWMO_WAITALL | MWMO_INPUTAVAILABLE) : WAIT_FAILED;
    state = WaitForSingleObject(event, 0);
    calls = apc_calls;
    argument = apc_argument;
    status = GetQueueStatus(QS_TIMER);
    PeekMessage(&m, NULL, WM_TIMER, WM_TIMER, PM_REMOVE);
    KillTimer(window, 0x988);
    if (worker) {
        WaitForSingleObject(worker, INFINITE);
        CloseHandle(worker);
        CloseHandle(main_thread);
    }
    follow = MsgWaitForMultipleObjectsEx(0, NULL, 0, 0, MWMO_ALERTABLE);
    fprintf(out, "%s result=%lu event=%lu calls=%lu argument=%lu "
        "status=%08lx follow=%lu follow-calls=%lu error=%lu\n", name,
        result, state, calls, argument, status, follow, apc_calls, error);
}

static void apc_blocked_message_timeout_case(void)
{
    HANDLE worker;
    MSG m;
    DWORD result, state, status, calls, argument, follow, entered, elapsed;
    DWORD error = 0, id;
    checkpoint("alertable posted message and APC without an event");
    reset();
    apc_calls = apc_argument = 0;
    if (!DuplicateHandle(GetCurrentProcess(), GetCurrentThread(),
        GetCurrentProcess(), &main_thread, THREAD_SET_CONTEXT, FALSE, 0))
        error = GetLastError();
    worker = error ? NULL : CreateThread(NULL, 65536, producer,
        (LPVOID)APC_POST_NO_EVENT, 0, &id);
    entered = GetTickCount();
    result = worker ? MsgWaitForMultipleObjectsEx(1, &event, 500,
        QS_POSTMESSAGE,
        MWMO_ALERTABLE | MWMO_WAITALL | MWMO_INPUTAVAILABLE) : WAIT_FAILED;
    elapsed = GetTickCount() - entered;
    state = WaitForSingleObject(event, 0);
    calls = apc_calls;
    argument = apc_argument;
    status = GetQueueStatus(QS_POSTMESSAGE);
    PeekMessage(&m, window, WM_APP, WM_APP, PM_REMOVE);
    if (worker) {
        WaitForSingleObject(worker, INFINITE);
        CloseHandle(worker);
        CloseHandle(main_thread);
    }
    follow = MsgWaitForMultipleObjectsEx(0, NULL, 0, 0, MWMO_ALERTABLE);
    fprintf(out, "alertable posted message and APC without an event "
        "result=%lu before-timeout=%d event=%lu calls=%lu argument=%lu status=%08lx "
        "follow=%lu follow-calls=%lu error=%lu\n", result, elapsed < 450,
        state, calls, argument, status, follow, apc_calls, error);
}

static void apc_blocked_sent_message_and_event_case(void)
{
    HANDLE sender_thread, apc_thread;
    MSG m;
    DWORD result, state, status, calls, sent, follow, error = 0;
    DWORD first_id, second_id;
    checkpoint("alertable sent message, event and APC while blocked");
    reset();
    sent_calls = sender_ready = apc_calls = apc_argument = 0;
    if (!DuplicateHandle(GetCurrentProcess(), GetCurrentThread(),
        GetCurrentProcess(), &main_thread, THREAD_SET_CONTEXT, FALSE, 0))
        error = GetLastError();
    sender_thread = error ? NULL : CreateThread(NULL, 65536, blocked_sender,
        NULL, 0, &first_id);
    apc_thread = sender_thread ? CreateThread(NULL, 65536,
        late_apc_and_event, NULL, 0, &second_id) : NULL;
    result = apc_thread ? MsgWaitForMultipleObjectsEx(1, &event, 1000,
        QS_SENDMESSAGE,
        MWMO_ALERTABLE | MWMO_WAITALL | MWMO_INPUTAVAILABLE) : WAIT_FAILED;
    state = WaitForSingleObject(event, 0);
    calls = apc_calls;
    sent = sent_calls;
    status = GetQueueStatus(QS_SENDMESSAGE);
    PeekMessage(&m, NULL, 0, 0, PM_NOREMOVE);
    if (sender_thread) {
        WaitForSingleObject(sender_thread, INFINITE);
        CloseHandle(sender_thread);
    }
    if (apc_thread) {
        WaitForSingleObject(apc_thread, INFINITE);
        CloseHandle(apc_thread);
        CloseHandle(main_thread);
    }
    follow = MsgWaitForMultipleObjectsEx(0, NULL, 0, 0, MWMO_ALERTABLE);
    fprintf(out, "alertable sent message, event and APC while blocked "
        "result=%lu event=%lu calls=%lu sent=%lu status=%08lx "
        "follow=%lu follow-calls=%lu argument=%lu error=%lu\n", result,
        state, calls, sent, status, follow, apc_calls, apc_argument, error);
}

static void apc_blocked_sent_message_without_event_case(void)
{
    HANDLE sender_thread, apc_thread;
    MSG m;
    DWORD result, state, status, calls, sent, follow, error = 0;
    DWORD first_id, second_id;
    checkpoint("alertable sent message and APC without an event");
    reset();
    sent_calls = sender_ready = apc_calls = apc_argument = 0;
    if (!DuplicateHandle(GetCurrentProcess(), GetCurrentThread(),
        GetCurrentProcess(), &main_thread, THREAD_SET_CONTEXT, FALSE, 0))
        error = GetLastError();
    sender_thread = error ? NULL : CreateThread(NULL, 65536, blocked_sender,
        NULL, 0, &first_id);
    apc_thread = sender_thread ? CreateThread(NULL, 65536,
        late_apc_without_event, NULL, 0, &second_id) : NULL;
    result = apc_thread ? MsgWaitForMultipleObjectsEx(1, &event, 1000,
        QS_SENDMESSAGE,
        MWMO_ALERTABLE | MWMO_WAITALL | MWMO_INPUTAVAILABLE) : WAIT_FAILED;
    state = WaitForSingleObject(event, 0);
    calls = apc_calls;
    sent = sent_calls;
    status = GetQueueStatus(QS_SENDMESSAGE);
    PeekMessage(&m, NULL, 0, 0, PM_NOREMOVE);
    if (sender_thread) {
        WaitForSingleObject(sender_thread, INFINITE);
        CloseHandle(sender_thread);
    }
    if (apc_thread) {
        WaitForSingleObject(apc_thread, INFINITE);
        CloseHandle(apc_thread);
        CloseHandle(main_thread);
    }
    follow = MsgWaitForMultipleObjectsEx(0, NULL, 0, 0, MWMO_ALERTABLE);
    fprintf(out, "alertable sent message and APC without an event "
        "result=%lu event=%lu calls=%lu sent=%lu status=%08lx "
        "follow=%lu follow-calls=%lu argument=%lu error=%lu\n", result,
        state, calls, sent, status, follow, apc_calls, apc_argument, error);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASS cls;
    Sleep(16000);
    out = fopen("C:\\PROBE.TXT", "w");
    setvbuf(out, NULL, _IONBF, 0);
    checkpoint("window");
    ZeroMemory(&cls, sizeof(cls));
    cls.lpfnWndProc = probe_proc;
    cls.hInstance = inst;
    cls.lpszClassName = "InputProbe";
    RegisterClass(&cls);
    window = CreateWindow("InputProbe", "Input", WS_VISIBLE | WS_POPUP,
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
    apc_queue_case("alertable mouse and APC", READY_MOUSE);
    apc_queue_case("alertable posted message and APC", READY_POSTED);
    apc_queue_case("alertable paint and APC", READY_PAINT);
    apc_queue_case("alertable timer and APC", READY_TIMER);
    apc_sent_case();
    apc_blocked_case();
    apc_blocked_message_and_event_case(
        "alertable posted message, event and APC while blocked",
        APC_POST_AND_EVENT);
    apc_blocked_message_and_event_case(
        "alertable posted message, APC, delayed event while blocked",
        APC_POST_DELAYED_EVENT);
    apc_blocked_queue_and_event_case(
        "alertable mouse, event and APC while blocked", APC_MOUSE_AND_EVENT,
        QS_MOUSEBUTTON);
    apc_blocked_queue_and_event_case(
        "alertable paint, event and APC while blocked", APC_PAINT_AND_EVENT,
        QS_PAINT);
    apc_blocked_queue_and_event_case(
        "alertable timer, event and APC while blocked", APC_TIMER_AND_EVENT,
        QS_TIMER);
    apc_blocked_due_timer_case(
        "alertable due timer, event and APC while blocked",
        APC_TIMER_DUE_AND_EVENT);
    apc_blocked_due_timer_case(
        "alertable due timer and APC without an event while blocked",
        APC_TIMER_DUE_NO_EVENT);
    apc_blocked_message_timeout_case();
    apc_blocked_sent_message_and_event_case();
    apc_blocked_sent_message_without_event_case();
    apc_ready_without_apc_case();
    apc_input_without_event_case();
    apc_ready_case();
    invalid_handle_case();
    CloseHandle(event);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
