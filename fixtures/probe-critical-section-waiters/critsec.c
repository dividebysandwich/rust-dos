/* Which of the threads that wait for a critical section gets in when it is
 * left, whether that thread runs at once, and whether one of them can be
 * kept out by others that enter it again and again. Logs to
 * C:\PRB\PRB.TXT, ending with "done". No C runtime. */
#include <windows.h>

static HANDLE out;
static char text[512];
static CRITICAL_SECTION section;
static volatile LONG arrived, order_at, stop, inside;
static volatile int order[8], came[8];
static volatile LONG entered[8];
static HANDLE go[8];

static void line(const char *format, ...)
{
    va_list args;
    DWORD n;
    va_start(args, format);
    n = wvsprintfA(text, format, args);
    va_end(args);
    text[n++] = '\r';
    text[n++] = '\n';
    WriteFile(out, text, n, &n, NULL);
    FlushFileBuffers(out);
}

/* 1 to 3: enter when told to, note the place in the order, and hold the
 * section for 60 ms, so that the ones that wait stay waiting. */
static DWORD WINAPI waiter(void *p)
{
    int me = (int)p;
    WaitForSingleObject(go[me], INFINITE);
    came[InterlockedIncrement(&arrived) - 1] = me;
    EnterCriticalSection(&section);
    order[InterlockedIncrement(&order_at) - 1] = me;
    Sleep(60);
    LeaveCriticalSection(&section);
    return 0;
}

static void order_of(const char *name, const int *arrive, const int *priority)
{
    HANDLE t[3];
    DWORD id;
    int i, round, by_arrival = 0;
    for (round = 0; round < 10; round++) {
        arrived = order_at = 0;
        for (i = 0; i < 3; i++) {
            go[i] = CreateEventA(NULL, FALSE, FALSE, NULL);
            t[i] = CreateThread(NULL, 0, waiter, (void *)i, 0, &id);
            SetThreadPriority(t[i], priority[i]);
        }
        EnterCriticalSection(&section);
        for (i = 0; i < 3; i++) {
            SetEvent(go[arrive[i]]);
            Sleep(100);
        }
        LeaveCriticalSection(&section);
        WaitForMultipleObjects(3, t, TRUE, 10000);
        if (came[0] == order[0] && came[1] == order[1] && came[2] == order[2])
            by_arrival++;
        else
            line("  came %d %d %d, got in %d %d %d", came[0], came[1], came[2], order[0],
                 order[1], order[2]);
        for (i = 0; i < 3; i++) {
            CloseHandle(t[i]);
            CloseHandle(go[i]);
        }
    }
    line("%s: priorities %d %d %d, told to come %d %d %d: got in as they came %d of 10 times", name,
         priority[0], priority[1], priority[2], arrive[0], arrive[1], arrive[2], by_arrival);
}

/* Whether the thread that gets the section runs before the one that left
 * it goes on. */
static DWORD WINAPI once(void *p)
{
    (void)p;
    EnterCriticalSection(&section);
    inside = 1;
    LeaveCriticalSection(&section);
    return 0;
}

static void at_once(int priority)
{
    int i, before = 0, longest = 0;
    DWORD id;
    for (i = 0; i < 20; i++) {
        HANDLE t;
        DWORD start, spent;
        inside = 0;
        EnterCriticalSection(&section);
        t = CreateThread(NULL, 0, once, NULL, 0, &id);
        SetThreadPriority(t, priority);
        Sleep(20);
        start = GetTickCount();
        LeaveCriticalSection(&section);
        if (inside)
            before++;
        while (!inside)
            ;
        spent = GetTickCount() - start;
        if ((int)spent > longest)
            longest = spent;
        WaitForSingleObject(t, 5000);
        CloseHandle(t);
    }
    line("at once: a waiter of priority %d was in before LeaveCriticalSection returned %d of 20 times%s",
         priority, before, longest > 60 ? ", once after more than 60 ms" : "");
}

/* The first of two waiting threads is suspended when the section is left:
 * who gets it, and what happens once the first is resumed. */
