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

/* What SetupComm makes of a size: its result, and the queues after it. */
static void sizes(HANDLE h, DWORD in, DWORD out)
{
    COMMPROP props;
    int ok;
    DWORD error;
    SetLastError(12345);
    ok = SetupComm(h, in, out);
    error = GetLastError();
    query(h, &props);
    put("SetupComm %lu %lu=%d error=%lu tx=%lu rx=%lu\r\n", in, out, ok,
        error, props.dwCurrentTxQueue, props.dwCurrentRxQueue);
}

/* SetupComm calls on a port opened for them, each pair the receive and
   the transmit queue's size, then a write and what it did. */
static void sequence(const char *name, const DWORD *pair, int count)
{
    COMMTIMEOUTS wait;
    DWORD n = 0, error;
    int i, ok;
    HANDLE port = CreateFileA("COM1", GENERIC_READ | GENERIC_WRITE, 0,
                              NULL, OPEN_EXISTING, 0, NULL);
    put("sequence %s\r\n", name);
    if (port == INVALID_HANDLE_VALUE) {
        put("open failed %lu\r\n", GetLastError());
        return;
    }
    for (i = 0; i < count; i++) sizes(port, pair[2 * i], pair[2 * i + 1]);
    ZeroMemory(&wait, sizeof(wait));
    wait.WriteTotalTimeoutConstant = 1000;
    SetCommTimeouts(port, &wait);
    SetLastError(12345);
    ok = WriteFile(port, "test", 4, &n, NULL);
    error = GetLastError();
    put("write=%d error=%lu wrote=%lu\r\n", ok, error, n);
    CloseHandle(port);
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
    put("version %08lX\r\n", GetVersion());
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
    if (query) {
        static const DWORD size[] = {1, 15, 16, 127, 1000, 4096, 16384,
                                     32767, 32768, 65535, 65536, 100000};
        int i;
        port = CreateFileA("COM1", GENERIC_READ | GENERIC_WRITE, 0,
                           NULL, OPEN_EXISTING, 0, NULL);
        if (port != INVALID_HANDLE_VALUE) {
            for (i = 0; i < sizeof(size) / sizeof(size[0]); i++) {
                sizes(port, size[i], 0);
                sizes(port, 4096, size[i]);
            }
            sizes(port, 1234, 5678);
            CloseHandle(port);
            port = CreateFileA("COM1", GENERIC_READ | GENERIC_WRITE, 0,
                               NULL, OPEN_EXISTING, 0, NULL);
            check("reopened", port, 0);
            CloseHandle(port);
        }
    }
    {
        static const int ordinal[] = {1, 2, 35, 326, 419, 476, 0, 865,
                                      866, 5000, 65535};
        int i, found = 0, other = 0;
        for (i = 0; i < sizeof(ordinal) / sizeof(ordinal[0]); i++) {
            FARPROC at;
            SetLastError(12345);
            at = GetProcAddress(kernel, (LPCSTR)ordinal[i]);
            put("ordinal %d present=%d error=%lu\r\n", ordinal[i], !!at,
                GetLastError());
        }
        for (i = 1; i <= 1000; i++) {
            SetLastError(12345);
            if (GetProcAddress(kernel, (LPCSTR)i)) found++;
            else if (GetLastError() != 50) other++;
        }
        put("ordinals 1 to 1000: %d present, %d with another error\r\n",
            found, other);
    }
    if (query) {
        static const DWORD none[] = {0, 0};
        static const DWORD larger[] = {4096, 1000, 4096, 2000};
        static const DWORD smaller[] = {4096, 2000, 4096, 1000};
        static const DWORD same[] = {4096, 1000, 2048, 1000};
        static const DWORD later[] = {1000, 0, 2000, 0, 3000, 500};
        static const DWORD again[] = {4096, 1000, 4096, 0, 2048, 1000,
                                      1024, 0, 512, 1};
        sequence("none", none, 0);
        sequence("larger", larger, 2);
        sequence("smaller", smaller, 2);
        sequence("same", same, 2);
        sequence("later", later, 3);
        sequence("again", again, 5);
    }
    put("done\r\n");
    CloseHandle(file);
    return 0;
}
