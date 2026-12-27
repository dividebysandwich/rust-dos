/* What GetPrivateProfileStringA does with spaces around the section and
   key names it is given, and what wsprintfA makes of "%1.0d". The log is
   C:\PRF\PRF.TXT; its last line is "done". */
#include <windows.h>

static HANDLE out;
static char ini[] = "C:\\PRF\\T.INI";

static void put(const char *s)
{
    DWORD n;
    WriteFile(out, s, lstrlenA(s), &n, NULL);
}

static void fmt(const char *f, int v)
{
    char buf[64], line[128];
    int n = wsprintfA(buf, f, v);
    wsprintfA(line, "wsprintfA(\"%s\", %d) = %d \"%s\"\r\n", f, v, n, buf);
    put(line);
}

static void get(const char *section, const char *key)
{
    char buf[64], line[160];
    DWORD n;
    lstrcpyA(buf, "untouched");
    n = GetPrivateProfileStringA(section, key, "dflt", buf, sizeof buf, ini);
    wsprintfA(line, "GPPS([%s], <%s>) = %lu \"%s\"\r\n", section, key, n, buf);
    put(line);
}

static void get_int(const char *section, const char *key)
{
    char line[160];
    UINT n = GetPrivateProfileIntA(section, key, 77, ini);
    wsprintfA(line, "GPPI([%s], <%s>) = %u\r\n", section, key, n);
    put(line);
}

static void dump(void)
{
    char buf[512];
    DWORD n = 0;
    HANDLE f = CreateFileA(ini, GENERIC_READ, FILE_SHARE_READ, NULL,
                           OPEN_EXISTING, 0, NULL);
    if (f != INVALID_HANDLE_VALUE) {
        ReadFile(f, buf, sizeof buf - 1, &n, NULL);
        CloseHandle(f);
    }
    buf[n] = 0;
    put("file:\r\n");
    put(buf);
    put("end of file\r\n");
}


static char ini2[] = "C:\\PRF\\T2.INI";

/* T2.INI made again with the text that has sections with spaces in
   their brackets. */
static void reset2(void)
{
    static const char text[] =
        "[ sec2 ]\r\nk=three\r\n[ ]\r\nz=1\r\n[a]\r\nb=2\r\n";
    DWORD n;
    HANDLE f = CreateFileA(ini2, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0,
                           NULL);
    WriteFile(f, text, sizeof text - 1, &n, NULL);
    CloseHandle(f);
}

/* The list at `buf`, n characters, its zeros written as '|'. */
static void list(const char *what, const char *buf, DWORD n)
{
    char line[600];
    DWORD i;
    int at = wsprintfA(line, "%s = %lu \"", what, n);
    for (i = 0; i < n && at < 580; i++)
        line[at++] = buf[i] ? buf[i] : '|';
    line[at++] = '"';
    line[at++] = '\r';
    line[at++] = '\n';
    line[at] = 0;
    put(line);
}

/* T2.INI's text, after Windows has written what it holds. */
static void dump2(const char *after)
{
    char buf[512];
    DWORD n = 0;
    HANDLE f;
    WritePrivateProfileStringA(NULL, NULL, NULL, ini2);
    f = CreateFileA(ini2, GENERIC_READ, FILE_SHARE_READ, NULL,
                    OPEN_EXISTING, 0, NULL);
    if (f != INVALID_HANDLE_VALUE) {
        ReadFile(f, buf, sizeof buf - 1, &n, NULL);
        CloseHandle(f);
    }
    buf[n] = 0;
    put("file after ");
    put(after);
    put(":\r\n");
    put(buf);
    put("end of file\r\n");
}

static void write2(const char *section, const char *key, const char *value)
{
    char line[200];
    BOOL ok;
    reset2();
    ok = WritePrivateProfileStringA(section, key, value, ini2);
    wsprintfA(line, "WPPS([%s], <%s>, <%s>)", section ? section : "NULL",
              key ? key : "NULL", value ? value : "NULL");
    dump2(line);
    wsprintfA(line, "  returned %d\r\n", ok);
    put(line);
}

