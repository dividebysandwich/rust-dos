/* Whether a thread is kept out for long by others that enter a critical
 * section again and again. Each thread runs a loop for 10 s: enter, hold
 * the section, leave, work outside it, sleep. The log has how often each
 * went round and its longest time for one round. Logs to C:\PRB\PRB.TXT,
 * ending with "done". No C runtime. */
#include <windows.h>

static HANDLE out;
static char text[512];
static CRITICAL_SECTION section;
static DWORD per_ms;

static DWORD now(void)
{
    /* In units of 64 cycles, so that it doesn't wrap within a case. */
    DWORD low, high;
    __asm__ __volatile__("rdtsc" : "=a"(low), "=d"(high));
    return high << 26 | low >> 6;
}

static DWORD us(DWORD ticks)
{
    return ticks / per_ms * 1000 + ticks % per_ms * 1000 / per_ms;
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
    per_ms = (now() - start) / (GetTickCount() - from);
    if (!per_ms)
        per_ms = 1;
    line("time stamp counter: %d per microsecond", per_ms * 64 / 1000);
}

static void spin_us(DWORD time)
{
    DWORD start = now();
    while (us(now() - start) < time)
        ;
}

struct job {
    int priority, uses, hold, outside, sleep;
};
static struct job jobs[4];
static volatile int stop;
static volatile DWORD rounds[4], longest[4], longest_wait[4], begun[4];

static DWORD WINAPI worker(void *p)
{
    int me = (int)p;
    struct job j = jobs[me];
    DWORD from = GetTickCount();
    begun[me] = now();
    while (!stop) {
        DWORD time;
        if (j.uses) {
            DWORD asked = now();
            EnterCriticalSection(&section);
            time = us(now() - asked);
            if (time > longest_wait[me])
                longest_wait[me] = time;
            if (j.hold)
                spin_us(j.hold);
            LeaveCriticalSection(&section);
        }
        if (j.outside)
            spin_us(j.outside);
        if (j.sleep)
            Sleep(j.sleep);
        time = us(now() - begun[me]);
        begun[me] = now();
        if (time > longest[me])
            longest[me] = time;
        rounds[me]++;
        /* In case the main thread doesn't get to run and end it. */
        if (!(rounds[me] & 255) && GetTickCount() - from > 14000)
            break;
    }
    return 0;
}

static void mix(int n, struct job a, struct job b, struct job c, struct job d)
{
    HANDLE t[4];
    DWORD id, end, open[4], count[4], round[4], wait[4];
    int i;
    jobs[0] = a;
    jobs[1] = b;
    jobs[2] = c;
    jobs[3] = d;
    stop = 0;
    SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
    for (i = 0; i < n; i++) {
        rounds[i] = longest[i] = longest_wait[i] = 0;
        t[i] = CreateThread(NULL, 0, worker, (void *)i, CREATE_SUSPENDED, &id);
        SetThreadPriority(t[i], jobs[i].priority);
        begun[i] = now();
    }
    for (i = 0; i < n; i++)
        ResumeThread(t[i]);
    Sleep(10000);
    stop = 1;
    /* Before a line is written, which lets the others go on. A round that
     * hasn't ended counts too. */
    end = now();
    for (i = 0; i < n; i++) {
        DWORD from = begun[i];
        open[i] = (int)(end - from) > 0 ? us(end - from) : 0;
        count[i] = rounds[i];
        round[i] = longest[i];
        wait[i] = longest_wait[i];
    }
    line("%d threads", n);
    for (i = 0; i < n; i++) {
        line("  priority %d%s, holds %d us, works %d us, sleeps %d ms: %u rounds, longest round %u us, longest wait %u us%s",
             jobs[i].priority, jobs[i].uses ? "" : " (without the section)", jobs[i].hold, jobs[i].outside,
             jobs[i].sleep, count[i], open[i] > round[i] ? open[i] : round[i], wait[i],
             open[i] > round[i] ? " (its last round was still open)" : "");
    }
    SetThreadPriority(GetCurrentThread(), 0);
    WaitForMultipleObjects(n, t, TRUE, 30000);
    for (i = 0; i < n; i++)
        CloseHandle(t[i]);
}

void start(void) __asm__("_start");
void start(void)
{
#define J(...) (struct job){__VA_ARGS__}
    const struct job none = {0};
    CreateDirectoryA("C:\\PRB", NULL);
    out = CreateFileA("C:\\PRB\\PRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL, CREATE_ALWAYS, 0, NULL);
    InitializeCriticalSection(&section);
    line("Critical sections: the longest time for one round");
    calibrate();
    /* Four priorities, with a pause and without. */
    mix(4, J(0, 1, 1000, 0, 0), J(1, 1, 1000, 0, 0), J(1, 1, 1000, 0, 0), J(2, 1, 1000, 0, 0));
    mix(4, J(0, 1, 1000, 1000, 0), J(1, 1, 1000, 1000, 0), J(1, 1, 1000, 1000, 0), J(2, 1, 1000, 1000, 0));
    mix(4, J(0, 1, 1000, 0, 1), J(1, 1, 1000, 0, 1), J(2, 1, 1000, 0, 1), J(15, 1, 1000, 0, 1));
    mix(4, J(0, 1, 100, 100, 0), J(1, 1, 100, 100, 1), J(2, 1, 100, 100, 1), J(15, 1, 100, 100, 1));
    /* Two higher threads that hand it round without a pause. */
    mix(3, J(0, 1, 1000, 0, 0), J(1, 1, 1000, 0, 0), J(1, 1, 1000, 0, 0), none);
    mix(3, J(0, 0, 0, 100, 0), J(1, 1, 1000, 0, 0), J(1, 1, 1000, 0, 0), none);
    mix(3, J(0, 0, 0, 100, 0), J(1, 1, 1000, 0, 0), J(2, 1, 1000, 0, 0), none);
    /* The same, with work outside the section. */
    mix(3, J(0, 1, 50, 0, 0), J(1, 1, 50, 500, 0), J(1, 1, 50, 500, 0), none);
    mix(3, J(0, 1, 10, 0, 0), J(1, 1, 10, 1000, 0), J(1, 1, 10, 1000, 0), none);
    mix(3, J(0, 1, 0, 0, 0), J(1, 1, 0, 1000, 0), J(1, 1, 0, 1000, 0), none);
    line("done");
    CloseHandle(out);
    ExitProcess(0);
}
