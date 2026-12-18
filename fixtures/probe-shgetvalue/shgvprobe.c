/* SHGVPROBE.EXE: SHLWAPI's SHGetValueA and SHGetValueW, which Flying
   Heroes' patch 1.10 imports. Makes HKCU\Software\SHGVProbe with values
   of each type, then logs what each call returns and writes: the result,
   the type, the size and the bytes of the buffer, which is filled with
   'x' (or 0x7878 for W) first, and the last error, set to 1234 before
   each call. Writes SHGVPROBE.TXT next to the program. Built without the
   C runtime. */
#include <windows.h>

typedef LONG(WINAPI *GetValueAFn)(HKEY, const char *, const char *, DWORD *, void *, DWORD *);
typedef LONG(WINAPI *GetValueWFn)(HKEY, const WCHAR *, const WCHAR *, DWORD *, void *, DWORD *);

static HANDLE log;

static void put(const char *fmt, ...)
{
    char line[2048];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(log, line, n, &w, 0);
}

/* `n` bytes of `data` as hex, or "-" for none. */
static void hex(const unsigned char *data, DWORD n, char *out)
{
    DWORD i;
    if (n == 0)
        lstrcpyA(out, "-");
    for (i = 0; i < n && i < 64; i++)
        out += wsprintfA(out, "%02x", data[i]);
    *out = 0;
}

/* Flags for which pointers the call gets: */
#define SKIP_TYPE 1
#define SKIP_DATA 2
#define SKIP_SIZE 4

/* SHGetValueA(hkey, sub, value, ...) with a buffer of `room` bytes.
   `label` names the case in the log. */
static void get_a(GetValueAFn f, const char *label, HKEY hkey, const char *sub,
                  const char *value, DWORD room, int flags)
{
    unsigned char buf[300];
    char h[200];
    DWORD type = 0xAAAA, size = room, e, i;
    LONG r;
    for (i = 0; i < sizeof buf; i++)
        buf[i] = 'x';
    SetLastError(1234);
    r = f(hkey, sub, value, (flags & SKIP_TYPE) ? 0 : &type, (flags & SKIP_DATA) ? 0 : buf,
          (flags & SKIP_SIZE) ? 0 : &size);
    e = GetLastError();
    hex(buf, (flags & SKIP_DATA) ? 0 : (room + 2 < sizeof buf ? room + 2 : sizeof buf), h);
    put("A %s: r=%ld type=%lx size=%lu err=%lu buf=%s\r\n", label, r, type, size, e, h);
}

/* RegQueryValueExA(hkey, value, ...), logged as get_a logs. */
static void query_a(const char *label, HKEY hkey, const char *value, DWORD room)
{
    unsigned char buf[300];
    char h[200];
    DWORD type = 0xAAAA, size = room, e, i;
    LONG r;
    for (i = 0; i < sizeof buf; i++)
        buf[i] = 'x';
    SetLastError(1234);
    r = RegQueryValueExA(hkey, value, 0, &type, buf, &size);
    e = GetLastError();
    hex(buf, room + 2, h);
    put("Q %s: r=%ld type=%lx size=%lu err=%lu buf=%s\r\n", label, r, type, size, e, h);
}

static void get_w(GetValueWFn f, const char *label, HKEY hkey, const WCHAR *sub,
                  const WCHAR *value, DWORD room, int flags)
{
    unsigned char buf[300];
    char h[200];
    DWORD type = 0xAAAA, size = room, e, i;
    LONG r;
    for (i = 0; i < sizeof buf; i++)
        buf[i] = 'x';
    SetLastError(1234);
    r = f(hkey, sub, value, (flags & SKIP_TYPE) ? 0 : &type, (flags & SKIP_DATA) ? 0 : buf,
          (flags & SKIP_SIZE) ? 0 : &size);
    e = GetLastError();
    hex(buf, (flags & SKIP_DATA) ? 0 : (room + 2 < sizeof buf ? room + 2 : sizeof buf), h);
    put("W %s: r=%ld type=%lx size=%lu err=%lu buf=%s\r\n", label, r, type, size, e, h);
}