static void sections2(void)
{
    char buf[256];
    DWORD n;
    reset2();
    n = GetPrivateProfileSectionNamesA(buf, sizeof buf, ini2);
    list("GPPSectionNames", buf, n);
    n = GetPrivateProfileSectionNamesA(buf, sizeof buf, ini);
    list("GPPSectionNames(T.INI)", buf, n);
    n = GetPrivateProfileSectionA("sec2", buf, sizeof buf, ini2);
    list("GPPSection([sec2])", buf, n);
    n = GetPrivateProfileSectionA(" sec2 ", buf, sizeof buf, ini2);
    list("GPPSection([ sec2 ])", buf, n);
    n = GetPrivateProfileSectionA("a ", buf, sizeof buf, ini2);
    list("GPPSection([a ])", buf, n);
    n = GetPrivateProfileSectionA(" ", buf, sizeof buf, ini2);
    list("GPPSection([ ])", buf, n);
    n = GetPrivateProfileSectionA("", buf, sizeof buf, ini2);
    list("GPPSection([])", buf, n);
    n = GetPrivateProfileStringA("a ", NULL, "", buf, sizeof buf, ini2);
    list("GPPS([a ], NULL)", buf, n);
    n = GetPrivateProfileStringA(" sec2 ", NULL, "", buf, sizeof buf, ini2);
    list("GPPS([ sec2 ], NULL)", buf, n);
}

void start(void)
{
    static const char text[] =
        "[init]\r\nmain=!..\\system\\\r\ncdaudio=1\r\n"
        "  spaced key  = two\r\n[ sec2 ]\r\nk=three\r\n";
    DWORD n;
    HANDLE f;
    out = CreateFileA("C:\\PRF\\PRF.TXT", GENERIC_WRITE, 0, NULL,
                      CREATE_ALWAYS, 0, NULL);
    f = CreateFileA(ini, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    WriteFile(f, text, sizeof text - 1, &n, NULL);
    CloseHandle(f);

    fmt("main%1.0d", 0);
    fmt("main%1.0d", 1);
    fmt("main%1.0d", 12);
    fmt("main%.0d", 0);
    fmt("main%.0d", 3);
    fmt("main%2.0d", 0);
    fmt("main%.0u", 0);
    fmt("main%.0x", 0);
    fmt("main%.1d", 0);

    get("init", "main");
    get("init", "main ");
    get("init", " main");
    get("init", "  main  ");
    get("init", "main\t");
    get("init ", "main");
    get(" init", "main");
    get("init", "spaced key");
    get("init", " spaced key ");
    get("init", "spaced  key");
    get("sec2", "k");
    get(" sec2 ", "k ");
    get("init", " ");
    get("init", "");
    get_int("init", "cdaudio ");
    get_int(" init ", " cdaudio");

    WritePrivateProfileStringA(" init ", " added ", "four", ini);
    WritePrivateProfileStringA("init", "cdaudio ", "5", ini);
    WritePrivateProfileStringA(" new ", " fresh ", "six", ini);
    get("init", "added");
    get("new", "fresh");
    dump();

    sections2();
    write2("sec2", "k", "four");
    write2(" sec2 ", "k", "five");
    write2(" sec2 ", " k ", "six");
    write2("a ", " b ", "seven");
    write2("a", "new ", "eight");
    write2(" new ", " fresh ", "nine");
    write2(" a", "b", "ten");
    write2("a", " b", "eleven");
    write2("\ta", "b", "twelve");
    write2("sec2", NULL, NULL);
    write2(" sec2 ", NULL, NULL);
    write2("a ", NULL, NULL);
    write2("a", " b ", NULL);
    put("done\r\n");
    CloseHandle(out);
    ExitProcess(0);
}
