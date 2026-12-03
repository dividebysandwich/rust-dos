/* K32PRB.EXE: what Windows 98 SE's KERNEL32 does in
   IsProcessorFeaturePresent, SetThreadExecutionState, QueueUserAPC and
   PeekNamedPipe (issue 2829). Writes K32PRB0.TXT next to itself
   (K32PRB1.TXT to K32PRB3.TXT with an argument, see bad_handle). Built
   without the C runtime (build.cmd). */
#include <windows.h>
#include <intrin.h>

static HANDLE log;

/* Each line goes to the file as it is made, so a crash keeps those before. */
static void put(const char *fmt, ...)
{
    char line[1024];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}


static void fill(void *p, int n, int c)
{
    volatile char *b = (volatile char *)p;
    while (n--) *b++ = (char)c;
}

/* ---- QueueUserAPC ---- */
static volatile LONG apc_count;
static volatile DWORD apc_param, apc_thread;

static VOID CALLBACK apc(ULONG_PTR param)
{
    apc_count++;
    apc_param = (DWORD)param;
    apc_thread = GetCurrentThreadId();
}

static volatile DWORD th_sleep, th_count, th_es, th_es_err, th_id;

static DWORD WINAPI waiter(LPVOID unused)
{
    th_id = GetCurrentThreadId();
    SetLastError(0x1234);
    th_es = SetThreadExecutionState(ES_CONTINUOUS);
    th_es_err = GetLastError();
    th_sleep = SleepEx(5000, TRUE);
    th_count = apc_count;
    return 0;
}

static volatile LONG go;
static volatile DWORD busy_sleep, busy_count1, busy_alert, busy_count2;

/* Busy while the APC is queued, then a wait that isn't alertable, then
   one that is. */
static DWORD WINAPI busy(LPVOID unused)
{
    while (!go)
        ;
    busy_sleep = SleepEx(100, FALSE);
    busy_count1 = apc_count;
    busy_alert = SleepEx(0, TRUE);
    busy_count2 = apc_count;
    return 0;
}

static void apcs(void)
{
    HANDLE h, ev;
    DWORD r, id;

    put("[QueueUserAPC] main thread id %08lX\r\n", GetCurrentThreadId());
    SetLastError(0x1234);
    r = QueueUserAPC(apc, GetCurrentThread(), 11);
    put("queue to GetCurrentThread(): ret %lu err %lu count %ld\r\n", r, GetLastError(), apc_count);
    r = SleepEx(50, FALSE);
    put("SleepEx(50, FALSE): ret %lX count %ld\r\n", r, apc_count);
    ev = CreateEventA(0, TRUE, FALSE, 0);
    r = WaitForSingleObject(ev, 50);
    put("WaitForSingleObject(event, 50): ret %lX count %ld\r\n", r, apc_count);
    r = WaitForSingleObjectEx(ev, 50, TRUE);
    put("WaitForSingleObjectEx(event, 50, TRUE): ret %lX count %ld param %lu thread %08lX\r\n",
        r, apc_count, apc_param, apc_thread);
    r = SleepEx(50, TRUE);
    put("SleepEx(50, TRUE) with none queued: ret %lX count %ld\r\n", r, apc_count);

    apc_count = 0;
    QueueUserAPC(apc, GetCurrentThread(), 21);
    QueueUserAPC(apc, GetCurrentThread(), 22);
    r = SleepEx(0, TRUE);
    put("two queued, SleepEx(0, TRUE): ret %lX count %ld last param %lu\r\n", r, apc_count, apc_param);

    apc_count = 0;
    QueueUserAPC(apc, GetCurrentThread(), 31);
    r = SleepEx(INFINITE, TRUE);
    put("one queued, SleepEx(INFINITE, TRUE): ret %lX count %ld\r\n", r, apc_count);

    apc_count = 0;
    QueueUserAPC(apc, GetCurrentThread(), 41);
    SetEvent(ev);
    r = WaitForSingleObjectEx(ev, 50, TRUE);
    put("one queued, signalled event, WaitForSingleObjectEx(TRUE): ret %lX count %ld\r\n", r, apc_count);
    r = SleepEx(0, TRUE);
    put("then SleepEx(0, TRUE): ret %lX count %ld\r\n", r, apc_count);
    ResetEvent(ev);

    apc_count = 0;
    QueueUserAPC(apc, GetCurrentThread(), 51);
    r = WaitForMultipleObjectsEx(1, &ev, FALSE, 50, TRUE);
    put("one queued, WaitForMultipleObjectsEx(TRUE): ret %lX count %ld\r\n", r, apc_count);

    apc_count = 0;
    h = CreateThread(0, 0, waiter, 0, 0, &id);
    Sleep(300);
    SetLastError(0x1234);
    r = QueueUserAPC(apc, h, 61);
    put("queue to a thread in SleepEx(5000, TRUE): ret %lu err %lu\r\n", r, GetLastError());
    WaitForSingleObject(h, 10000);
    put("thread: SleepEx ret %lX, count then %lu, param %lu, ran on %s\r\n", th_sleep, th_count,
        apc_param, apc_thread == th_id ? "that thread" : "another thread");
    put("thread: first SetThreadExecutionState(ES_CONTINUOUS) ret %08lX err %lu\r\n", th_es, th_es_err);
    SetLastError(0x1234);
    r = QueueUserAPC(apc, h, 71);
    put("queue to the ended thread: ret %lu err %lu\r\n", r, GetLastError());
    CloseHandle(h);
    SetLastError(0x1234);
    r = SetThreadExecutionState(ES_CONTINUOUS);
    put("main: SetThreadExecutionState(ES_CONTINUOUS) after the thread: ret %08lX err %lu\r\n",
        r, GetLastError());

    apc_count = 0;
    h = CreateThread(0, 0, busy, 0, 0, &id);
    Sleep(50);
    r = QueueUserAPC(apc, h, 101);
    put("queue to a busy thread: ret %s\r\n", r ? "nonzero" : "0");
    go = 1;
    WaitForSingleObject(h, 10000);
    put("busy thread: SleepEx(100, FALSE) ret %lX count %lu, then SleepEx(0, TRUE) ret %lX "
        "count %lu\r\n", busy_sleep, busy_count1, busy_alert, busy_count2);
    CloseHandle(h);
    CloseHandle(ev);
}

