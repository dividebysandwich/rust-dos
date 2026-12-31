#include <windows.h>

static CONTEXT context;
static volatile LONG entered;

static void report(DWORD failed) {
    HANDLE out;
    DWORD size, written;
    char text[96];

    out = CreateFileA("C:\\MOVE.TXT", GENERIC_WRITE, 0, NULL,
                      CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (out == INVALID_HANDLE_VALUE) ExitProcess(1);
    size = wsprintfA(text, "entered=%ld exception=%lu\r\ndone\r\n",
                     entered, failed);
    WriteFile(out, text, size, &written, NULL);
    CloseHandle(out);
    ExitProcess(0);
}

static LONG WINAPI failed(EXCEPTION_POINTERS *info) {
    report(1);
    return EXCEPTION_EXECUTE_HANDLER;
}

static DWORD WINAPI worker(void *arg) {
    entered = 1;
    return 0;
}

void start(void) {
    DWORD tid;
    HANDLE thread;

    SetErrorMode(SEM_NOGPFAULTERRORBOX);
    SetUnhandledExceptionFilter(failed);
    thread = CreateThread(NULL, 0x3000, worker, NULL, CREATE_SUSPENDED, &tid);
    if (!thread) ExitProcess(2);
    context.ContextFlags = CONTEXT_CONTROL;
    if (!GetThreadContext(thread, &context)) ExitProcess(3);
    if ((context.Esp & 4095) < 128) ExitProcess(4);
    context.Esp -= 32;
    if (!SetThreadContext(thread, &context)) ExitProcess(5);
    if (ResumeThread(thread) != 1) ExitProcess(6);
    if (WaitForSingleObject(thread, 5000) != WAIT_OBJECT_0) ExitProcess(7);
    report(0);
}
