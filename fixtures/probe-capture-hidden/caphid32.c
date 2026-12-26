/* The Win32 program: writes C:\PRB\CAPHID32.TXT. */
#include <windows.h>

static HANDLE out;
static void write(const char *text, DWORD n) {
    DWORD done;
    WriteFile(out, text, n, &done, NULL);
}
#define EMIT(text, n) write(text, n)
#define MOUSE(flags) mouse_event(flags, 0, 0, 0, 0)
#define EXPORT
#include "caphide.h"

void start(void) {
    instance = GetModuleHandle(NULL);
    out = CreateFile("C:\\PRB\\CAPHID32.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    run();
    CloseHandle(out);
    ExitProcess(0);
}