static void suspended(int priority)
{
    HANDLE t[2];
    DWORD id;
    int i, at_leave, later, resumed;
    arrived = order_at = 0;
    for (i = 0; i < 2; i++) {
        go[i] = CreateEventA(NULL, FALSE, FALSE, NULL);
        t[i] = CreateThread(NULL, 0, waiter, (void *)i, 0, &id);
        SetThreadPriority(t[i], priority);
    }
    EnterCriticalSection(&section);
    for (i = 0; i < 2; i++) {
        SetEvent(go[i]);
        Sleep(100);
    }
    SuspendThread(t[0]);
    LeaveCriticalSection(&section);
    at_leave = order_at;
    Sleep(300);
    later = order_at;
    ResumeThread(t[0]);
    resumed = order_at;
    WaitForMultipleObjects(2, t, TRUE, 10000);
    line("suspended first waiter, priorities %d: in at the leave %d, 300 ms later %d, after ResumeThread %d, "
         "at the end %d, order %d %d", priority, at_leave, later, resumed, order_at, order[0], order[1]);
    for (i = 0; i < 2; i++) {
        CloseHandle(t[i]);
        CloseHandle(go[i]);
    }
}

/* The only waiting thread is suspended when the section is left: whether
 * another thread can enter it then, and whether the first gets in once it
 * is resumed. */
static void only_suspended(void)
{
    HANDLE t, other;
    DWORD id;
    int entered_other, resumed;
    arrived = order_at = 0;
    inside = 0;
    go[0] = CreateEventA(NULL, FALSE, TRUE, NULL);
    EnterCriticalSection(&section);
    t = CreateThread(NULL, 0, waiter, (void *)0, 0, &id);
    Sleep(100);
    SuspendThread(t);
    LeaveCriticalSection(&section);
    other = CreateThread(NULL, 0, once, NULL, 0, &id);
    Sleep(300);
    entered_other = inside;
    resumed = order_at;
    ResumeThread(t);
    WaitForSingleObject(t, 5000);
    WaitForSingleObject(other, 5000);
    line("only waiter suspended: another thread got in %d, the suspended one %d; after ResumeThread %d %d",
         entered_other, resumed, inside, order_at);
    CloseHandle(t);
    CloseHandle(other);
    CloseHandle(go[0]);
}

/* The first of two waiting threads is suspended and resumed before the
 * section is left. */
static void resumed_early(void)
{
    HANDLE t[2];
    DWORD id;
    int i;
    arrived = order_at = 0;
    EnterCriticalSection(&section);
    for (i = 0; i < 2; i++) {
        go[i] = CreateEventA(NULL, FALSE, TRUE, NULL);
        t[i] = CreateThread(NULL, 0, waiter, (void *)i, 0, &id);
        Sleep(100);
    }
    SuspendThread(t[0]);
    Sleep(20);
    ResumeThread(t[0]);
    Sleep(20);
    LeaveCriticalSection(&section);
    WaitForMultipleObjects(2, t, TRUE, 10000);
    line("first waiter suspended and resumed before the leave: order %d %d", order[0], order[1]);
    for (i = 0; i < 2; i++) {
        CloseHandle(t[i]);
        CloseHandle(go[i]);
    }
}

/* The main thread is in the section twice: which of its two leaves lets a
 * waiting thread in. */
static void nested(int priority)
{
    HANDLE t;
    DWORD id;
    int first, slept, second;
    inside = 0;
    EnterCriticalSection(&section);
    EnterCriticalSection(&section);
    t = CreateThread(NULL, 0, once, NULL, 0, &id);
    SetThreadPriority(t, priority);
    Sleep(50);
    LeaveCriticalSection(&section);
    first = inside;
    Sleep(100);
    slept = inside;
    LeaveCriticalSection(&section);
    second = inside;
    WaitForSingleObject(t, 5000);
    line("nested, a waiter of priority %d: in after the first leave %d, 100 ms later %d, after the second %d, "
         "at the end %d", priority, first, slept, second, inside);
    CloseHandle(t);
}

/* Threads that enter the section again and again while the main thread
 * spins, and one more that wants it too. */
static DWORD WINAPI busy(void *p)
{
    int me = (int)p;
    while (!stop) {
        EnterCriticalSection(&section);
        entered[me]++;
        LeaveCriticalSection(&section);
        if (me != 2)
            Sleep(1);
    }
    return 0;
}

static DWORD WINAPI rebusy(void *p)
{
    int me = (int)p;
    volatile int i;
    while (!stop) {
        EnterCriticalSection(&section);
        entered[me]++;
        for (i = 0; i < 20000; i++)
            ;
        LeaveCriticalSection(&section);
    }
    return 0;
}

