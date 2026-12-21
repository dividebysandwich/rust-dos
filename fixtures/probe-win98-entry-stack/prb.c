#include <windows.h>

static DWORD distance;

static void report(void) {
    HANDLE out;
    DWORD size, written;
    char text[64];

    out = CreateFileA("C:\\ENTRY.TXT", GENERIC_WRITE, 0, NULL,
                      CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (out == INVALID_HANDLE_VALUE) ExitProcess(1);
    size = wsprintfA(text, "StackBase minus entry ESP = %lu\r\ndone\r\n", distance);
    WriteFile(out, text, size, &written, NULL);
    CloseHandle(out);
    ExitProcess(written == size ? 0 : 2);
}

// No prologue before measuring this program's initial stack.
__declspec(naked) void start(void) {
    __asm {
        mov eax, fs:[4]
        sub eax, esp
        mov distance, eax
        jmp report
    }
}