/* Run with an argument: the handle QueueUserAPC gets last (1 NULL, 2
   1234h, 3 an event's), which may fault, so the log says the call before
   it. */
static void bad_handle(char which)
{
    HANDLE h = which == '1' ? 0 : which == '2' ? (HANDLE)0x1234 : CreateEventA(0, 0, 0, 0);
    DWORD r;

    put("[QueueUserAPC to bad handle %08lX] calling\r\n", (DWORD)h);
    SetLastError(0x1234);
    r = QueueUserAPC(apc, h, 91);
    put("ret %lu err %lu\r\n", r, GetLastError());
}

/* ---- IsProcessorFeaturePresent ---- */
static void features(void)
{
    int regs[4];
    DWORD f, r;
    SYSTEM_INFO si;

    __cpuid(regs, 1);
    put("[IsProcessorFeaturePresent] CPUID 1: eax %08lX edx %08lX ecx %08lX\r\n",
        regs[0], regs[3], regs[2]);
    __cpuid(regs, 0x80000000);
    put("CPUID 80000000h: eax %08lX\r\n", regs[0]);
    if ((DWORD)regs[0] >= 0x80000001) {
        __cpuid(regs, 0x80000001);
        put("CPUID 80000001h: edx %08lX\r\n", regs[3]);
    }
    GetSystemInfo(&si);
    put("GetSystemInfo: type %lu level %u revision %04X\r\n", si.dwProcessorType,
        si.wProcessorLevel, si.wProcessorRevision);
    for (f = 0; f < 32; f++) {
        SetLastError(0x1234);
        r = IsProcessorFeaturePresent(f);
        put("feature %2lu: %lu err %lu\r\n", f, r, GetLastError());
    }
    SetLastError(0x1234);
    r = IsProcessorFeaturePresent(64);
    put("feature 64: %lu err %lu\r\n", r, GetLastError());
    SetLastError(0x1234);
    r = IsProcessorFeaturePresent(0xFFFFFFFF);
    put("feature FFFFFFFFh: %lu err %lu\r\n", r, GetLastError());
}

/* ---- SetThreadExecutionState ---- */
static void execution_state(void)
{
    static const DWORD flags[] = {
        ES_SYSTEM_REQUIRED, ES_DISPLAY_REQUIRED, ES_USER_PRESENT, ES_CONTINUOUS,
        ES_CONTINUOUS | ES_SYSTEM_REQUIRED, ES_SYSTEM_REQUIRED, 0,
        ES_CONTINUOUS | ES_DISPLAY_REQUIRED, ES_CONTINUOUS | ES_USER_PRESENT,
        ES_CONTINUOUS, 8, 0x40000000, ES_CONTINUOUS | 0x40000000, 0x80000003,
        0xFFFFFFFF, 0, ES_CONTINUOUS, 0x80000003,
    };
    int i;
    DWORD r;

    put("[SetThreadExecutionState]\r\n");
    for (i = 0; i < sizeof flags / sizeof flags[0]; i++) {
        SetLastError(0x1234);
        r = SetThreadExecutionState(flags[i]);
        put("flags %08lX: ret %08lX err %lu\r\n", flags[i], r, GetLastError());
    }
}

