/* Whether a thread that waits for a critical section is in before
 * LeaveCriticalSection returns, for leaving threads of several priorities,
 * and how long two threads that pass two sections back and forth keep a
 * third one, which is ready all the time, from running.
 * Logs to C:\PRB\PRB.TXT, ending with "done". No C runtime. */
#include <windows.h>

static HANDLE out;
static char text[512];
static CRITICAL_SECTION section;
static CRITICAL_SECTION first, second;
static volatile LONG inside;
static volatile int stop;
static volatile DWORD rounds;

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

static DWORD WINAPI once(void *p)
{
    (void)p;
    EnterCriticalSection(&section);
    inside = 1;
    LeaveCriticalSection(&section);
    return 0;
}

static void at_once(int leaver, int waiter)
{
    int i, before = 0;
    DWORD id;
    for (i = 0; i < 20; i++) {
        HANDLE t;
        inside = 0;
        EnterCriticalSection(&section);
        t = CreateThread(NULL, 0, once, NULL, CREATE_SUSPENDED, &id);
        SetThreadPriority(t, waiter);
        ResumeThread(t);
        Sleep(30);
        SetThreadPriority(GetCurrentThread(), leaver);
        LeaveCriticalSection(&section);
        if (inside)
            before++;
        SetThreadPriority(GetCurrentThread(), 0);
        WaitForSingleObject(t, 5000);
        CloseHandle(t);
    }
    line("leaver of priority %d, waiter of %d: in before LeaveCriticalSection returned %d of 20 times", leaver,
         waiter, before);
}

/* Microseconds since the first call, up to about an hour. */
static DWORD micros(void)
{
    static LARGE_INTEGER frequency, start;
    LARGE_INTEGER now;
    QueryPerformanceCounter(&now);
    if (!frequency.LowPart) {
        QueryPerformanceFrequency(&frequency);
        start = now;
    }
    return (DWORD)((double)(now.QuadPart - start.QuadPart) * 1000000.0 / (double)frequency.QuadPart);
}

static void work(DWORD us)
{
    DWORD from = micros();
    while (micros() - from < us)
        ;
}

/* Never without a section: it takes the next before it leaves the last. */
static DWORD WINAPI hand_over_hand(void *p)
{
    DWORD us = (DWORD)p;
    EnterCriticalSection(&first);
    while (!stop) {
        EnterCriticalSection(&second);
        work(us);
        LeaveCriticalSection(&first);
        EnterCriticalSection(&first);
        work(us);
        LeaveCriticalSection(&second);
        rounds++;
    }
    LeaveCriticalSection(&first);
    return 0;
}

static DWORD WINAPI follower(void *p)
{
    (void)p;
    while (!stop) {
        EnterCriticalSection(&first);
        LeaveCriticalSection(&first);
        work(1000);
        EnterCriticalSection(&second);
        LeaveCriticalSection(&second);
        work(1000);
    }
    return 0;
}

/* The main thread is the one that is ready all the time. */
static void two_sections(DWORD us)
{
    HANDLE t[2];
    DWORD id, from, last, now, longest = 0, ran = 0;
    stop = 0;
    rounds = 0;
    t[0] = CreateThread(NULL, 0, hand_over_hand, (void *)us, CREATE_SUSPENDED, &id);
    t[1] = CreateThread(NULL, 0, follower, NULL, CREATE_SUSPENDED, &id);
    SetThreadPriority(t[1], 1);
    ResumeThread(t[0]);
    ResumeThread(t[1]);
    from = last = micros();
    do {
        now = micros();
        if (now - last > longest)
            longest = now - last;
        if (now - last < 100)
            ran += now - last;
        last = now;
    } while (now - from < 5000000);
    stop = 1;
    WaitForMultipleObjects(2, t, TRUE, 10000);
    CloseHandle(t[0]);
    CloseHandle(t[1]);
    line("two sections, held %lu us each: the main thread, always ready, ran %lu of %lu ms, longest %lu ms without; %lu rounds",
         us, ran / 1000, (now - from) / 1000, longest / 1000, rounds);
}

void start(void) __asm__("_start");
void start(void)
{
    static const int priorities[5] = {-1, 0, 1, 2, 15};
    int a, b;
    CreateDirectoryA("C:\\PRB", NULL);
    out = CreateFileA("C:\\PRB\\PRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL, CREATE_ALWAYS, 0, NULL);
    InitializeCriticalSection(&section);
    line("Critical sections: a waiting thread and the priority of the one that leaves");
    for (a = 0; a < 5; a++)
        for (b = 0; b < 5; b++)
            at_once(priorities[a], priorities[b]);
    InitializeCriticalSection(&first);
    InitializeCriticalSection(&second);
    two_sections(10);
    two_sections(100);
    two_sections(1000);
    line("done");
    CloseHandle(out);
    ExitProcess(0);
}
