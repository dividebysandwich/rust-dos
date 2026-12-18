/* What MSVCRT's sscanf does with a scanset whose ']' comes after a 0
   byte in the format, as Heavy Gear II's "%[^\r\n" "\0" "]%n" has. For
   each case the program calls MSVCRT.DLL's sscanf (loaded by name, so
   the system's copy runs) and logs its result, the text the scanset
   stored, and the integers the format's %n and %d stored (-1 when not
   written). Writes C:\SCANPRB\SCANPRB.TXT and quits. Built without the
   C runtime. */
#include <windows.h>

typedef int(__cdecl *Sscanf)(const char *, const char *, ...);

static HANDLE out;

static void say(const char *fmt, ...)
{
    char buf[512];
    DWORD n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(buf, fmt, ap);
    va_end(ap);
    WriteFile(out, buf, n, &n, NULL);
}

/* Shows a string with its control characters escaped, in one of two
   buffers taken in turn, so two can be shown in one line. */
static const char *shown(const char *s)
{
    static char bufs[2][128];
    static int turn;
    char *buf = bufs[turn ^= 1];
    int i = 0;
    while (*s && i < 120) {
        if (*s == '\r') { buf[i++] = '\\'; buf[i++] = 'r'; }
        else if (*s == '\n') { buf[i++] = '\\'; buf[i++] = 'n'; }
        else buf[i++] = *s;
        s++;
    }
    buf[i] = 0;
    return buf;
}

static void fill(char *b, int n)
{
    int i;
    for (i = 0; i < n; i++)
        b[i] = '#';
    b[n - 1] = 0;
}

/* The formats, each with the 0 byte inside it. */
static const char f1[] = "%[^\r\n\0]%n";
static const char f2[] = "%[a\0b]%n";
static const char f3[] = "%[^x\0]x%d%n";
static const char f4[] = "%[^\r\n]%n";

static void run(Sscanf s, const char *name, const char *fmt, int len, const char *in)
{
    char text[64];
    int n = -1, d = -1, r;
    fill(text, sizeof text);
    if (fmt == f3)
        r = s(in, fmt, text, &d, &n);
    else
        r = s(in, fmt, text, &n);
    say("%s on \"%s\" (format of %d bytes): returns %d, text \"%s\", d %d, n %d\r\n",
        name, shown(in), len, r, text[0] == '#' ? "(untouched)" : shown(text), d, n);
}

void start(void)
{
    HMODULE lib;
    Sscanf s;

    CreateDirectoryA("C:\\SCANPRB", NULL);
    out = CreateFileA("C:\\SCANPRB\\SCANPRB.TXT", GENERIC_WRITE, 0, NULL,
                      CREATE_ALWAYS, 0, NULL);
    say("GetVersion %08X\r\n", (unsigned)GetVersion());
    lib = LoadLibraryA("MSVCRT.DLL");
    s = lib ? (Sscanf)GetProcAddress(lib, "sscanf") : NULL;
    say("MSVCRT.DLL %s, sscanf %s\r\n", lib ? "loaded" : "missing",
        s ? "found" : "missing");
    if (s) {
        run(s, "f1 %[^\\r\\n<0>]%n", f1, sizeof f1 - 1, "Old Carlsbad\r\nKaraq Wastes");
        run(s, "f1 %[^\\r\\n<0>]%n", f1, sizeof f1 - 1, "Karaq Wastes");
        run(s, "f2 %[a<0>b]%n", f2, sizeof f2 - 1, "abba c");
        run(s, "f3 %[^x<0>]x%d%n", f3, sizeof f3 - 1, "ab x7");
        run(s, "f4 %[^\\r\\n]%n", f4, sizeof f4 - 1, "Old Carlsbad\r\nKaraq Wastes");
    }
    say("done\r\n");
    CloseHandle(out);
    ExitProcess(0);
}
