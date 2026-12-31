/* Win98 SE COMMPROP layout, queue reporting, and failure effects.
   Build with Open Watcom: wcl386 -bt=nt -l=nt_win props.c */
#include <windows.h>
#include <stdarg.h>

static HANDLE file;
typedef BOOL (WINAPI *Query)(HANDLE, LPCOMMPROP);
static Query query;

static void put(const char *fmt, ...)
{
    char line[256];
    DWORD n;
    va_list ap;
    va_start(ap, fmt);
    wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(file, line, lstrlenA(line), &n, NULL);
}

static void check(const char *name, HANDLE h, WORD size)
{
    union { COMMPROP props; DWORD words[20]; } data;
    int i, ok;
    DWORD error;
    for (i = 0; i < 20; i++) data.words[i] = 0xabababab;
    if (size) {
        data.props.dwProvSpec1 = COMMPROP_INITIALIZED;
        data.props.wPacketLength = size;
    }
    SetLastError(12345);
    ok = query(h, &data.props);
    error = GetLastError();
    put("%s ok=%d error=%lu\r\n", name, ok, error);
    for (i = 0; i < 20; i++)
        put("%08lX%s", data.words[i], i % 5 == 4 ? "\r\n" : " ");
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    HANDLE port;
    HMODULE kernel = GetModuleHandleA("KERNEL32.DLL");
    file = CreateFileA("C:\\PROPS.TXT", GENERIC_WRITE, 0, NULL,
                       CREATE_ALWAYS, 0, NULL);
    query = (Query)GetProcAddress(kernel, "GetCommProperties");
    {
        FARPROC bynum = GetProcAddress(kernel, (LPCSTR)326);
        int i;
        put("ordinal326 present=%d\r\n", !!bynum);
        for (i = 315; i <= 340; i++)
            if (query && query == (Query)GetProcAddress(kernel, (LPCSTR)i))
                put("matching ordinal=%d\r\n", i);
    }
    put("export=%d ordinal326=%d\r\n", !!query,
        !!query && query == (Query)GetProcAddress(kernel, (LPCSTR)326));
    if (query) {
        check("file", file, 0);
        check("invalid", INVALID_HANDLE_VALUE, 0);
        port = CreateFileA("COM1", GENERIC_READ | GENERIC_WRITE, 0,
                           NULL, OPEN_EXISTING, 0, NULL);
        if (port != INVALID_HANDLE_VALUE) {
            check("COM1", port, 0);
            put("SetupComm=%d\r\n", SetupComm(port, 1234, 5678));
            check("resized", port, 0);
            check("short", port, 8);
            check("long", port, 80);
            put("SetupComm zero=%d\r\n", SetupComm(port, 0, 0));
            check("zero", port, 0);
            CloseHandle(port);
            check("closed", port, 0);
        } else put("open failed %lu\r\n", GetLastError());
        port = CreateFileA("COM2", GENERIC_READ | GENERIC_WRITE, 0,
                           NULL, OPEN_EXISTING, 0, NULL);
        if (port != INVALID_HANDLE_VALUE) {
            check("COM2", port, 0);
            put("SetupComm COM2=%d\r\n", SetupComm(port, 1234, 5678));
            check("COM2 resized", port, 0);
            CloseHandle(port);
        } else put("open failed %lu\r\n", GetLastError());
    }
    put("done\r\n");
    CloseHandle(file);
    return 0;
}
