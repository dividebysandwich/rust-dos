#include <windows.h>

static DWORD top;
static CONTEXT context;

/* Measure before any prologue. Return the distance through the normal
   thread exit path, or zero if the parameter isn't where expected. */
__declspec(naked) static DWORD WINAPI measure(void *arg) {
    __asm {
        mov eax, fs:[4]
        mov top, eax
        sub eax, esp
        cmp dword ptr [esp+4], 12345
        je finished
        xor eax, eax
    finished:
        ret 4
    }
}

void start(void) {
    static const DWORD sizes[] = {0, 0x3000, 0x200000};
    HANDLE out, thread;
    DWORD i, flags, tid, distance, written, size;
    char text[128];

    out = CreateFileA("C:\\THREAD.TXT", GENERIC_WRITE, 0, NULL,
                      CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (out == INVALID_HANDLE_VALUE) ExitProcess(1);
    for (i = 0; i < 3; ++i) {
        for (flags = 0; flags <= CREATE_SUSPENDED; flags += CREATE_SUSPENDED) {
            thread = CreateThread(NULL, sizes[i], measure, (void *)12345,
                                  flags, &tid);
            if (!thread) ExitProcess(2);
            if (flags) {
                context.ContextFlags = CONTEXT_CONTROL;
                if (!GetThreadContext(thread, &context)) ExitProcess(3);
                if (ResumeThread(thread) != 1) ExitProcess(4);
            }
            if (WaitForSingleObject(thread, INFINITE) != WAIT_OBJECT_0 ||
                !GetExitCodeThread(thread, &distance)) ExitProcess(5);
            CloseHandle(thread);
            size = wsprintfA(text,
                "size=%lu flags=%lu suspended=%lu entry=%lu\r\n",
                sizes[i], flags, flags ? top - context.Esp : 0, distance);
            if (!WriteFile(out, text, size, &written, NULL) || written != size)
                ExitProcess(6);
        }
    }
    WriteFile(out, "done\r\n", 6, &written, NULL);
    CloseHandle(out);
    ExitProcess(0);
}
