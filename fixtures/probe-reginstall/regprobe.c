/* REGPROBE.EXE: what MSXML 3's registration needs of Windows 98 SE.
   msxml3.dll's DllMain calls SHLWAPI's ordinals 83 and 51, and its
   DllRegisterServer calls ordinal 66 and ADVPACK's RegInstall. This
   calls the ordinals, which Wine names GetModuleHandleWrapW,
   CreateEventWrapW and FindResourceWrapW, and compares what they give
   with KERNEL32's ANSI functions. Then it has
   RegInstall install sections of the INF in REGDLL.DLL's REGINST
   resource, with and without a table of strings, from this folder and
   from the system folder, and logs the registry values that it writes.
   Writes C:\REGPROBE\REGPROBE.TXT. Built without the C runtime. */
#include <windows.h>

typedef HMODULE(WINAPI *GetModuleHandleWrapW)(const WCHAR *);
typedef HANDLE(WINAPI *CreateEventWrapW)(SECURITY_ATTRIBUTES *, BOOL, BOOL, const WCHAR *);
typedef HRSRC(WINAPI *FindResourceWrapW)(HMODULE, const WCHAR *, const WCHAR *);

typedef struct {
    char *name;
    char *value;
} STRENTRYA;
typedef struct {
    DWORD count;
    STRENTRYA *entries;
} STRTABLEA;
typedef HRESULT(WINAPI *RegInstallA)(HMODULE, const char *, const STRTABLEA *);

static HANDLE log;

/* REGPROBE.TXT of the folder, opened to add to its end. */
static void open_log(const char *folder)
{
    char path[MAX_PATH];
    wsprintfA(path, "%s\\REGPROBE.TXT", folder);
    log = CreateFileA(path, GENERIC_WRITE, FILE_SHARE_READ, 0, OPEN_ALWAYS, 0, 0);
    SetFilePointer(log, 0, 0, FILE_END);
}

