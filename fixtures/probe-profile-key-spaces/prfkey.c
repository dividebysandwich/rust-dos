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
    put("done\r\n");
    CloseHandle(out);
    ExitProcess(0);
}
