/* SYSMSG.EXE: the system's messages FormatMessageA has on Windows 98 SE.
   Metal Gear Solid's setup asks for message 31, the code ShellExecute
   left, and uses the buffer whatever the call returned.

   For each id of 0 to FFFFh, and of 25 ranges of 64K HRESULTs (`ranges`
   in start), one line where the system has a message: the id, its length
   and the FNV-1a hash of its bytes, and a second line for one that has
   inserts, line ends before its last, bytes over 7Eh or no line end at
   its end. The same ids are asked for with KERNEL32's own handle in place
   of the system, with a line for each whose text isn't the system's. Then
   single calls: what a missing id returns and leaves in the buffer, in
   the pointer of FORMAT_MESSAGE_ALLOCATE_BUFFER and as the last error;
   which of all languages have a message; KERNEL32's handle; inserts
   without and with arguments; a buffer that a message just fits in; and
   FORMAT_MESSAGE_MAX_WIDTH_MASK. The last error is set to 1234 before
   each of these. Writes C:\PRB\SYSMSG.TXT.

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
    if (n < 2 || buf[n - 2] != '\r' || buf[n - 1] != '\n')
        put("  %lX doesn't end in a line end\r\n", id);
}

/* The FNV-1a hash of the `n` bytes in `buf`. */
static DWORD hash_of(DWORD n)
{
    DWORD i, hash = 2166136261u;
    for (i = 0; i < n; i++)
        hash = (hash ^ (BYTE)buf[i]) * 16777619u;
    return hash;
}

/* The ids of a range with KERNEL32's handle: each message that isn't the
   system's one, and how many the system has that it doesn't. */
static void scan_kernel(DWORD first)
{
    HMODULE kernel = GetModuleHandleA("KERNEL32.DLL");
    DWORD id, n, m, hash, count = 0, same = 0, none = 0;
    for (id = first; id <= (first | 0xFFFF); id++) {
        m = get(id, 0);
        hash = hash_of(m);
        n = FormatMessageA(FORMAT_MESSAGE_FROM_HMODULE | FORMAT_MESSAGE_IGNORE_INSERTS, kernel, id,
                           0, buf, sizeof(buf), 0);
        count += n != 0;
        if (n && n == m && hash_of(n) == hash)
            same++;
        else if (n)
            put("KERNEL32 has %lX: %lu %08lX\r\n", id, n, hash_of(n));
        else if (m)
            none++;
    }
    put("KERNEL32 %08lX-%08lX: %lu messages, %lu the system's, lacks %lu of the system's\r\n",
        first, first | 0xFFFF, count, same, none);
}

static void scan(DWORD first, BOOL text)
{
    DWORD id, n, count = 0;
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
            put("%lX %lu %08lX\r\n", id, n, hash_of(n));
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

/* The languages that have the message `id`, the system's or the one of the
   module `module`, and how many others leave an error that isn't 317. */
static void languages_of(const char *what, HMODULE module, DWORD id)
{
    DWORD language, other = 0;
    put("%s %lX is in languages", what, id);
    for (language = 0; language <= 0xFFFF; language++) {
        SetLastError(1234);
        if (FormatMessageA((module ? FORMAT_MESSAGE_FROM_HMODULE : FORMAT_MESSAGE_FROM_SYSTEM) |
                               FORMAT_MESSAGE_IGNORE_INSERTS,
                           module, id, language, buf, sizeof(buf), 0))
            put(" %lX", language);
        else if (GetLastError() != ERROR_MR_MID_NOT_FOUND)
            other++;
    }
    put("\r\n%lu other languages leave an error that isn't 317\r\n", other);
}

/* Where message 31 has its line ends with the width `width`, and the codes
   of its last two bytes. */
static void width_of(DWORD width)
{
    DWORD i, n = FormatMessageA(FORMAT_MESSAGE_FROM_SYSTEM | FORMAT_MESSAGE_IGNORE_INSERTS | width,
                                0, 31, 0, buf, sizeof(buf), 0);
    put("width %lu: %lu, line ends at", width, n);
    for (i = 0; i < n; i++)
        if (buf[i] == '\n')
            put(" %lu", i);
    put(", last bytes %02Xh %02Xh\r\n", (BYTE)buf[n - 2], (BYTE)buf[n - 1]);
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
    languages_of("id", 0, 31);
    languages_of("id", 0, 0x80030002);
    languages_of("KERNEL32", kernel, 31);
    call("KERNEL32 or system", 0x1A00, kernel, 0x80070005, 0, sizeof(buf), 0);
    call("KERNEL32 or system", 0x1A00, kernel, 0x80070002, 0, sizeof(buf), 0);
    call("program or system", 0x1A00, 0, 0x80070002, 0, sizeof(buf), 0);
    call("USER32 or system", 0x1A00, GetModuleHandleA("USER32.DLL"), 0x80070005, 0, sizeof(buf), 0);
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
    width_of(0);
    width_of(20);
    width_of(30);
    width_of(60);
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
        for (i = 0; i < sizeof(ranges) / sizeof(*ranges); i++)
            scan_kernel(ranges[i]);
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