void start(void)
{
    char path[MAX_PATH], *p;
    HMODULE shlwapi;
    GetValueAFn ga;
    GetValueWFn gw;
    HKEY key, opened;
    DWORD d = 0x12345678;
    static const unsigned char bin[3] = {1, 2, 3};
    static const char expand[] = "%WINDIR%\\x";
    GetModuleFileNameA(0, path, MAX_PATH);
    for (p = path + lstrlenA(path); p > path && p[-1] != '\\'; p--)
        ;
    p[-1] = 0;
    SetCurrentDirectoryA(path);
    lstrcatA(path, "\\SHGVPROBE.TXT");
    log = CreateFileA(path, GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);

    RegDeleteKeyA(HKEY_CURRENT_USER, "Software\\SHGVProbe");
    RegCreateKeyExA(HKEY_CURRENT_USER, "Software\\SHGVProbe", 0, 0, 0, KEY_ALL_ACCESS, 0, &key, 0);
    RegSetValueExA(key, "sz", 0, REG_SZ, (const BYTE *)"abc", 4);
    RegSetValueExA(key, "dword", 0, REG_DWORD, (const BYTE *)&d, 4);
    RegSetValueExA(key, "bin", 0, REG_BINARY, bin, 3);
    RegSetValueExA(key, "expand", 0, REG_EXPAND_SZ, (const BYTE *)expand, sizeof expand);
    RegSetValueExA(key, "empty", 0, REG_SZ, (const BYTE *)"", 1);
    RegSetValueExA(key, "long", 0, REG_EXPAND_SZ, (const BYTE *)"%WINDIR%\\abcdefghij", 20);
    RegSetValueExA(key, "plain", 0, REG_EXPAND_SZ, (const BYTE *)"plain", 6);
    RegSetValueExA(key, "novar", 0, REG_EXPAND_SZ, (const BYTE *)"%NOVAR%x", 9);
    SetEnvironmentVariableA("SHGVS", "s");
    RegSetValueExA(key, "shrink", 0, REG_EXPAND_SZ, (const BYTE *)"%SHGVS%%SHGVS%", 15);
    RegSetValueExA(key, "win", 0, REG_EXPAND_SZ, (const BYTE *)"%WINDIR%", 9);
    RegSetValueExA(key, "abwin", 0, REG_EXPAND_SZ, (const BYTE *)"ab%WINDIR%", 11);
    RegCreateKeyExA(key, "Sub", 0, 0, 0, KEY_ALL_ACCESS, 0, &opened, 0);
    RegSetValueExA(opened, "", 0, REG_SZ, (const BYTE *)"deflt", 6);
    RegCloseKey(opened);
    GetEnvironmentVariableA("WINDIR", path, MAX_PATH);
    put("SHGVPROBE, WINDIR=%s\r\n", path);

    shlwapi = LoadLibraryA("SHLWAPI.DLL");
    ga = (GetValueAFn)GetProcAddress(shlwapi, "SHGetValueA");
    gw = (GetValueWFn)GetProcAddress(shlwapi, "SHGetValueW");
    put("SHGetValueA %s, SHGetValueW %s\r\n", ga ? "there" : "missing", gw ? "there" : "missing");
    if (ga) {
        get_a(ga, "sz", HKEY_CURRENT_USER, "Software\\SHGVProbe", "sz", 16, 0);
        get_a(ga, "sz exact", HKEY_CURRENT_USER, "Software\\SHGVProbe", "sz", 4, 0);
        get_a(ga, "sz short", HKEY_CURRENT_USER, "Software\\SHGVProbe", "sz", 3, 0);
        get_a(ga, "sz no data", HKEY_CURRENT_USER, "Software\\SHGVProbe", "sz", 0, SKIP_DATA);
        get_a(ga, "sz no data no size", HKEY_CURRENT_USER, "Software\\SHGVProbe", "sz", 0,
              SKIP_DATA | SKIP_SIZE);
        get_a(ga, "sz no type", HKEY_CURRENT_USER, "Software\\SHGVProbe", "sz", 16, SKIP_TYPE);
        get_a(ga, "dword", HKEY_CURRENT_USER, "Software\\SHGVProbe", "dword", 16, 0);
        get_a(ga, "bin", HKEY_CURRENT_USER, "Software\\SHGVProbe", "bin", 16, 0);
        get_a(ga, "empty", HKEY_CURRENT_USER, "Software\\SHGVProbe", "empty", 16, 0);
        get_a(ga, "expand", HKEY_CURRENT_USER, "Software\\SHGVProbe", "expand", 64, 0);
        get_a(ga, "expand short", HKEY_CURRENT_USER, "Software\\SHGVProbe", "expand", 12, 0);
        get_a(ga, "expand no data", HKEY_CURRENT_USER, "Software\\SHGVProbe", "expand", 0,
              SKIP_DATA);
        get_a(ga, "expand room 1", HKEY_CURRENT_USER, "Software\\SHGVProbe", "expand", 1, 0);
        get_a(ga, "expand room 5", HKEY_CURRENT_USER, "Software\\SHGVProbe", "expand", 5, 0);
        get_a(ga, "expand room 10", HKEY_CURRENT_USER, "Software\\SHGVProbe", "expand", 10, 0);
        get_a(ga, "expand room 11", HKEY_CURRENT_USER, "Software\\SHGVProbe", "expand", 11, 0);
        get_a(ga, "expand room 13", HKEY_CURRENT_USER, "Software\\SHGVProbe", "expand", 13, 0);
        get_a(ga, "expand no type", HKEY_CURRENT_USER, "Software\\SHGVProbe", "expand", 64,
              SKIP_TYPE);
        get_a(ga, "long room 15", HKEY_CURRENT_USER, "Software\\SHGVProbe", "long", 15, 0);
        get_a(ga, "long room 20", HKEY_CURRENT_USER, "Software\\SHGVProbe", "long", 20, 0);
        get_a(ga, "long room 21", HKEY_CURRENT_USER, "Software\\SHGVProbe", "long", 21, 0);
        get_a(ga, "long room 22", HKEY_CURRENT_USER, "Software\\SHGVProbe", "long", 22, 0);
        get_a(ga, "long no data", HKEY_CURRENT_USER, "Software\\SHGVProbe", "long", 0, SKIP_DATA);
        get_a(ga, "plain", HKEY_CURRENT_USER, "Software\\SHGVProbe", "plain", 16, 0);
        get_a(ga, "plain room 3", HKEY_CURRENT_USER, "Software\\SHGVProbe", "plain", 3, 0);
        get_a(ga, "novar", HKEY_CURRENT_USER, "Software\\SHGVProbe", "novar", 16, 0);
        get_a(ga, "shrink", HKEY_CURRENT_USER, "Software\\SHGVProbe", "shrink", 16, 0);
        get_a(ga, "shrink room 3", HKEY_CURRENT_USER, "Software\\SHGVProbe", "shrink", 3, 0);
        get_a(ga, "shrink no data", HKEY_CURRENT_USER, "Software\\SHGVProbe", "shrink", 0,
              SKIP_DATA);
        get_a(ga, "win room 9", HKEY_CURRENT_USER, "Software\\SHGVProbe", "win", 9, 0);
        get_a(ga, "win room 10", HKEY_CURRENT_USER, "Software\\SHGVProbe", "win", 10, 0);
        get_a(ga, "win room 11", HKEY_CURRENT_USER, "Software\\SHGVProbe", "win", 11, 0);
        get_a(ga, "abwin room 11", HKEY_CURRENT_USER, "Software\\SHGVProbe", "abwin", 11, 0);
        get_a(ga, "abwin room 12", HKEY_CURRENT_USER, "Software\\SHGVProbe", "abwin", 12, 0);
        get_a(ga, "abwin room 13", HKEY_CURRENT_USER, "Software\\SHGVProbe", "abwin", 13, 0);
        get_a(ga, "expand no size", HKEY_CURRENT_USER, "Software\\SHGVProbe", "expand", 0,
              SKIP_DATA | SKIP_SIZE);
        get_a(ga, "missing value", HKEY_CURRENT_USER, "Software\\SHGVProbe", "nope", 16, 0);
        get_a(ga, "missing key", HKEY_CURRENT_USER, "Software\\SHGVProbe\\Nope", "sz", 16, 0);
        get_a(ga, "default set", HKEY_CURRENT_USER, "Software\\SHGVProbe\\Sub", 0, 16, 0);
        get_a(ga, "default empty name", HKEY_CURRENT_USER, "Software\\SHGVProbe\\Sub", "", 16, 0);
        get_a(ga, "default unset", HKEY_CURRENT_USER, "Software\\SHGVProbe", 0, 16, 0);
        get_a(ga, "backslash key", HKEY_CURRENT_USER, "\\Software\\SHGVProbe", "sz", 16, 0);
        get_a(ga, "bad hkey", (HKEY)0x1234, "Software\\SHGVProbe", "sz", 16, 0);
        RegOpenKeyExA(HKEY_CURRENT_USER, "Software\\SHGVProbe", 0, KEY_READ, &opened);
        get_a(ga, "null sub", opened, 0, "sz", 16, 0);
        get_a(ga, "empty sub", opened, "", "sz", 16, 0);
        RegCloseKey(opened);
    }
    {
        LONG r;
        HKEY k = 0;
        RegOpenKeyExA(HKEY_CURRENT_USER, "Software\\SHGVProbe", 0, KEY_READ, &k);
        query_a("sz", k, "sz", 16);
        query_a("sz exact", k, "sz", 4);
        query_a("empty", k, "empty", 16);
        query_a("dword", k, "dword", 16);
        query_a("expand", k, "expand", 64);
        query_a("default unset null", k, 0, 16);
        query_a("default unset empty", k, "", 16);
        query_a("missing value", k, "nope", 16);
        RegCloseKey(k);
        RegOpenKeyExA(HKEY_CURRENT_USER, "Software\\SHGVProbe\\Sub", 0, KEY_READ, &k);
        query_a("default set", k, 0, 16);
        RegCloseKey(k);
        k = (HKEY)0x5678;
        r = RegOpenKeyExA((HKEY)0x1234, "Software\\SHGVProbe", 0, KEY_READ, &k);
        put("RegOpenKeyExA bad hkey: r=%ld key=%lx\r\n", r, (DWORD)k);
        query_a("bad hkey", (HKEY)0x1234, "sz", 16);
        r = RegCloseKey((HKEY)0x1234);
        put("RegCloseKey bad hkey: r=%ld\r\n", r);
    }
    if (gw) {
        get_w(gw, "sz", HKEY_CURRENT_USER, L"Software\\SHGVProbe", L"sz", 16, 0);
        get_w(gw, "sz short", HKEY_CURRENT_USER, L"Software\\SHGVProbe", L"sz", 3, 0);
        get_w(gw, "dword", HKEY_CURRENT_USER, L"Software\\SHGVProbe", L"dword", 16, 0);
        get_w(gw, "bin", HKEY_CURRENT_USER, L"Software\\SHGVProbe", L"bin", 16, 0);
        get_w(gw, "expand", HKEY_CURRENT_USER, L"Software\\SHGVProbe", L"expand", 64, 0);
        get_w(gw, "missing value", HKEY_CURRENT_USER, L"Software\\SHGVProbe", L"nope", 16, 0);
        get_w(gw, "missing key", HKEY_CURRENT_USER, L"Software\\SHGVProbe\\Nope", L"sz", 16, 0);
    }
    {
        /* Each source with every room from 0 to its expansion's size + 1. */
        static const char *const sources[] = {expand,       "ab%WINDIR%cd", "%NOVAR%xy",
                                              "abc",        "%WINDIR%%WINDIR%", "50%",
                                              "a%SHGVS%b%SHGVS%", "%NOVAR%WINDIR%",
                                              "a%%b"};
        unsigned char buf[64];
        char h[200];
        DWORD i, j, r, room, need;
        for (i = 0; i < sizeof sources / sizeof sources[0]; i++) {
            need = ExpandEnvironmentStringsA(sources[i], (char *)buf, sizeof buf);
            for (room = 0; room <= need + 1; room++) {
                for (j = 0; j < sizeof buf; j++)
                    buf[j] = 'x';
                SetLastError(1234);
                r = ExpandEnvironmentStringsA(sources[i], (char *)buf, room);
                j = GetLastError();
                hex(buf, need + 2, h);
                put("ExpandEnvironmentStringsA \"%s\" room %lu: r=%lu err=%lu buf=%s\r\n",
                    sources[i], room, r, j, h);
            }
        }
    }
    RegDeleteKeyA(HKEY_CURRENT_USER, "Software\\SHGVProbe");
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
