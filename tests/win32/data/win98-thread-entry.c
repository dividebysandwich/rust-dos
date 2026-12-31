#include <windows.h>

__declspec(dllimport) DWORD WINAPI depth(DWORD reason);

__declspec(dllimport) void WINAPI arm(DWORD first, DWORD second);

static DWORD top, explicit_exit;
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
        cmp explicit_exit, 0
        je normal
        push eax
        call ExitThread
    normal:
        ret 4
    }
}

/* Two ordinary thread procedures with distinguishable return values. */
static DWORD WINAPI second_worker(void *arg) {
    __asm {
        mov eax, fs:[4]
        mov top, eax
    }
    received = (DWORD)arg;
    return 222;
}

void start(void) {
    static const DWORD sizes[] = {0, 0x3000, 0x200000};
    HANDLE out, thread;
    DWORD arg4, arg8, argpos, startpos, n;
    DWORD i, flags, tid, distance, written, size, requested, before, arg_present;
    volatile DWORD *future;
    DWORD (WINAPI *extra)(DWORD) = NULL;
    char *change;
    char text[220];

    out = CreateFileA("C:\\THREAD.TXT", GENERIC_WRITE, 0, NULL,
                      CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (out == INVALID_HANDLE_VALUE) ExitProcess(1);
    for (i = 0; i < 10; ++i) {
        requested = i < 3 ? sizes[i] : 0x3000;
        flags = i < 3 ? 0 : CREATE_SUSPENDED;
        for (; flags <= CREATE_SUSPENDED; flags += CREATE_SUSPENDED) {
            change = "none";
            if (i == 7) {
                change = "attach";
                arm((DWORD)measure, (DWORD)second_worker);
            }
            explicit_exit = i == 8;
            if (explicit_exit) change = "exit";
            if (i == 9) {
                HMODULE second = LoadLibraryA("EXTRA.DLL");
                if (!second) ExitProcess(10);
                extra = (DWORD (WINAPI *)(DWORD))
                    GetProcAddress(second, "_depth@4");
                if (!extra) ExitProcess(11);
                change = "two";
            }
            argpos = startpos = 0;
            arg4 = arg8 = arg_present = 0;
            thread = CreateThread(NULL, requested, measure, (void *)12345,
                                  flags, &tid);
            if (!thread) ExitProcess(2);
            if (flags) {
                context.ContextFlags = CONTEXT_CONTROL | CONTEXT_INTEGER;
                if (!GetThreadContext(thread, &context)) ExitProcess(3);
                before = context.Esp;
                /* The argument at entry is 24 bytes below the saved ESP.
                   Only check for our known argument, never record memory. */
                if ((before & 4095) < 24 || (before & 4095) > 4084) ExitProcess(8);
                /* Report only offsets of our own two inputs within the
                   initial frame. A zero result means no match. */
                for (n = 0; n < 72 && (before & 4095) + n <= 4092; n += 4) {
                    DWORD value = *(volatile DWORD *)(before + n);
                    if (value == 12345) argpos = 72 - n;
                    if (value == (DWORD)measure) startpos = 72 - n;
                }
                arg4 = *(volatile DWORD *)(before + 4) == 12345;
                arg8 = *(volatile DWORD *)(before + 8) == 12345;
                future = (volatile DWORD *)(before - 24);
                arg_present = *future == 12345;
                if (i == 3) {
                    change = "ebx";
                    context.ContextFlags = CONTEXT_INTEGER;
                    context.Ebx = 23456;
                    if (!SetThreadContext(thread, &context)) ExitProcess(7);
                    context.Ebx = 0;
                    if (!GetThreadContext(thread, &context)) ExitProcess(9);
                    if (context.Ebx != 23456) change = "ebx-unconfirmed";
                }
                if (i == 4 || i == 7) {
                    if (i == 4) change = "slot";
                    *future = 34567;
                }
                if (i == 5) {
                    change = "eax";
                    context.ContextFlags = CONTEXT_INTEGER;
                    context.Eax = (DWORD)second_worker;
                    if (!SetThreadContext(thread, &context)) ExitProcess(12);
                    context.Eax = 0;
                    if (!GetThreadContext(thread, &context)) ExitProcess(13);
                    if (context.Eax != (DWORD)second_worker)
                        change = "eax-unconfirmed";
                }
                if (i == 6) {
                    /* Only replace this probe's own two inputs after
                       verifying both in this suspended thread. */
                    if (argpos != 8 || startpos != 12) ExitProcess(14);
                    change = "inputs";
                    *(volatile DWORD *)(before + 60) = (DWORD)second_worker;
                    *(volatile DWORD *)(before + 64) = 45678;
                }
                if (ResumeThread(thread) != 1) ExitProcess(4);
            }
            if (WaitForSingleObject(thread, INFINITE) != WAIT_OBJECT_0 ||
                !GetExitCodeThread(thread, &distance)) ExitProcess(5);
            CloseHandle(thread);
            size = wsprintfA(text,
                "size=%lu flags=%lu change=%s suspended=%lu entry=%lu arg=%lu "
                "present=%lu arg4=%lu arg8=%lu attach=%lu detach=%lu "
                "attach2=%lu detach2=%lu argpos=%lu startpos=%lu seen=%lu\r\n",
                requested, flags, change,
                flags ? top - before : 0, distance, received, arg_present, arg4, arg8,
                depth(DLL_THREAD_ATTACH), depth(DLL_THREAD_DETACH),
                extra ? extra(DLL_THREAD_ATTACH) : 0,
                extra ? extra(DLL_THREAD_DETACH) : 0, argpos, startpos,
                depth(1));
            if (!WriteFile(out, text, size, &written, NULL) || written != size)
                ExitProcess(6);
        }
    }
    WriteFile(out, "done\r\n", 6, &written, NULL);
    CloseHandle(out);
    ExitProcess(0);
}
