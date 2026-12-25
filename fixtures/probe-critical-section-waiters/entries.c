/* How often a thread that leaves a critical section and enters it again
 * without a pause gets in, beside one or two others that sleep 1 ms each
 * time. Logs to C:\PRB\PRB.TXT, ending with "done". No C runtime. */
#include <windows.h>

static HANDLE out;
static char text[512];
static CRITICAL_SECTION section;
static volatile int stop;
static volatile DWORD entries[3];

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

/* Thread 2 is the one that doesn't sleep. */
static DWORD WINAPI enters(void *p)
{
    int me = (int)p;
    while (!stop) {
        EnterCriticalSection(&section);
        entries[me]++;
        LeaveCriticalSection(&section);
        if (me != 2)
            Sleep(1);
    }
    return 0;
}

/* Thread 0 stays out where there are two. `later`: a pause before they
 * start, since the numbers depend on where in a turn they do. */
static void count(int threads, const int *priority, int main_spins, int later)
{
    HANDLE t[3];
    DWORD id, from;
    int i, first = 3 - threads;
    stop = 0;
    Sleep(later);
    for (i = 0; i < 3; i++)
        entries[i] = 0;
    for (i = first; i < 3; i++) {
        t[i] = CreateThread(NULL, 0, enters, (void *)i, CREATE_SUSPENDED, &id);
        SetThreadPriority(t[i], priority[i]);
    }
    for (i = first; i < 3; i++)
        ResumeThread(t[i]);
    from = GetTickCount();
    if (main_spins)
        while (GetTickCount() - from < 2000)
            ;
    else
        Sleep(2000);
    stop = 1;
    from = GetTickCount() - from;
    WaitForMultipleObjects(threads, t + first, TRUE, 10000);
    line("the main thread %s, %d threads, priorities %d %d %d, started %d ms later: entries %lu %lu %lu, over after %lu ms",
         main_spins ? "spins" : "sleeps", threads, priority[0], priority[1], priority[2], later, entries[0],
         entries[1], entries[2], from);
    for (i = first; i < 3; i++)
        CloseHandle(t[i]);
}

void start(void) __asm__("_start");
void start(void)
{
    static const int equal[3] = {0, 0, 0}, mixed[3] = {2, 15, 1};
    static const int later[6] = {1, 4, 7, 13, 18, 29};
    int spins, i;
    CreateDirectoryA("C:\\PRB", NULL);
    out = CreateFileA("C:\\PRB\\PRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL, CREATE_ALWAYS, 0, NULL);
    InitializeCriticalSection(&section);
    line("Critical sections: entries of a thread that doesn't pause");
    for (spins = 1; spins >= 0; spins--) {
        for (i = 0; i < 6; i++)
            count(3, equal, spins, later[i]);
        for (i = 0; i < 3; i++)
            count(2, equal, spins, later[i]);
        for (i = 0; i < 3; i++)
            count(3, mixed, spins, later[i]);
    }
    line("done");
    CloseHandle(out);
    ExitProcess(0);
}
