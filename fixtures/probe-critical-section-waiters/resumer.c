/* The first thread that waits for a critical section is suspended when the
 * section is left, and only the second one, behind it, resumes it, once it
 * is in. Logs to C:\PRB\PRB.TXT, ending with "done". No C runtime. */
#include <windows.h>

static HANDLE out;
static char text[512];
static CRITICAL_SECTION section;
static HANDLE stopped;
static volatile LONG order_at;
static volatile int order[2];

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

static DWORD WINAPI waits_first(void *p)
{
    (void)p;
    Sleep(50);
    EnterCriticalSection(&section);
    order[order_at++] = 1;
    LeaveCriticalSection(&section);
    return 0;
}

static DWORD WINAPI resumes_it(void *p)
{
    (void)p;
    Sleep(150);
    EnterCriticalSection(&section);
    order[order_at++] = 2;
    ResumeThread(stopped);
    LeaveCriticalSection(&section);
    return 0;
}

static void round(int suspended_is_made_first, int priority)
{
    HANDLE t[2];
    DWORD id, ended;
    int alone;
    order_at = 0;
    order[0] = order[1] = 0;
    EnterCriticalSection(&section);
    if (suspended_is_made_first) {
        t[0] = CreateThread(NULL, 0, waits_first, NULL, CREATE_SUSPENDED, &id);
        t[1] = CreateThread(NULL, 0, resumes_it, NULL, CREATE_SUSPENDED, &id);
    } else {
        t[1] = CreateThread(NULL, 0, resumes_it, NULL, CREATE_SUSPENDED, &id);
        t[0] = CreateThread(NULL, 0, waits_first, NULL, CREATE_SUSPENDED, &id);
    }
    stopped = t[0];
    SetThreadPriority(t[0], priority);
    ResumeThread(t[0]);
    ResumeThread(t[1]);
    Sleep(100);
    SuspendThread(t[0]);
    Sleep(150);
    LeaveCriticalSection(&section);
    ended = WaitForMultipleObjects(2, t, TRUE, 3000);
    alone = order_at;
    if (ended == WAIT_TIMEOUT) {
        ResumeThread(t[0]);
        WaitForMultipleObjects(2, t, TRUE, 5000);
    }
    line("the suspended one of priority %d %s: %s, %d got in, order %d %d", priority,
         suspended_is_made_first ? "made first" : "made second",
         ended == WAIT_TIMEOUT ? "hangs until the main thread resumes it" : "both end", alone, order[0], order[1]);
    CloseHandle(t[0]);
    CloseHandle(t[1]);
}

void start(void) __asm__("_start");
void start(void)
{
    int i;
    CreateDirectoryA("C:\\PRB", NULL);
    out = CreateFileA("C:\\PRB\\PRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL, CREATE_ALWAYS, 0, NULL);
    InitializeCriticalSection(&section);
    line("Critical sections: the second waiting thread resumes the suspended first");
    for (i = 0; i < 3; i++) {
        round(1, 0);
        round(0, 0);
        round(1, 1);
        round(0, 1);
    }
    line("done");
    CloseHandle(out);
    ExitProcess(0);
}
