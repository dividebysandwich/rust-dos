/* What MSVCRT's sscanf does with a scanset whose ']' comes after a 0
   byte in the format, as Heavy Gear II's "%[^\r\n" "\0" "]%n" has. For
   each case the program calls MSVCRT.DLL's sscanf (loaded by name, so
   the system's copy runs) and logs its result, the text the scanset
   stored, and the integers the format's %n and %d stored (-1 when not
   written). Then a suppressed set, a width, two 0s, two sets, swscanf
   and fscanf on a file with a 0 byte. Writes C:\SCANPRB\SCANPRB.TXT and
   quits. Built without the C runtime. */
#include <windows.h>

typedef int(__cdecl *Sscanf)(const char *, const char *, ...);
typedef int(__cdecl *Swscanf)(const WCHAR *, const WCHAR *, ...);
typedef void *(__cdecl *Fopen)(const char *, const char *);
typedef int(__cdecl *Fscanf)(void *, const char *, ...);
typedef int(__cdecl *Fclose)(void *);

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

/* The second round's formats: a suppressed set, a width, two 0s in a
   set, two such sets, the wide form and a file's 0 byte. */
static const char f5[] = "%*[a\0b]%n";
static const char f6[] = "%2[a\0b]%n";
static const char f7[] = "%[a\0\0b]%n";
static const char f8[] = "%[a\0b]%[c\0d]%n";
static const WCHAR w2[] = L"%[a\0b]%n";
static const char f9[] = "%[^\n\0]%n";

static void round2(HMODULE lib, Sscanf s)
{
    Swscanf sw = (Swscanf)GetProcAddress(lib, "swscanf");
    Fopen fo = (Fopen)GetProcAddress(lib, "fopen");
    Fscanf fs = (Fscanf)GetProcAddress(lib, "fscanf");
    Fclose fc = (Fclose)GetProcAddress(lib, "fclose");
    char text[64], text2[64];
    int n = -1, r, i;

    r = s("abba c", f5, &n);
    say("f5 %%*[a<0>b]%%n on \"abba c\": returns %d, n %d\r\n", r, n);
    run(s, "f6 %2[a<0>b]%n", f6, sizeof f6 - 1, "abba c");
    run(s, "f7 %[a<0><0>b]%n", f7, sizeof f7 - 1, "abba c");
    n = -1;
    fill(text, sizeof text);
    fill(text2, sizeof text2);
    r = s("abcd e", f8, text, text2, &n);
    say("f8 %%[a<0>b]%%[c<0>d]%%n on \"abcd e\": returns %d, text \"%s\", \"%s\", n %d\r\n",
        r, text[0] == '#' ? "(untouched)" : shown(text),
        text2[0] == '#' ? "(untouched)" : shown(text2), n);
    if (sw) {
        WCHAR wt[64];
        for (i = 0; i < 64; i++)
            wt[i] = '#';
        wt[63] = 0;
        n = -1;
        r = sw(L"abba c", w2, wt, &n);
        for (i = 0; i < 63 && wt[i]; i++)
            text[i] = (char)wt[i];
        text[i] = 0;
        say("w2 swscanf L%%[a<0>b]%%n on L\"abba c\": returns %d, text \"%s\", n %d\r\n",
            r, shown(text), n);
    }
    if (fo && fs && fc) {
        /* A file of "ab", a 0 byte, "cd" and a line feed. */
        HANDLE h = CreateFileA("C:\\SCANPRB\\IN.BIN", GENERIC_WRITE, 0, NULL,
                               CREATE_ALWAYS, 0, NULL);
        DWORD w;
        void *f;
        WriteFile(h, "ab\0cd\n", 6, &w, NULL);
        CloseHandle(h);
        f = fo("C:\\SCANPRB\\IN.BIN", "rb");
        fill(text, sizeof text);
        n = -1;
        r = f ? fs(f, f2, text, &n) : -2;
        say("file f2 %%[a<0>b]%%n on \"ab<0>cd\\n\": returns %d, text \"%s\", n %d\r\n",
            r, text[0] == '#' ? "(untouched)" : shown(text), n);
        if (f)
            fc(f);
        f = fo("C:\\SCANPRB\\IN.BIN", "rb");
        fill(text, sizeof text);
        n = -1;
        r = f ? fs(f, f9, text, &n) : -2;
        say("file f9 %%[^\\n<0>]%%n on \"ab<0>cd\\n\": returns %d, text \"%s\", n %d\r\n",
            r, text[0] == '#' ? "(untouched)" : shown(text), n);
        if (f)
            fc(f);
    }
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
        round2(lib, s);
    }
    say("done\r\n");
    CloseHandle(out);
    ExitProcess(0);
}
