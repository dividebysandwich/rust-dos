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
    order_at = 0;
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
    order_at = 0;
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
    order_at = 0;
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
    DWORD id, end;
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
    WaitForMultipleObjects(3, t, TRUE, 10000);
    line("%s, priorities %d %d %d, 2 s: entries %s %s %s", name, a, b, c,
         entered[0] > 20 ? "many" : entered[0] ? "few" : "none",
         entered[1] > 20 ? "many" : entered[1] ? "few" : "none",
         entered[2] > 20 ? "many" : entered[2] ? "few" : "none");
    line("  counts %ld %ld %ld", entered[0], entered[1], entered[2]);
    for (i = 0; i < 3; i++)
        CloseHandle(t[i]);
}

void start(void)
{
    static const int same[3] = {0, 0, 0}, up[3] = {0, 1, 2}, down[3] = {2, 1, 0};
    static const int in_order[3] = {0, 1, 2}, last_first[3] = {2, 0, 1}, mixed[3] = {1, 2, 0};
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
    line("done");
    CloseHandle(out);
    ExitProcess(0);
}
