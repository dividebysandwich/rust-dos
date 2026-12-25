/* How long a thread keeps a critical section that it leaves and enters
 * again while others wait for it, and how long the next owner takes to run
 * after the one that left stops. Times come from the processor's time
 * stamp counter. Logs to C:\PRB\PRB.TXT, ending with "done". No C
 * runtime. */
#include <windows.h>

static HANDLE out;
static char text[512];
static CRITICAL_SECTION section;
static DWORD per_us;

static DWORD now(void)
{
    DWORD low;
    __asm__ __volatile__("rdtsc" : "=a"(low) : : "edx");
    return low;
}

static DWORD us(DWORD ticks)
{
    return ticks / per_us;
}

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

static void calibrate(void)
{
    DWORD t = GetTickCount(), start, from;
    while (GetTickCount() == t)
        ;
    from = GetTickCount();
    start = now();
    while (GetTickCount() - from < 1000)
        ;
    per_us = (now() - start) / ((GetTickCount() - from) * 1000);
    if (!per_us)
        per_us = 1;
    line("time stamp counter: %d per microsecond", per_us);
}

static void spin_us(DWORD time)
{
    DWORD start = now();
    while (us(now() - start) < time)
        ;
}

static void sort(DWORD *v, int n)
{
    int i, j;
    for (i = 1; i < n; i++) {
        DWORD x = v[i];
        for (j = i; j > 0 && v[j - 1] > x; j--)
            v[j] = v[j - 1];
        v[j] = x;
    }
}

/* 1: threads that enter and leave the section again and again. A run is
 * the entries that one thread makes in a row. */
#define RUNS 30000
static volatile int stop, last;
static volatile int run_count;
static DWORD run_start[RUNS + 1];
static BYTE run_thread[RUNS + 1];
static DWORD run_entries[RUNS + 1];
static volatile DWORD entries[4], longest[4];
static int sleeps[4];

static DWORD WINAPI looper(void *p)
{
    int me = (int)p;
    DWORD begun = GetTickCount();
    while (!stop) {
        DWORD asked = now(), waited;
        EnterCriticalSection(&section);
        waited = us(now() - asked);
        if (waited > longest[me])
            longest[me] = waited;
        entries[me]++;
        if (last != me && run_count < RUNS) {
            last = me;
            run_start[run_count] = now();
            run_thread[run_count] = me;
            run_entries[run_count] = 0;
            run_count++;
        }
        if (run_count < RUNS)
            run_entries[run_count - 1]++;
        LeaveCriticalSection(&section);
        /* In case the main thread doesn't get to run and end it. */
        if (!(entries[me] & 1023) && GetTickCount() - begun > 10000)
            break;
        if (sleeps[me])
            Sleep(sleeps[me]);
    }
    return 0;
}

/* `main_does`: 0 the main thread sleeps, 1 it spins at priority 0, 2 it
 * spins at priority -1. */
