#include <windows.h>

__declspec(dllimport) DWORD WINAPI depth(DWORD reason);
static DWORD distance, received;
static CONTEXT context;
static volatile LONG entered;

static void report(DWORD failed) {
    HANDLE out;
    DWORD size, written;
    char text[160];

    out = CreateFileA("C:\\MOVE.TXT", GENERIC_WRITE, 0, NULL,
                      CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (out == INVALID_HANDLE_VALUE) ExitProcess(1);
    size = wsprintfA(text,
        "entered=%ld exception=%lu entry=%lu arg=%lu attach=%lu detach=%lu\r\ndone\r\n",
        entered, failed, distance, received, depth(2), depth(3));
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

__declspec(naked) static DWORD WINAPI other(void *arg) {
    __asm {
        mov entered, 2
        mov eax, fs:[4]
        sub eax, esp
        mov distance, eax
        mov eax, [esp+4]
        mov received, eax
        xor eax, eax
        ret 4
    }
}

void start(void) {
    DWORD tid, i, *src, *dst;
    HANDLE thread;

    SetErrorMode(SEM_NOGPFAULTERRORBOX);
    SetUnhandledExceptionFilter(failed);
    thread = CreateThread(NULL, 0x3000, worker, (void *)12345, CREATE_SUSPENDED, &tid);
    if (!thread) ExitProcess(2);
    context.ContextFlags = CONTEXT_CONTROL;
    if (!GetThreadContext(thread, &context)) ExitProcess(3);
    if ((context.Esp & 4095) != 4096 - 72) ExitProcess(4);
    src = (DWORD *)context.Esp;
    if (src[15] != (DWORD)worker || src[16] != 12345) ExitProcess(8);
    dst = src - 32;
    for (i = 0; i < 18; ++i) dst[i] = src[i];
    dst[15] = (DWORD)other;
    dst[16] = 45678;
    context.Esp = (DWORD)dst;
    if (!SetThreadContext(thread, &context)) ExitProcess(5);
    if (ResumeThread(thread) != 1) ExitProcess(6);
    if (WaitForSingleObject(thread, 5000) != WAIT_OBJECT_0) ExitProcess(7);
    report(0);
}
