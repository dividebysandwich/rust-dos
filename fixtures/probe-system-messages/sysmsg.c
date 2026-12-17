/* SYSMSG.EXE: the system's messages FormatMessageA has on Windows 98 SE.
   Metal Gear Solid's setup asks for message 31, the code ShellExecute
   left, and uses the buffer whatever the call returned.

   For each id of 0 to FFFFh, and of 25 ranges of 64K HRESULTs (`ranges`
   in start), one line where the system has a message: the id, its length
   and the FNV-1a hash of its bytes, and a second line for one that has
   inserts, line ends before its last or bytes over 7Eh. Then single
   calls: what a missing id returns and leaves in the buffer, in the
   pointer of FORMAT_MESSAGE_ALLOCATE_BUFFER and as the last error; which
   of all languages have a message; KERNEL32's own handle in place of the
   system; inserts without and with arguments; a buffer that a message
   just fits in; and FORMAT_MESSAGE_MAX_WIDTH_MASK. The last error is set
   to 1234 before each of these. Writes C:\PRB\SYSMSG.TXT.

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

/* What else the message `id` of `n` bytes in `buf` has. */
static void about(DWORD id, DWORD n)
{
    DWORD i, inserts = 0, ends = 0, high = 0;
    for (i = 0; i < n; i++) {
        if (buf[i] == '%' && buf[i + 1] >= '1' && buf[i + 1] <= '9')
            inserts |= 1 << (buf[i + 1] - '1');
        if (buf[i] == '\n' && i + 1 < n)
            ends++;
        if ((BYTE)buf[i] > 0x7E)
            high++;
    }
    if (inserts || ends || high)
        put("  %lX has inserts %lXh, inner line ends %lu, high bytes %lu\r\n", id, inserts, ends,
            high);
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
            about(id, n);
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

/* The languages that have the message `id`. */
static void languages_of(DWORD id)
{
    DWORD language;
    put("id %lX is in languages", id);
    for (language = 0; language <= 0xFFFF; language++)
        if (get(id, language))
            put(" %lX", language);
    put("\r\n");
}

/* One call: its result, the last error, and whether the text still has an
   insert's number and how many line ends. */
static void call(const char *what, DWORD flags, HMODULE module, DWORD id, DWORD language,
                 DWORD size, va_list *args)
{
    DWORD r, e, i, ends = 0, percent = 0;
    for (i = 0; i < sizeof(buf); i++)
        ((volatile char *)buf)[i] = '#';
    SetLastError(1234);
    r = FormatMessageA(flags, module, id, language, buf, size, args);
    e = GetLastError();
    for (i = 0; i < r; i++) {
        ends += buf[i] == '\n';
        percent += buf[i] == '%';
    }
    put("%s, flags %lX, id %lX, language %lX, size %lu: %lu, error %lu, %lu line ends, %lu %%, "
        "byte 0 %02Xh\r\n",
        what, flags, id, language, size, r, e, ends, percent, r ? 0 : (BYTE)buf[0]);
}

static void more_calls(void)
{
    static const DWORD inserts[] = {34, 193, 0x80030002};
    static char *const texts[] = {"first", "second", "third"};
    HMODULE kernel = GetModuleHandleA("KERNEL32.DLL");
    DWORD i;
    languages_of(31);
    languages_of(0x80030002);
    call("KERNEL32", 0xA00, kernel, 0x80070005, 0, sizeof(buf), 0);
    call("KERNEL32", 0xA00, kernel, 0x80004005, 0, sizeof(buf), 0);
    call("KERNEL32", 0xA00, kernel, 0x80030002, 0, sizeof(buf), 0);
    call("KERNEL32", 0xA00, kernel, 87, 0x409, sizeof(buf), 0);
    call("KERNEL32", 0xA00, kernel, 87, 9, sizeof(buf), 0);
    call("KERNEL32", 0xA00, kernel, 87, 0x809, sizeof(buf), 0);
    for (i = 0; i < 3; i++) {
        call("no arguments", 0x1000, 0, inserts[i], 0, sizeof(buf), 0);
        call("arguments", 0x3000, 0, inserts[i], 0, sizeof(buf), (va_list *)texts);
    }
    for (i = 52; i <= 54; i++)
        call("a small buffer", 0x1200, 0, 31, 0, i, 0);
    call("no width", 0x1200, 0, 11, 0, sizeof(buf), 0);
    call("no line ends", 0x12FF, 0, 11, 0, sizeof(buf), 0);
    call("width 20", 0x1214, 0, 31, 0, sizeof(buf), 0);
}

void start(void)
{
    static const DWORD ranges[] = {0x00000000, 0x80000000, 0x80010000, 0x80020000, 0x80030000,
                                   0x80040000, 0x80050000, 0x80070000, 0x80080000, 0x80090000,
                                   0x800A0000, 0x80100000, 0x00030000, 0x00040000, 0x00080000,
                                   0x40000000, 0xC0000000, 0x80060000, 0x800B0000, 0x800C0000,
                                   0x800D0000, 0x800E0000, 0x800F0000, 0x00070000, 0xA0070000,
                                   0xC0070000};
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
        more_calls();
    }
    put("done\r\n");
    flush();
    CloseHandle(log);
    ExitProcess(0);
}
