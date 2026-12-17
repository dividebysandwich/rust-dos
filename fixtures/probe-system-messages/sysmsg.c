/* SYSMSG.EXE: the system's messages FormatMessageA has on Windows 98 SE.
   Metal Gear Solid's setup asks for message 31, the code ShellExecute
   left, and uses the buffer whatever the call returned.

   For each id of 0 to FFFFh, and of 22 ranges of 64K HRESULTs (`ranges`
   in start), one line where the system has a message: the id, its length
   and the FNV-1a hash of its bytes. Then single calls: what a missing id
   returns and leaves in the buffer, in the pointer of
   FORMAT_MESSAGE_ALLOCATE_BUFFER and as the last error, and which
   languages have the messages. The last error is set to 1234 before each
   of these. Writes C:\PRB\SYSMSG.TXT.

   Run under a name with "tex" in it, as SYSTEXT.EXE, it writes the
   messages themselves to C:\PRB\TEXT.TXT instead, for a comparison that
   stays local. Built without the C runtime (build.cmd). */
#include <windows.h>

static HANDLE log;
static char buf[4096];
static char out[60000];
static DWORD used;

static void flush(void)
{
    DWORD w;
    WriteFile(log, out, used, &w, 0);
    FlushFileBuffers(log);
    used = 0;
}

static void put(const char *fmt, ...)
{
    va_list ap;
    if (used > sizeof(out) - 1100)
        flush();
    va_start(ap, fmt);
    used += wvsprintfA(out + used, fmt, ap);
    va_end(ap);
}

static DWORD get(DWORD id, DWORD language)
{
    return FormatMessageA(FORMAT_MESSAGE_FROM_SYSTEM | FORMAT_MESSAGE_IGNORE_INSERTS, 0, id,
                          language, buf, sizeof(buf), 0);
}

static void scan(DWORD first, BOOL text)
{
    DWORD id, n, i, hash, count = 0;
    for (id = first; id <= (first | 0xFFFF); id++) {
        n = get(id, 0);
        if (n) {
            count++;
            if (text) {
                DWORD w;
                put("%08lX ", id);
                flush();
                WriteFile(log, buf, n, &w, 0);
                continue;
            }
            hash = 2166136261u;
            for (i = 0; i < n; i++)
                hash = (hash ^ (BYTE)buf[i]) * 16777619u;
            put("%lX %lu %08lX\r\n", id, n, hash);
        }
        if (id == 0xFFFFFFFF)
            break;
    }
    if (!text)
        put("%08lX-%08lX: %lu messages\r\n", first, first | 0xFFFF, count);
}

static void missing(DWORD id)
{
    char room[8] = "#######";
    char *at = (char *)0x1F;
    DWORD r, e;
    SetLastError(1234);
    r = FormatMessageA(FORMAT_MESSAGE_FROM_SYSTEM, 0, id, 0x400, room, sizeof(room), 0);
    e = GetLastError();
    put("id %lu into a buffer: %lu, error %lu, buffer \"%s\"\r\n", id, r, e, room);
    SetLastError(1234);
    r = FormatMessageA(FORMAT_MESSAGE_FROM_SYSTEM | FORMAT_MESSAGE_ALLOCATE_BUFFER, 0, id, 0x400,
                       (char *)&at, 0, 0);
    e = GetLastError();
    put("id %lu allocated: %lu, error %lu, pointer %s\r\n", id, r, e,
        at == (char *)0x1F ? "unchanged" : at ? "set" : "null");
}

void start(void)
{
    static const DWORD ranges[] = {0x00000000, 0x80000000, 0x80010000, 0x80020000, 0x80030000,
                                   0x80040000, 0x80050000, 0x80070000, 0x80080000, 0x80090000,
                                   0x800A0000, 0x80100000, 0x00030000, 0x00040000, 0x00080000,
                                   0x40000000, 0xC0000000, 0x80060000, 0x800B0000, 0x800C0000,
                                   0x800D0000, 0x800E0000, 0x800F0000};
    static const DWORD languages[] = {0, 0x400, 0x800, 0x409, 0x809, 0x9, 0x407, 0x7F};
    const char *line = GetCommandLineA();
    BOOL text = FALSE;
    DWORD i, r, e;
    for (; *line; line++)
        text |= (line[0] & 0xDF) == 'T' && (line[1] & 0xDF) == 'E' && (line[2] & 0xDF) == 'X';
    log = CreateFileA(text ? "C:\\PRB\\TEXT.TXT" : "C:\\PRB\\SYSMSG.TXT", GENERIC_WRITE,
                      FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    for (i = 0; i < sizeof(ranges) / sizeof(*ranges); i++)
        scan(ranges[i], text);
    if (!text) {
        missing(31);
        missing(20000);
        missing(0x12345678);
        for (i = 0; i < sizeof(languages) / sizeof(*languages); i++) {
            SetLastError(1234);
            r = get(31, languages[i]);
            e = GetLastError();
            put("id 31 in language %lX: %lu, error %lu\r\n", languages[i], r, e);
        }
    }
    put("done\r\n");
    flush();
    CloseHandle(log);
    ExitProcess(0);
}
