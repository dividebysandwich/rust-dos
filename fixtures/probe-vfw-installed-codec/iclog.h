/* The log that ICDRV.EXE and its codec write to: each line opens, writes
   and closes C:\PRB\ICDRV.TXT, so both, in one process or two, add to the
   same file in order. */
#include <windows.h>
#include <vfw.h>

/* What ZeroMemory compiles to, without the C runtime. */
#pragma function(memset)
void *__cdecl memset(void *to, int value, size_t n)
{
    BYTE *p = to;
    while (n--)
        *p++ = (BYTE)value;
    return to;
}

static void put(const char *fmt, ...)
{
    char line[1024];
    DWORD w;
    int n;
    HANDLE f;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    f = CreateFileA("C:\\PRB\\ICDRV.TXT", GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, 0,
                    OPEN_ALWAYS, 0, 0);
    if (f == INVALID_HANDLE_VALUE)
        return;
    SetFilePointer(f, 0, 0, FILE_END);
    WriteFile(f, line, n, &w, 0);
    CloseHandle(f);
}

/* A FourCC or small number, as text at `out`. */
static char *four(DWORD v, char *out)
{
    int i;
    if (v < 0x20000000) {
        wsprintfA(out, "%lu", v);
        return out;
    }
    for (i = 0; i < 4; i++)
        out[i] = (char)((v >> 8 * i) & 0xFF) >= ' ' ? (char)(v >> 8 * i) : '?';
    out[4] = 0;
    return out;
}