static void loops(int n, const int *priority, int others_sleep, int main_does)
{
    static const char *const what[3] = {"sleeps", "spins at 0", "spins at -1"};
    HANDLE t[4];
    DWORD id, from;
    int i, first_run, late, one = 0, bucket[6];
    stop = 0;
    last = -1;
    run_count = 0;
    for (i = 0; i < 6; i++)
        bucket[i] = 0;
    for (i = 0; i < n; i++) {
        entries[i] = longest[i] = 0;
        sleeps[i] = i ? others_sleep : 0;
        t[i] = CreateThread(NULL, 0, looper, (void *)i, CREATE_SUSPENDED, &id);
        SetThreadPriority(t[i], priority[i]);
    }
    /* Above them all until it has let them go. */
    SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
    for (i = 0; i < n; i++)
        ResumeThread(t[i]);
    /* When it sleeps it stays above them, or a thread of a higher priority
     * that never waits would keep it from ending the loop. */
    if (main_does)
        SetThreadPriority(GetCurrentThread(), main_does == 2 ? -1 : 0);
    from = GetTickCount();
    if (main_does)
        while (GetTickCount() - from < 2000)
            ;
    else
        Sleep(2000);
    late = GetTickCount() - from > 4000;
    stop = 1;
    SetThreadPriority(GetCurrentThread(), 0);
    WaitForMultipleObjects(n, t, TRUE, 20000);
    for (i = 0; i < n; i++)
        CloseHandle(t[i]);
    for (i = 0; i + 1 < run_count; i++) {
        DWORD time = us(run_start[i + 1] - run_start[i]);
        if (run_entries[i] == 1)
            one++;
        bucket[time < 100 ? 0 : time < 1000 ? 1 : time < 5000 ? 2 : time < 15000 ? 3 : time < 25000 ? 4 : 5]++;
    }
    line("loop: %d threads, priorities %d %d %d, others sleep %d ms, the main thread %s%s", n, priority[0],
         priority[1], n > 2 ? priority[2] : 0, others_sleep, what[main_does],
         late ? " (it came back late)" : "");
    line("  entries %u %u %u, longest wait %u %u %u us", entries[0], entries[1], n > 2 ? entries[2] : 0,
         longest[0], longest[1], n > 2 ? longest[2] : 0);
    line("  runs %d%s, of one entry %d, lasting under 0.1 ms %d, 1 ms %d, 5 ms %d, 15 ms %d, 25 ms %d, longer %d",
         run_count, run_count == RUNS ? " (the log is full)" : "", one, bucket[0], bucket[1], bucket[2],
         bucket[3], bucket[4], bucket[5]);
    text[0] = 0;
    first_run = run_count > 60 ? 40 : 0;
    for (i = first_run; i + 1 < run_count && i < first_run + 12; i++)
        wsprintfA(text + lstrlenA(text), " %d:%u/%u", run_thread[i], run_entries[i],
                  us(run_start[i + 1] - run_start[i]));
    lstrcatA(text, "\r\n");
    WriteFile(out, "  thread:entries/us", 19, &id, NULL);
    WriteFile(out, text, lstrlenA(text), &id, NULL);
}

/* 2: one thread leaves the section and enters it again while another has
 * waited for `age` ms. */
static volatile int first;
static int leaver_spins, leaver_age;

static DWORD WINAPI leaver(void *p)
{
    (void)p;
    EnterCriticalSection(&section);
    if (leaver_spins) {
        /* Let the waiter come: it can be of a lower priority. */
        Sleep(5);
        spin_us(leaver_age * 1000);
    } else {
        Sleep(leaver_age);
    }
    LeaveCriticalSection(&section);
    EnterCriticalSection(&section);
    if (!first)
        first = 1;
    LeaveCriticalSection(&section);
    return 0;
}

static DWORD WINAPI comes(void *p)
{
    (void)p;
    EnterCriticalSection(&section);
    if (!first)
        first = 2;
    LeaveCriticalSection(&section);
    return 0;
}

static void again(int priority, int spins, int age)
{
    int i, waiter_first = 0;
    DWORD id;
    leaver_spins = spins;
    leaver_age = age;
    for (i = 0; i < 20; i++) {
        HANDLE t[2];
        first = 0;
        t[0] = CreateThread(NULL, 0, leaver, NULL, CREATE_SUSPENDED, &id);
        t[1] = CreateThread(NULL, 0, comes, NULL, CREATE_SUSPENDED, &id);
        SetThreadPriority(t[0], priority);
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        ResumeThread(t[0]);
        Sleep(2);
        ResumeThread(t[1]);
        SetThreadPriority(GetCurrentThread(), 0);
        WaitForMultipleObjects(2, t, TRUE, 10000);
        if (first == 2)
            waiter_first++;
        CloseHandle(t[0]);
        CloseHandle(t[1]);
    }
    line("again: leaver of priority %d, %s for %d ms, waiter of priority 0: the waiter was in first %d of 20 times",
         priority, spins ? "ran" : "slept", age, waiter_first);
}

#define ROUNDS 16
/* 3: the one that leaves stops at once, while the main thread spins: how
 * long until the one that waited is in. */
static volatile DWORD left_at, in_at;
static HANDLE never, let_go;
static int by_sleep;

