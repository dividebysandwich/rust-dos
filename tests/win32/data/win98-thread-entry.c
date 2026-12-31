#include <windows.h>

static DWORD top;
static DWORD received;
static CONTEXT context;

/* Measure before any prologue. Return the distance through the normal
   thread exit path and record the parameter separately. */
__declspec(naked) static DWORD WINAPI measure(void *arg) {
    __asm {
        mov eax, fs:[4]
        mov top, eax
        sub eax, esp
        mov edx, [esp+4]
        mov received, edx
        ret 4
    }
}

void start(void) {
    static const DWORD sizes[] = {0, 0x3000, 0x200000};
    HANDLE out, thread;
    DWORD i, flags, tid, distance, written, size, requested, before;
    char text[128];

    out = CreateFileA("C:\\THREAD.TXT", GENERIC_WRITE, 0, NULL,
                      CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (out == INVALID_HANDLE_VALUE) ExitProcess(1);
    for (i = 0; i < 4; ++i) {
        requested = i < 3 ? sizes[i] : 0x3000;
        flags = i < 3 ? 0 : CREATE_SUSPENDED;
        for (; flags <= CREATE_SUSPENDED; flags += CREATE_SUSPENDED) {
            thread = CreateThread(NULL, requested, measure, (void *)12345,
                                  flags, &tid);
            if (!thread) ExitProcess(2);
            if (flags) {
                context.ContextFlags = CONTEXT_CONTROL | CONTEXT_INTEGER;
                if (!GetThreadContext(thread, &context)) ExitProcess(3);
                before = context.Esp;
                if (i == 3) {
                    context.ContextFlags = CONTEXT_INTEGER;
                    context.Ebx = 23456;
                    if (!SetThreadContext(thread, &context)) ExitProcess(7);
                }
                if (ResumeThread(thread) != 1) ExitProcess(4);
            }
            if (WaitForSingleObject(thread, INFINITE) != WAIT_OBJECT_0 ||
                !GetExitCodeThread(thread, &distance)) ExitProcess(5);
            CloseHandle(thread);
            size = wsprintfA(text,
                "size=%lu flags=%lu change=%s suspended=%lu entry=%lu arg=%lu\r\n",
                requested, flags, i == 3 ? "ebx" : "none",
                flags ? top - before : 0, distance, received);
            if (!WriteFile(out, text, size, &written, NULL) || written != size)
                ExitProcess(6);
        }
    }
    WriteFile(out, "done\r\n", 6, &written, NULL);
    CloseHandle(out);
    ExitProcess(0);
}