static void crowd(const char *name, LPTHREAD_START_ROUTINE run, int a, int b, int c)
{
    HANDLE t[3];
    int priority[3], i;
    DWORD id, end, took, began = GetTickCount();
    priority[0] = a;
    priority[1] = b;
    priority[2] = c;
    stop = 0;
    for (i = 0; i < 3; i++) {
        entered[i] = 0;
        t[i] = CreateThread(NULL, 0, run, (void *)i, CREATE_SUSPENDED, &id);
        SetThreadPriority(t[i], priority[i]);
    }
    for (i = 0; i < 3; i++)
        ResumeThread(t[i]);
    end = GetTickCount() + 2000;
    while ((int)(end - GetTickCount()) > 0)
        ;
    stop = 1;
    took = GetTickCount() - began;
    WaitForMultipleObjects(3, t, TRUE, 10000);
    line("%s, priorities %d %d %d, 2 s: entries %s %s %s", name, a, b, c,
         entered[0] > 20 ? "many" : entered[0] ? "few" : "none",
         entered[1] > 20 ? "many" : entered[1] ? "few" : "none",
         entered[2] > 20 ? "many" : entered[2] ? "few" : "none");
    line("  counts %ld %ld %ld, over after %lu ms", entered[0], entered[1], entered[2], took);
    for (i = 0; i < 3; i++)
        CloseHandle(t[i]);
}

/* The first waiting thread's priority is the leaving one's or lower, and
 * a second one of a higher priority waits behind it: whether the first is
 * in before LeaveCriticalSection returns, and both without a pause. */
static volatile LONG in_count;
static volatile int in_order[4];

static DWORD WINAPI quick(void *p)
{
    EnterCriticalSection(&section);
    in_order[in_count] = (int)p;
    in_count++;
    LeaveCriticalSection(&section);
    return 0;
}

static void behind(int first, int second)
{
    int i, one = 0, both = 0, swapped = 0;
    DWORD id;
    for (i = 0; i < 20; i++) {
        HANDLE t[2];
        LONG seen;
        in_count = 0;
        EnterCriticalSection(&section);
        t[0] = CreateThread(NULL, 0, quick, (void *)0, CREATE_SUSPENDED, &id);
        SetThreadPriority(t[0], first);
        ResumeThread(t[0]);
        Sleep(60);
        t[1] = CreateThread(NULL, 0, quick, (void *)1, CREATE_SUSPENDED, &id);
        SetThreadPriority(t[1], second);
        ResumeThread(t[1]);
        Sleep(60);
        LeaveCriticalSection(&section);
        seen = in_count;
        one += seen == 1;
        both += seen == 2;
        WaitForMultipleObjects(2, t, TRUE, 10000);
        swapped += in_order[0] != 0;
        CloseHandle(t[0]);
        CloseHandle(t[1]);
    }
    line("two waiters of priorities %d then %d: when LeaveCriticalSection returned, one had been in %d and both %d "
         "of 20 times; the second was first %d times", first, second, one, both, swapped);
}

/* The leaving thread enters again at once: whether the waiting thread,
 * of priority 0, was in before it was back in. */
static int leaver_spins;

static DWORD WINAPI leaver(void *p)
{
    DWORD end;
    EnterCriticalSection(&section);
    SetEvent(go[0]);
    Sleep(50);
    if (leaver_spins)
        for (end = GetTickCount() + 30; (int)(end - GetTickCount()) > 0;)
            ;
    LeaveCriticalSection(&section);
    EnterCriticalSection(&section);
    *(LONG *)p += in_count;
    LeaveCriticalSection(&section);
    return 0;
}

static DWORD WINAPI told(void *p)
{
    WaitForSingleObject(go[0], INFINITE);
    return quick(p);
}

static void again(int priority, int spins)
{
    static LONG first;
    int i;
    DWORD id;
    first = 0;
    leaver_spins = spins;
    for (i = 0; i < 50; i++) {
        HANDLE t[2];
        in_count = 0;
        go[0] = CreateEventA(NULL, FALSE, FALSE, NULL);
        t[0] = CreateThread(NULL, 0, told, (void *)0, 0, &id);
        t[1] = CreateThread(NULL, 0, leaver, &first, CREATE_SUSPENDED, &id);
        SetThreadPriority(t[1], priority);
        ResumeThread(t[1]);
        WaitForMultipleObjects(2, t, TRUE, 10000);
        CloseHandle(t[0]);
        CloseHandle(t[1]);
        CloseHandle(go[0]);
    }
    line("leaves and enters again, priority %d, %s: the waiter was in first %ld of 50 times", priority,
         spins ? "had been running" : "had been asleep", first);
}

/* The only waiting thread is suspended at the leave. The main thread
 * resumes it and enters at once: who is in first. */