/* ---- PeekNamedPipe ---- */
static void peek(const char *what, HANDLE h, DWORD size, int nulls)
{
    char buf[17];
    DWORD rd = 0xCCCCCCCC, av = 0xCCCCCCCC, left = 0xCCCCCCCC;
    BOOL r;
    int i;

    fill(buf, 16, '.');
    buf[16] = 0;
    SetLastError(0x1234);
    if (nulls)
        r = PeekNamedPipe(h, size ? buf : 0, size, 0, &av, 0);
    else
        r = PeekNamedPipe(h, buf, size, &rd, &av, &left);
    put("%s: ret %d err %lu read %08lX avail %08lX left %08lX buf \"", what, r, GetLastError(),
        rd, av, left);
    for (i = 0; i < 16; i++)
        put("%c", buf[i] >= ' ' && buf[i] < 127 ? buf[i] : '?');
    put("\"\r\n");
}

static void pipes(void)
{
    HANDLE r, w, f, ev;
    DWORD n;
    char buf[16], name[MAX_PATH];
    BOOL ok;

    put("[PeekNamedPipe]\r\n");
    SetLastError(0x1234);
    ok = CreatePipe(&r, &w, 0, 0);
    put("CreatePipe: ret %d err %lu read %08lX write %08lX type %lu\r\n", ok, GetLastError(),
        (DWORD)r, (DWORD)w, GetFileType(r));
    peek("empty, 16", r, 16, 0);
    peek("empty, 0", r, 0, 0);
    WriteFile(w, "HELLO", 5, &n, 0);
    put("wrote %lu\r\n", n);
    peek("HELLO, 16", r, 16, 0);
    peek("HELLO, 2", r, 2, 0);
    peek("HELLO, 0", r, 0, 0);
    peek("HELLO, 16, NULL counts", r, 16, 1);
    peek("HELLO, NULL buffer", r, 0, 1);
    ReadFile(r, buf, 2, &n, 0);
    put("read %lu\r\n", n);
    peek("LLO, 16", r, 16, 0);
    WriteFile(w, "AB", 2, &n, 0);
    WriteFile(w, "CDE", 3, &n, 0);
    peek("LLO AB CDE, 16", r, 16, 0);
    peek("write end, 16", w, 16, 0);
    CloseHandle(w);
    peek("writer closed, data left, 16", r, 16, 0);
    ReadFile(r, buf, 16, &n, 0);
    put("read %lu\r\n", n);
    peek("writer closed, empty, 16", r, 16, 0);
    CloseHandle(r);

    GetModuleFileNameA(0, name, sizeof name);
    f = CreateFileA(name, GENERIC_READ, FILE_SHARE_READ, 0, OPEN_EXISTING, 0, 0);
    peek("a disk file, 16", f, 16, 0);
    CloseHandle(f);
    f = GetStdHandle(STD_INPUT_HANDLE);
    put("std input %08lX type %lu\r\n", (DWORD)f, GetFileType(f));
    peek("std input, 16", f, 16, 0);
    ev = CreateEventA(0, TRUE, FALSE, 0);
    peek("an event, 16", ev, 16, 0);
    CloseHandle(ev);
    ev = CreateMutexA(0, FALSE, 0);
    peek("a mutex, 16", ev, 16, 0);
    CloseHandle(ev);
    ev = CreateSemaphoreA(0, 1, 1, 0);
    peek("a semaphore, 16", ev, 16, 0);
    CloseHandle(ev);
    ev = CreateFileMappingA(INVALID_HANDLE_VALUE, 0, PAGE_READWRITE, 0, 4096, 0);
    peek("a file mapping, 16", ev, 16, 0);
    CloseHandle(ev);
    peek("GetCurrentThread(), 16", GetCurrentThread(), 16, 0);
    peek("GetCurrentProcess(), 16", GetCurrentProcess(), 16, 0);
    peek("handle 1234h, 16", (HANDLE)0x1234, 16, 0);
    peek("NULL, 16", 0, 16, 0);
    peek("INVALID_HANDLE_VALUE, 16", INVALID_HANDLE_VALUE, 16, 0);
}

void __stdcall start(void)
{
    char name[MAX_PATH], *arg = GetCommandLineA(), which;
    int i, slash = 0;

    /* The last character of the command line, the argument if any. */
    which = arg[lstrlenA(arg) - 1];

    /* K32PRB0.TXT next to K32PRB.EXE, K32PRB1.TXT to K32PRB3.TXT
       with an argument. */
    GetModuleFileNameA(0, name, sizeof name);
    for (i = 0; name[i]; i++)
        if (name[i] == '\\')
            slash = i;
    if (which < '1' || which > '3')
        which = '0';
    lstrcpyA(name + slash + 1, "K32PRB0.TXT");
    name[slash + 7] = which;
    log = CreateFileA(name, GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    put("K32PRB: GetVersion %08lX\r\n", GetVersion());
    if (which != '0') {
        bad_handle(which);
    } else {
        features();
        execution_state();
        pipes();
        apcs();
    }
    put("end\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