static void put(const char *fmt, ...)
{
    char line[1024];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

/* The module's handle as the log shows it: which module it is, by
   comparing with what GetModuleHandleA gives. */
static void module(const char *what, HMODULE got, HMODULE ansi, DWORD error)
{
    put("%s = %s (GetModuleHandleA gives %s), GetLastError %d\r\n", what,
        got == 0 ? "0" : got == ansi ? "the same handle" : "another handle",
        ansi == 0 ? "0" : "a handle", error);
}

static void wrap_w(void)
{
    HMODULE shlwapi = LoadLibraryA("SHLWAPI.DLL");
    GetModuleHandleWrapW gmh;
    CreateEventWrapW ce;
    HANDLE a, b, c, d, open;
    DWORD e;
    HMODULE h;
    put("SHLWAPI.DLL %s\r\n", shlwapi ? "loaded" : "not loaded");
    if (!shlwapi)
        return;
    gmh = (GetModuleHandleWrapW)GetProcAddress(shlwapi, (LPCSTR)83);
    ce = (CreateEventWrapW)GetProcAddress(shlwapi, (LPCSTR)51);
    put("ordinal 83 %s, ordinal 51 %s\r\n", gmh ? "there" : "missing", ce ? "there" : "missing");
    put("ordinal 83 is %sKERNEL32's GetModuleHandleA, ordinal 51 is %sKERNEL32's CreateEventA\r\n",
        (FARPROC)gmh == GetProcAddress(GetModuleHandleA("KERNEL32.DLL"), "GetModuleHandleA") ? "" : "not ",
        (FARPROC)ce == GetProcAddress(GetModuleHandleA("KERNEL32.DLL"), "CreateEventA") ? "" : "not ");
    if (gmh) {
        SetLastError(0);
        h = gmh(L"KERNEL32.DLL");
        e = GetLastError();
        module("#83(L\"KERNEL32.DLL\")", h, GetModuleHandleA("KERNEL32.DLL"), e);
        SetLastError(0);
        h = gmh(L"kernel32");
        e = GetLastError();
        module("#83(L\"kernel32\")", h, GetModuleHandleA("kernel32"), e);
        SetLastError(0);
        h = gmh(L"shlwapi.dll");
        e = GetLastError();
        module("#83(L\"shlwapi.dll\")", h, GetModuleHandleA("shlwapi.dll"), e);
        SetLastError(0);
        h = gmh(0);
        e = GetLastError();
        module("#83(NULL)", h, GetModuleHandleA(0), e);
        SetLastError(0);
        h = gmh(L"NOSUCH.DLL");
        e = GetLastError();
        module("#83(L\"NOSUCH.DLL\")", h, GetModuleHandleA("NOSUCH.DLL"), e);
    }
    if (ce) {
        SetLastError(0);
        a = ce(0, TRUE, FALSE, L"RegProbeEvent");
        e = GetLastError();
        put("#51(manual, not signalled, L\"RegProbeEvent\") = %s, GetLastError %d\r\n",
            a ? "a handle" : "0", e);
        SetLastError(0);
        open = OpenEventA(EVENT_ALL_ACCESS, FALSE, "RegProbeEvent");
        e = GetLastError();
        put("OpenEventA(\"RegProbeEvent\") = %s, GetLastError %d\r\n", open ? "a handle" : "0", e);
        SetLastError(0);
        d = OpenEventA(EVENT_ALL_ACCESS, FALSE, "R");
        e = GetLastError();
        put("OpenEventA(\"R\") = %s, GetLastError %d\r\n", d ? "a handle" : "0", e);
        if (d)
            CloseHandle(d);
        SetLastError(0);
        d = OpenEventA(EVENT_ALL_ACCESS, FALSE, "NoSuchEvent");
        e = GetLastError();
        put("OpenEventA(\"NoSuchEvent\") = %s, GetLastError %d\r\n", d ? "a handle" : "0", e);
        SetLastError(0);
        d = CreateEventA(0, TRUE, FALSE, "RegProbeEvent");
        e = GetLastError();
        put("CreateEventA(\"RegProbeEvent\") = %s, GetLastError %d\r\n", d ? "a handle" : "0", e);
        if (d)
            CloseHandle(d);
        if (open) {
            SetEvent(open);
            put("after SetEvent through OpenEventA's handle: wait %d, wait again %d\r\n",
                WaitForSingleObject(a, 0), WaitForSingleObject(a, 0));
            CloseHandle(open);
        }
        SetLastError(0);
        b = ce(0, FALSE, FALSE, L"RegProbeEvent");
        e = GetLastError();
        put("#51 of the same name again = %s, GetLastError %d, wait %d\r\n",
            b ? (b == a ? "the same handle" : "another handle") : "0", e,
            b ? WaitForSingleObject(b, 0) : -1);
        SetLastError(0);
        c = ce(0, FALSE, TRUE, 0);
        e = GetLastError();
        put("#51(auto, signalled, NULL) = %s, GetLastError %d, wait %d, wait again %d\r\n",
            c ? "a handle" : "0", e, c ? WaitForSingleObject(c, 0) : -1,
            c ? WaitForSingleObject(c, 0) : -1);
        if (a)
            CloseHandle(a);
        if (b)
            CloseHandle(b);
        if (c)
            CloseHandle(c);
    }
}

/* One call of ordinal 66 beside FindResourceA's with the same names. */
static void find_one(FindResourceWrapW fr, const char *what, HMODULE m,
                     const WCHAR *name, const WCHAR *type, const char *aname,
                     const char *atype)
{
    HRSRC w, a;
    DWORD ew, ea;
    SetLastError(1234);
    w = fr(m, name, type);
    ew = GetLastError();
    SetLastError(1234);
    a = FindResourceA(m, aname, atype);
    ea = GetLastError();
    put("#66(%s) = %s, GetLastError %d; FindResourceA = %s, GetLastError %d\r\n", what,
        w == 0 ? "0" : w == a ? "FindResourceA's handle" : "another handle", ew,
        a == 0 ? "0" : "a handle", ea);
}

/* Ordinal 66 (FindResourceWrapW), which msxml3.dll's DllRegisterServer
   calls with numbers for the version resource, with numbers and with
   names, beside FindResourceA. */
static void find_w(const char *folder)
{
    char path[MAX_PATH];
    HMODULE shlwapi = LoadLibraryA("SHLWAPI.DLL"), dll;
    FindResourceWrapW fr = (FindResourceWrapW)GetProcAddress(shlwapi, (LPCSTR)66);
    put("ordinal 66 %s\r\n", fr ? "there" : "missing");
    if (!fr)
        return;
    wsprintfA(path, "%s\\REGDLL.DLL", folder);
    dll = LoadLibraryA(path);
    find_one(fr, "SHLWAPI.DLL, 1, RT_VERSION", shlwapi, (const WCHAR *)1,
             (const WCHAR *)RT_VERSION, (const char *)1, (const char *)RT_VERSION);
    find_one(fr, "SHLWAPI.DLL, 2, RT_VERSION", shlwapi, (const WCHAR *)2,
             (const WCHAR *)RT_VERSION, (const char *)2, (const char *)RT_VERSION);
    find_one(fr, "REGDLL.DLL, L\"REGINST\", L\"REGINST\"", dll, L"REGINST", L"REGINST",
             "REGINST", "REGINST");
    find_one(fr, "REGDLL.DLL, L\"reginst\", L\"REGINST\"", dll, L"reginst", L"REGINST",
             "reginst", "REGINST");
    find_one(fr, "REGDLL.DLL, L\"R\", L\"R\"", dll, L"R", L"R", "R", "R");
}

/* The values under HKCU\Software\RegInstProbe, with their types. */
static void values(void)
{
    HKEY key;
    DWORD i, name_len, type, data_len;
    char name[128];
    BYTE data[600];
    LONG r = RegOpenKeyExA(HKEY_CURRENT_USER, "Software\\RegInstProbe", 0, KEY_READ, &key);
    if (r != ERROR_SUCCESS) {
        put("  the key isn't there (%d)\r\n", r);
        return;
    }
    for (i = 0;; i++) {
        name_len = sizeof name;
        data_len = sizeof data - 1;
        r = RegEnumValueA(key, i, name, &name_len, 0, &type, data, &data_len);
        if (r != ERROR_SUCCESS)
            break;
        data[data_len] = 0;
        if (type == REG_DWORD)
            put("  %s: type %d, %d bytes, %d\r\n", name, type, data_len, *(DWORD *)data);
        else if (type == REG_SZ || type == REG_EXPAND_SZ)
            put("  %s: type %d, %d bytes, '%s'\r\n", name, type, data_len, (char *)data);
        else
            put("  %s: type %d, %d bytes\r\n", name, type, data_len);
    }
    put("  %d values\r\n", i);
    RegCloseKey(key);
}

static void install(RegInstallA reg_install, HMODULE dll, const char *section,
                    const STRTABLEA *table, const char *what)
{
    HRESULT hr = reg_install(dll, section, table);
    put("RegInstall(%s, \"%s\", %s) = %08X\r\n", what, section,
        table ? table->entries[0].name : "NULL", hr);
    values();
}

static STRENTRYA entries[] = {
    {"TABLEONLY", "from the table"},
    {"BOTH", "the table's value"},
};
static STRTABLEA table = {2, entries};
/* A table that names the strings RegInstall defines itself. */
static STRENTRYA entries2[] = {
    {"_MOD_PATH", "the table's module path"},
    {"_SYS_MOD_PATH", "the table's system module path"},
};
static STRTABLEA table2 = {2, entries2};
/* One that names only _SYS_MOD_PATH. */
static STRENTRYA entries3[] = {
    {"_SYS_MOD_PATH", "the table's system module path"},
};
static STRTABLEA table3 = {1, entries3};

/* The cases, each run in a process of its own: the DLL (0 REGDLL.DLL
   of this folder, 1 its copy REGDLL2.DLL in the system folder, 2 the
   program), the section, the table, and whether the key is deleted
   first. */
static const struct {
    int dll;
    const char *section;
    const STRTABLEA *table;
    int fresh;
} cases[] = {
    {0, "Reg", &table, 1},
    {0, "Reg", 0, 1},
    {0, "Reg", &table2, 1},
    {0, "Reg", &table3, 1},
    {0, "NoSuchSection", 0, 1},
    {2, "Reg", 0, 1},
    {1, "Reg", &table, 1},
    {1, "Reg", 0, 1},
    {1, "Reg", &table2, 1},
    {1, "Reg", &table3, 1},
};
#define CASES (sizeof cases / sizeof cases[0])

static void dll_path(int which, const char *folder, char *path)
{
    if (which == 0) {
        wsprintfA(path, "%s\\REGDLL.DLL", folder);
    } else {
        GetSystemDirectoryA(path, MAX_PATH);
        lstrcatA(path, "\\REGDLL2.DLL");
    }
}

/* One case, in the child process. */
static void run_case(int i, const char *folder)
{
    static const char *names[] = {"REGDLL.DLL", "REGDLL2.DLL", "the program, which has no REGINST"};
    char path[MAX_PATH];
    HMODULE advpack = LoadLibraryA("ADVPACK.DLL");
    RegInstallA ri = advpack ? (RegInstallA)GetProcAddress(advpack, "RegInstall") : 0;
    HMODULE dll;
    if (!ri) {
        put("case %d: no RegInstall\r\n", i);
        return;
    }
    if (cases[i].fresh)
        RegDeleteKeyA(HKEY_CURRENT_USER, "Software\\RegInstProbe");
    if (cases[i].dll == 2) {
        dll = GetModuleHandleA(0);
    } else {
        dll_path(cases[i].dll, folder, path);
        dll = LoadLibraryA(path);
        if (!dll) {
            put("case %d: %s not loaded\r\n", i, path);
            return;
        }
    }
    install(ri, dll, cases[i].section, cases[i].table, names[cases[i].dll]);
}

/* Each case in a new process, given 60 s. */
static void reg_install(const char *folder, const char *self)
{
    char line[MAX_PATH + 16], here[MAX_PATH], system[MAX_PATH];
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    HMODULE advpack = LoadLibraryA("ADVPACK.DLL");
    unsigned i;
    put("ADVPACK.DLL %s, RegInstall %s\r\n", advpack ? "loaded" : "not loaded",
        advpack && GetProcAddress(advpack, "RegInstall") ? "there" : "missing");
    dll_path(0, folder, here);
    dll_path(1, folder, system);
    put("copy to the system folder: %d\r\n", CopyFileA(here, system, FALSE));
    for (i = 0; i < CASES; i++) {
        BYTE *p = (BYTE *)&si;
        unsigned k;
        for (k = 0; k < sizeof si; k++)
            p[k] = 0;
        si.cb = sizeof si;
        wsprintfA(line, "\"%s\" %d", self, i);
        CloseHandle(log);
        if (!CreateProcessA(0, line, 0, 0, FALSE, 0, 0, 0, &si, &pi)) {
            open_log(folder);
            put("case %d: not started (%d)\r\n", i, GetLastError());
            continue;
        }
        if (WaitForSingleObject(pi.hProcess, 60000) != WAIT_OBJECT_0) {
            TerminateProcess(pi.hProcess, 1);
            open_log(folder);
            put("case %d: no end in 60 s\r\n", i);
        } else {
            open_log(folder);
        }
        CloseHandle(pi.hProcess);
        CloseHandle(pi.hThread);
    }
    RegDeleteKeyA(HKEY_CURRENT_USER, "Software\\RegInstProbe");
    DeleteFileA(system);
}

void start(void)
{
    char folder[MAX_PATH], self[MAX_PATH];
    char *slash = 0, *p, *args = GetCommandLineA();
    int quoted = 0, child = -1;
    GetModuleFileNameA(0, self, sizeof self);
    lstrcpyA(folder, self);
    for (p = folder; *p; p++)
        if (*p == '\\')
            slash = p;
    if (slash)
        *slash = 0;
    /* A child's command line ends with its case's number. */
    for (p = args; *p; p++) {
        if (*p == '"')
            quoted = !quoted;
        else if (*p == ' ' && !quoted)
            break;
    }
    while (*p == ' ')
        p++;
    if (*p >= '0' && *p <= '9') {
        child = 0;
        while (*p >= '0' && *p <= '9')
            child = child * 10 + (*p++ - '0');
    }
    open_log(folder);
    if (child >= 0 && child < (int)CASES) {
        run_case(child, folder);
        CloseHandle(log);
        ExitProcess(0);
    }
    put("REGPROBE in %s\r\n", folder);
    wrap_w();
    find_w(folder);
    reg_install(folder, self);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