static void resume_and_enter(int priority)
{
    int i, waiter_first = 0;
    DWORD id;
    for (i = 0; i < 20; i++) {
        HANDLE t;
        in_count = 0;
        EnterCriticalSection(&section);
        t = CreateThread(NULL, 0, quick, (void *)0, CREATE_SUSPENDED, &id);
        SetThreadPriority(t, priority);
        ResumeThread(t);
        Sleep(60);
        SuspendThread(t);
        LeaveCriticalSection(&section);
        Sleep(20);
        ResumeThread(t);
        EnterCriticalSection(&section);
        waiter_first += in_count;
        LeaveCriticalSection(&section);
        if (WaitForSingleObject(t, 5000) != WAIT_OBJECT_0)
            line("  the resumed thread didn't end");
        CloseHandle(t);
    }
    line("suspended waiter of priority %d resumed, then the main thread enters: the waiter was in first %d of 20 times",
         priority, waiter_first);
}

/* The waiting thread is suspended right after the leave that lets it in,
 * before it has run: whether another thread can enter then. */
static void suspended_after(void)
{
    int i, other_in = 0, had_run = 0, stayed = 0, at_end = 0;
    DWORD id;
    for (i = 0; i < 20; i++) {
        HANDLE t, other;
        in_count = 0;
        inside = 0;
        EnterCriticalSection(&section);
        t = CreateThread(NULL, 0, quick, (void *)0, 0, &id);
        Sleep(60);
        LeaveCriticalSection(&section);
        SuspendThread(t);
        had_run += in_count;
        other = CreateThread(NULL, 0, once, NULL, 0, &id);
        Sleep(100);
        stayed += in_count == 0;
        other_in += inside;
        ResumeThread(t);
        WaitForSingleObject(t, 5000);
        WaitForSingleObject(other, 5000);
        at_end += in_count && inside;
        CloseHandle(t);
        CloseHandle(other);
    }
    line("waiter suspended right after the leave: it had been in %d of 20 times; 100 ms later it hadn't %d times, and "
         "another thread had %d times; both in at the end %d times", had_run, stayed, other_in, at_end);
}

/* Three threads wait, those of `stopped` suspended at the leave.
 * `resumed_first` goes on 20 ms later, while the one that got in holds the
 * section for 60 ms, and the other one after it. */
static void places(int stopped_a, int stopped_b, int resumed_first)
{
    HANDLE t[3];
    DWORD id;
    int i;
    arrived = order_at = 0;
    order[0] = order[1] = order[2] = -1;
    EnterCriticalSection(&section);
    for (i = 0; i < 3; i++) {
        go[i] = CreateEventA(NULL, FALSE, TRUE, NULL);
        t[i] = CreateThread(NULL, 0, waiter, (void *)i, 0, &id);
        Sleep(100);
    }
    SuspendThread(t[stopped_a]);
    if (stopped_b >= 0)
        SuspendThread(t[stopped_b]);
    LeaveCriticalSection(&section);
    Sleep(20);
    ResumeThread(t[resumed_first]);
    Sleep(5);
    if (stopped_b >= 0)
        ResumeThread(t[resumed_first == stopped_a ? stopped_b : stopped_a]);
    WaitForMultipleObjects(3, t, TRUE, 10000);
    line("three waiters, %d and %d suspended at the leave, %d resumed first: %ld got in, order %d %d %d", stopped_a,
         stopped_b, resumed_first, order_at, order[0], order[1], order[2]);
    for (i = 0; i < 3; i++) {
        CloseHandle(t[i]);
        CloseHandle(go[i]);
    }
}

/* Threads that come back: how many entries passed over a thread that had
 * come before, and how long the third one waited. */
static volatile LONG ticket, tickets[3], passed;
static LONG long_waits[3], longest_wait[3];

static DWORD WINAPI comes_back(void *p)
{
    int me = (int)p, i;
    volatile int w;
    while (!stop) {
        DWORD began = GetTickCount(), waited;
        LONG mine = InterlockedIncrement(&ticket);
        tickets[me] = mine;
        EnterCriticalSection(&section);
        tickets[me] = 0;
        for (i = 0; i < 3; i++)
            if (tickets[i] && tickets[i] < mine) {
                passed++;
                break;
            }
        entered[me]++;
        waited = GetTickCount() - began;
        if (waited > 5)
            long_waits[me]++;
        if ((LONG)waited > longest_wait[me])
            longest_wait[me] = waited;
        for (w = 0; w < 20000; w++)
            ;
        LeaveCriticalSection(&section);
    }
    return 0;
}