static DWORD WINAPI leaves_and_stops(void *p)
{
    (void)p;
    EnterCriticalSection(&section);
    if (by_sleep)
        Sleep(by_sleep);
    else
        WaitForSingleObject(let_go, INFINITE);
    left_at = now();
    LeaveCriticalSection(&section);
    WaitForSingleObject(never, 200);
    return 0;
}

static DWORD WINAPI gets_in(void *p)
{
    (void)p;
    EnterCriticalSection(&section);
    in_at = now();
    LeaveCriticalSection(&section);
    return 0;
}

/* `sleeps`: the leaver holds the section in a Sleep that ends while the
 * main thread spins, else in a wait for an event that it sets. */
static void next_owner(int a, int b, int spinner, int sleeps)
{
    static DWORD times[ROUNDS];
    int i;
    DWORD id;
    for (i = 0; i < ROUNDS; i++) {
        HANDLE t[2];
        DWORD from;
        in_at = left_at = 0;
        by_sleep = sleeps ? 90 + i : 0;
        t[0] = CreateThread(NULL, 0, leaves_and_stops, NULL, CREATE_SUSPENDED, &id);
        t[1] = CreateThread(NULL, 0, gets_in, NULL, CREATE_SUSPENDED, &id);
        SetThreadPriority(t[0], a);
        SetThreadPriority(t[1], b);
        ResumeThread(t[0]);
        Sleep(30);
        ResumeThread(t[1]);
        Sleep(30);
        SetThreadPriority(GetCurrentThread(), spinner);
        from = GetTickCount();
        while (GetTickCount() - from < 30)
            ;
        if (!sleeps) {
            spin_us(i * 1300);
            SetEvent(let_go);
        }
        from = GetTickCount();
        while (!in_at && GetTickCount() - from < 1000)
            ;
        SetThreadPriority(GetCurrentThread(), 0);
        WaitForMultipleObjects(2, t, TRUE, 10000);
        times[i] = us(in_at - left_at);
        CloseHandle(t[0]);
        CloseHandle(t[1]);
    }
    sort(times, ROUNDS);
    line("next owner: leaver of priority %d, woken by %s, stops, waiter of priority %d, the main thread spins at %d: in after "
         "%u us at the least, %u, %u, %u, %u at the most",
         a, sleeps ? "its Sleep" : "an event", b, spinner, times[0], times[ROUNDS / 4], times[ROUNDS / 2],
         times[ROUNDS * 3 / 4], times[ROUNDS - 1]);
}

void start(void) __asm__("_start");
void start(void)
{
    static const int equal[3] = {0, 0, 0}, ones[3] = {1, 1, 1}, two[3] = {2, 0, 0}, one[3] = {1, 0, 0};
    static const int mixed[3] = {0, 2, 15};
    int m, n, p, spins;
    CreateDirectoryA("C:\\PRB", NULL);
    out = CreateFileA("C:\\PRB\\PRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL, CREATE_ALWAYS, 0, NULL);
    InitializeCriticalSection(&section);
    never = CreateEventA(NULL, TRUE, FALSE, NULL);
    let_go = CreateEventA(NULL, FALSE, FALSE, NULL);
    line("Critical sections: runs of entries, and the next owner");
    calibrate();
    for (spins = 0; spins < 2; spins++) {
        next_owner(0, 0, 0, spins);
        next_owner(0, 0, -1, spins);
        next_owner(1, 1, 0, spins);
        next_owner(2, 1, 0, spins);
        next_owner(15, 2, 0, spins);
        next_owner(15, 1, -1, spins);
        next_owner(15, 0, 0, spins);
    }
    for (p = -1; p <= 2; p++)
        for (spins = 0; spins < 2; spins++) {
            again(p, spins, 10);
            again(p, spins, 50);
        }
    for (n = 2; n <= 3; n++)
        for (m = 0; m < 3; m++) {
            loops(n, equal, 0, m);
            loops(n, equal, 1, m);
        }
    loops(2, ones, 0, 1);
    loops(3, ones, 1, 1);
    loops(3, mixed, 1, 1);
    loops(2, one, 0, 0);
    loops(2, two, 0, 0);
    loops(2, two, 1, 0);
    line("done");
    CloseHandle(out);
    ExitProcess(0);
}
