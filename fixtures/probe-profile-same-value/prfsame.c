/* PRFSAME.EXE: what writing a value to a profile does when the file can't
   be written, is open elsewhere, has other line ends or a zero byte, or
   when the key has the value already. It works in C:\PRFSAME and logs to
   C:\PRFSAME\OUT.TXT. Built without the C library (build.sh). Each case
   makes its file, writes once, empties Windows' memory of the last
   profile with a call without names ("flush"), and shows the file's
   bytes. Both calls give their result and GetLastError, which is set to
   777 before each. PRFSAM16.EXE makes the 16-bit calls. */
#include <windows.h>

static HANDLE out;
static const char ini[] = "C:\\PRFSAME\\T.INI";
static char line[4096], bytes[2048];

static void put(const char *s)
{
    DWORD n;
    WriteFile(out, s, lstrlenA(s), &n, NULL);
    FlushFileBuffers(out);
}

static DWORD read_file(const char *name)
{
    DWORD n = 0;
    HANDLE f = CreateFileA(name, GENERIC_READ, 3, NULL, OPEN_EXISTING, 0, NULL);
    if (f == INVALID_HANDLE_VALUE)
        return (DWORD)-1;
    ReadFile(f, bytes, sizeof bytes, &n, NULL);
    CloseHandle(f);
    return n;
}