static void queue(int a, int b, int c)
{
    HANDLE t[3];
    int priority[3], i;
    DWORD id, end, took, began = GetTickCount();
    priority[0] = a;
    priority[1] = b;
    priority[2] = c;
    stop = 0;
    passed = ticket = 0;
    for (i = 0; i < 3; i++) {
        entered[i] = tickets[i] = long_waits[i] = longest_wait[i] = 0;
        t[i] = CreateThread(NULL, 0, comes_back, (void *)i, CREATE_SUSPENDED, &id);
        SetThreadPriority(t[i], priority[i]);
    }
    for (i = 0; i < 3; i++)
        ResumeThread(t[i]);
    end = GetTickCount() + 2000;
    while ((int)(end - GetTickCount()) > 0)
        ;
    stop = 1;
    took = GetTickCount() - began;
    WaitForMultipleObjects(3, t, TRUE, 10000);
    line("threads that come back, priorities %d %d %d", a, b, c);
    line("  counts %ld %ld %ld, passed over an earlier one %ld, over after %lu ms", entered[0], entered[1], entered[2],
         passed, took);
    line("  waits over 5 ms %ld %ld %ld, the longest %ld %ld %ld ms", long_waits[0], long_waits[1], long_waits[2],
         longest_wait[0], longest_wait[1], longest_wait[2]);
    for (i = 0; i < 3; i++)
        CloseHandle(t[i]);
}

/* The child process's main thread waits for a section that its second
 * thread leaves after 300 ms. The parent suspends the main thread from
 * 150 ms to 600 ms. A third thread of the child tries it at 450 ms. */
static DWORD WINAPI child_holder(void *p)
{
    EnterCriticalSection(&section);
    Sleep(300);
    LeaveCriticalSection(&section);
    Sleep(150);
    return once(p);
}

static void child(void)
{
    DWORD id;
    InitializeCriticalSection(&section);
    CreateThread(NULL, 0, child_holder, NULL, 0, &id);
    Sleep(50);
    EnterCriticalSection(&section);
    ExitProcess(inside ? 43 : 42);
}

static void other_process(void)
{
    static STARTUPINFOA si;
    static PROCESS_INFORMATION pi;
    DWORD code = 0, waited;
    si.cb = sizeof si;
    if (!CreateProcessA(NULL, "C:\\PRB\\CRITSEC.EXE child", NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) {
        line("other process: CreateProcess failed, %lu", GetLastError());
        return;
    }
    Sleep(150);
    SuspendThread(pi.hThread);
    Sleep(450);
    ResumeThread(pi.hThread);
    waited = WaitForSingleObject(pi.hProcess, 3000);
    GetExitCodeProcess(pi.hProcess, &code);
    line("waiter suspended and resumed by another process: wait %lu, got in %d, another thread before it %d", waited,
         code == 42 || code == 43, code == 43);
    if (waited != WAIT_OBJECT_0)
        TerminateProcess(pi.hProcess, 1);
}

void start(void)
{
    static const int same[3] = {0, 0, 0}, up[3] = {0, 1, 2}, down[3] = {2, 1, 0};
    static const int in_order[3] = {0, 1, 2}, last_first[3] = {2, 0, 1}, mixed[3] = {1, 2, 0};
    const char *at = GetCommandLineA();
    int i;
    while (*at)
        at++;
    if (at[-1] == 'd') /* "... child" */
        child();
    out = CreateFileA("C:\\PRB\\PRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL, CREATE_ALWAYS, 0, NULL);
    line("GetVersion %08lX", GetVersion());
    InitializeCriticalSection(&section);
    order_of("order", in_order, same);
    order_of("order", last_first, same);
    order_of("order", mixed, same);
    order_of("order", in_order, up);
    order_of("order", last_first, down);
    at_once(-1);
    at_once(0);
    at_once(1);
    at_once(2);
    at_once(15);
    suspended(0);
    suspended(1);
    only_suspended();
    resumed_early();
    nested(0);
    nested(1);
    crowd("with Sleep(1)", busy, 2, 15, 1);
    crowd("with Sleep(1)", busy, 0, 0, 0);
    crowd("without a pause", rebusy, 0, 0, 0);
    crowd("without a pause", rebusy, 1, 1, 0);
    behind(0, 1);
    behind(0, 2);
    behind(0, 15);
    behind(-1, 1);
    behind(-1, 15);
    behind(1, 1);
    behind(1, 2);
    behind(2, 1);
    again(0, 1);
    again(0, 0);
    again(1, 1);
    again(-1, 1);
    again(2, 0);
    resume_and_enter(0);
    resume_and_enter(1);
    suspended_after();
    for (i = 0; i < 3; i++) {
        places(0, -1, 0);
        places(1, -1, 1);
        places(2, -1, 2);
        places(0, 1, 1);
        places(0, 1, 0);
    }
    queue(0, 0, 0);
    queue(1, 1, 0);
    queue(1, 2, 15);
    other_process();
    line("done");
    CloseHandle(out);
    ExitProcess(0);
}
