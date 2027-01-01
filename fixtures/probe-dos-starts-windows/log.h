/* A line at the end of the log that all programs of the probe share, so
 * that the order of the lines is the order of the events. */
#include <stdarg.h>
#define LOG "C:\\WS\\WS.TXT"

static void logf_(const char *format, ...)
{
    char line[1024];
    va_list args;
    HANDLE h;
    DWORD n;
    int i;
    va_start(args, format);
    n = wvsprintfA(line, format, args);
    va_end(args);
    lstrcpyA(line + n, "\r\n");
    for (i = 0; i < 200; i++) {
        h = CreateFileA(LOG, GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE,
                        0, OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL, 0);
        if (h != INVALID_HANDLE_VALUE)
            break;
        Sleep(10);
    }
    SetFilePointer(h, 0, 0, FILE_END);
    WriteFile(h, line, n + 2, &n, 0);
    CloseHandle(h);
}