static void write_file(const char *name, const char *text, DWORD len)
{
    DWORD n;
    HANDLE f = CreateFileA(name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    WriteFile(f, text, len, &n, NULL);
    CloseHandle(f);
}

/* `len` bytes of `bytes` from `at` on, with the bytes below a space as
   \xx. */
static void show(DWORD at, DWORD len)
{
    char *o = line;
    DWORD i;
    o += wsprintfA(o, "    %u bytes: ", len);
    for (i = at; i < at + len && i < 700; i++) {
        BYTE c = bytes[i];
        if (c == '\r' || c == '\n') {
            *o++ = '\\';
            *o++ = c == '\r' ? 'r' : 'n';
        } else if (c < ' ') {
            o += wsprintfA(o, "\\%02X", c);
        } else {
            *o++ = c;
        }
    }
    lstrcpyA(o, "\r\n");
    put(line);
}

static void flush(const char *name)
{
    BOOL r;
    DWORD e;
    char file[64];
    lstrcpyA(file, name);
    SetLastError(777);
    r = WritePrivateProfileStringA(NULL, NULL, NULL, file);
    e = GetLastError();
    wsprintfA(line, "    flush: %d, error %u\r\n", r, e);
    put(line);
}

enum { STRING, SECTION, STRUCT };

/* One write: a string (or a deletion, with "-"), a section's lines ("|"
   for the zero after each), or the structure 01 02 03. */
static void call(int what, const char *section, const char *key, const char *value, const char *name)
{
    static char s[64], k[64], v[128], file[64];
    static BYTE data[3] = { 1, 2, 3 };
    BOOL r = -1, none = value[0] == '-';
    DWORD e;
    int i;
    lstrcpyA(s, section);
    lstrcpyA(k, key);
    lstrcpyA(v, value);
    lstrcpyA(file, name);
    if (what == SECTION) {
        for (i = 0; v[i]; i++)
            if (v[i] == '|')
                v[i] = 0;
        v[i] = 0;
    }
    SetLastError(777);
    if (what == STRING)
        r = WritePrivateProfileStringA(s, k[0] == '-' ? NULL : k, none ? NULL : v, file);
    else if (what == SECTION)
        r = WritePrivateProfileSectionA(s, v, file);
    else
        r = WritePrivateProfileStructA(s, k, data, 3, file);
    e = GetLastError();
    wsprintfA(line, "  %s [%s] %s %s: %d, error %u\r\n",
              what == STRING ? "string" : what == SECTION ? "section" : "structure", section, key, value, r, e);
    put(line);
}

struct wrote { int what; const char *section, *key, *value; };

static const struct wrote writes[] = {
    { STRING, "s", "k", "1" },      { STRING, "s", "k", "3" }, { STRING, "s", "new", "1" },
    { STRING, "s", "gone", "-" },   { STRING, "gone", "-", "-" }, { SECTION, "s", "", "k=1|l=2|" },
    { SECTION, "s", "", "k=3|" },   { STRUCT, "s", "t", "" },  { STRING, "s", "k", "1 " },
    { SECTION, "s", "", "k=1|x=2 |" }, { SECTION, "s", "", "" },
    { STRING, "new", "k", "1" },    { SECTION, "new", "", "k=1|" },
};

struct text { const char *name; const char *text; int len; int writes; };

#define T(name, text, writes) { name, text, sizeof text - 1, writes }
/* The files, and how many of `writes` each one gets, or with a minus the
   index of the only one. */
static const struct text texts[] = {
    T("tidy", "[s]\r\nk=1\r\nl=2\r\n", 7),
    T("spaces around the value", "[s]\r\nk = 1 \r\nl=2\r\n", 7),
    T("spaces around the =", "[s]\r\nk = 1\r\nl=2\r\n", 1),
    T("a space before the =", "[s]\r\nk =1\r\nl=2\r\n", 1),
    T("a space before the key", "[s]\r\n k=1\r\nl=2\r\n", 1),
    T("a space behind the value", "[s]\r\nk=1 \r\nl=2\r\n", 1),
    T("the key in upper case", "[s]\r\nK=1\r\nl=2\r\n", 1),
    T("spaces around the section's name", "[ s ]\r\nk=1\r\nl=2\r\n", 1),
    T("quotes", "[s]\r\nk=\"1\"\r\nl=2\r\n", 1),
    T("a structure", "[s]\r\nt=01020306\r\n", 0),
    T("a structure with spaces", "[s]\r\nt = 01020306 \r\n", 0),
    T("another line has spaces", "[s]\r\nk=1\r\n x = 2 \r\n[ b ]\r\n y = 3 \r\n", 5),
    T("the value has a space", "[s]\r\nk=1 \r\n x = 2 \r\n", -8),
    T("the section's lines are the same", "[s]\r\nk=1\r\nx=2 \r\n[ b ]\r\n y = 3 \r\n", -9),
    T("the section is empty", "[s]\r\n[ b ]\r\n y = 3 \r\n", -10),
    T("another section behind it", "[s]\r\nk=1\r\n[b]\r\ny=3\r\n", -6),
    T("another section behind an empty line", "[s]\r\nk=1\r\n\r\n[b]\r\ny=3\r\n", -6),
    T("another section behind two empty lines", "[s]\r\nk=1\r\n\r\n\r\n[b]\r\ny=3\r\n", -6),
    T("another section behind three empty lines", "[s]\r\nk=1\r\n\r\n\r\n\r\n[b]\r\ny=3\r\n", -6),
    T("an empty section and one empty line", "[s]\r\n\r\n[b]\r\ny=3\r\n", -10),
    T("two empty lines behind the section's lines", "[s]\r\nk=1\r\n\r\n\r\n[b]\r\ny=3\r\n", -10),
    T("no empty line behind the section's lines", "[s]\r\nk=1\r\n[b]\r\ny=3\r\n", -10),
    T("a zero byte, and a new key", "[s]\r\nk=1\r\n\0" "x", -2),
    T("a zero byte, and a new section", "[s]\r\nk=1\r\n\0" "x", -11),
    T("a zero byte, and a new section's lines", "[s]\r\nk=1\r\n\0" "x", -12),
    T("1A at the end, and a new key", "[s]\r\nk=1\r\n\x1A", -2),
    T("1A at the end, and a new section", "[s]\r\nk=1\r\n\x1A", -11),
    T("1A within a line", "[s]\r\nk=1\r\nl=2\x1A" "3\r\nm=4\r\n", -1),
    T("\\n line ends", "[s]\nk=1\nl=2\n", 2),
    T("\\n line ends and spaces", "[s]\nk = 1 \nl=2\n", 2),
    T("\\n behind the key's line only", "[s]\r\nk=1\nl=2\r\n", 2),
    T("a zero byte at the end", "[s]\r\nk=1\r\nl=2\r\n\0", 2),
    T("a zero byte and text behind it", "[s]\r\nk=1\r\nl=2\r\n\0[b]\r\nm=3\r\n", 2),
    T("a zero byte behind untidy lines", "[s]\r\nk = 1 \r\nl=2\r\n\0", 2),
    T("a zero byte within a line", "[s]\r\nk=1\r\nl=2\0" "3\r\nm=4\r\n", 2),
    T("1A at the end", "[s]\r\nk=1\r\nl=2\r\n\x1A", 2),
};

/* How a file is open elsewhere. */
static const struct { const char *name; DWORD access, share; } opens[] = {
    { "to read and write, shared for both", GENERIC_READ | GENERIC_WRITE, 3 },
    { "to read, shared for both", GENERIC_READ, 3 },
    { "to write, shared for both", GENERIC_WRITE, 3 },
    { "to read, shared for reading", GENERIC_READ, 1 },
    { "to read, shared for writing", GENERIC_READ, 2 },
    { "to read, not shared", GENERIC_READ, 0 },
};

/* One write to one kind of file: 0 as it is, 1 read-only, from 2 on open
   elsewhere as in `opens`. */
static void on(int how, const struct text *t, int i)
{
    HANDLE f = INVALID_HANDLE_VALUE;
    const struct wrote *w = &writes[i];
    WritePrivateProfileStringA(NULL, NULL, NULL, (char *)ini);
    SetFileAttributesA(ini, FILE_ATTRIBUTE_NORMAL);
    DeleteFileA(ini);
    write_file(ini, t->text, t->len);
    if (how == 1)
        SetFileAttributesA(ini, FILE_ATTRIBUTE_READONLY);
    if (how >= 2)
        f = CreateFileA(ini, opens[how - 2].access, opens[how - 2].share, NULL, OPEN_EXISTING, 0, NULL);
    wsprintfA(line, "%s\r\n", t->name);
    put(line);
    call(w->what, w->section, w->key, w->value, ini);
    flush(ini);
    if (f != INVALID_HANDLE_VALUE)
        CloseHandle(f);
    show(0, read_file(ini));
}

static void all(int how)
{
    int t, i, count = sizeof texts / sizeof texts[0];
    for (t = 0; t < count; t++) {
        /* A structure is written to its two files only. */
        if (texts[t].writes <= 0)
            on(how, &texts[t], texts[t].writes ? -texts[t].writes : 7);
        for (i = 0; i < texts[t].writes; i++)
            on(how, &texts[t], i);
    }
}

/* The disc's files, which are the first two of `texts`. */
static void on_disc(const char *name)
{
    int i;
    for (i = 0; i < 7; i++) {
        wsprintfA(line, "%s\r\n", name);
        put(line);
        call(writes[i].what, writes[i].section, writes[i].key, writes[i].value, name);
        flush(name);
    }
    show(0, read_file(name));
}

/* WIN.INI's section [prfsame], put behind the file's own text. */
static void win_ini(const char *section, const char *value)
{
    static char kept[60000], name[64];
    DWORD n = 0, m, kept_len;
    BOOL r;
    DWORD e;
    HANDLE f;
    GetWindowsDirectoryA(name, 40);
    lstrcatA(name, "\\WIN.INI");
    WriteProfileStringA(NULL, NULL, NULL);
    f = CreateFileA(name, GENERIC_READ, 3, NULL, OPEN_EXISTING, 0, NULL);
    ReadFile(f, kept, sizeof kept, &n, NULL);
    CloseHandle(f);
    kept_len = n;
    f = CreateFileA(name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    WriteFile(f, kept, kept_len, &m, NULL);
    WriteFile(f, section, lstrlenA(section), &m, NULL);
    CloseHandle(f);
    SetLastError(777);
    r = WriteProfileStringA("prfsame", "k", value);
    e = GetLastError();
    wsprintfA(line, "WriteProfileStringA [prfsame] k %s: %d, error %u\r\n", value, r, e);
    put(line);
    SetLastError(777);
    r = WriteProfileStringA(NULL, NULL, NULL);
    e = GetLastError();
    wsprintfA(line, "    flush: %d, error %u\r\n", r, e);
    put(line);
    f = CreateFileA(name, GENERIC_READ, 3, NULL, OPEN_EXISTING, 0, NULL);
    SetFilePointer(f, kept_len, NULL, FILE_BEGIN);
    ReadFile(f, bytes, sizeof bytes, &n, NULL);
    CloseHandle(f);
    show(0, n);
    f = CreateFileA(name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    WriteFile(f, kept, kept_len, &m, NULL);
    CloseHandle(f);
}

void start(void)
{
    UINT i;
    CreateDirectoryA("C:\\PRFSAME", NULL);
    out = CreateFileA("C:\\PRFSAME\\OUT.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    SetErrorMode(SEM_FAILCRITICALERRORS);
    put("-- a file as it is\r\n");
    all(0);
    put("-- a read-only file\r\n");
    all(1);
    for (i = 0; i < sizeof opens / sizeof opens[0]; i++) {
        wsprintfA(line, "-- the file is open %s\r\n", opens[i].name);
        put(line);
        on(i + 2, &texts[0], 0);
        on(i + 2, &texts[0], 1);
        on(i + 2, &texts[0], 3);
        on(i + 2, &texts[1], 0);
    }
    put("-- on a CD\r\n");
    on_disc("D:\\TIDY.INI");
    on_disc("D:\\SPACES.INI");
    call(STRING, "s", "k", "1", "D:\\GONE.INI");
    call(STRING, "s", "gone", "-", "D:\\GONE.INI");
    put("-- WIN.INI\r\n");
    win_ini("\r\n[prfsame]\r\nk=1\r\n", "1");
    win_ini("\r\n[prfsame]\r\nk = 1 \r\nx = 2\r\n", "1");
    win_ini("\r\n[prfsame]\r\nk = 1 \r\nx = 2\r\n", "3");
    put("done\r\n");
    CloseHandle(out);
    ExitProcess(0);
}
