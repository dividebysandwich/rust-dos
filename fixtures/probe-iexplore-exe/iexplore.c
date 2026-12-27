/* IEPROBE.EXE: where a program finds Internet Explorer on Windows 98 SE,
   as the Intel Indeo 5.11 setup on F1 World Grand Prix's CD does: the
   App Paths key of IEXPLORE.EXE, the file that key names and its version
   resource, the folder it is in and that folder's Plugins folder. Then
   what starting the file does: CreateProcessA and ShellExecuteExA with a
   page of the probe's, whether the process ends within 15 seconds, its
   exit code, and the Internet Explorer windows that open, which it then
   closes. It also logs the ActiveMovie Control's class registration and
   whether the ProductName of the file it names is "DirectShow", which
   the same setup checks when it finds no Internet Explorer. Writes C:\IEPROBE\IEPROBE.TXT. Built
   without the C runtime (build.cmd). */
#include <windows.h>
#include <shellapi.h>

static HANDLE log;

static void put(const char *fmt, ...)
{
    char line[1024];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    SetFilePointer(log, 0, 0, FILE_END);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static void zero(void *p, int n)
{
    char *c = p;
    while (n--)
        *c++ = 0;
}

static void pump(DWORD ms)
{
    DWORD end = GetTickCount() + ms;
    MSG m;
    while ((LONG)(end - GetTickCount()) > 0) {
        while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessageA(&m);
        }
        Sleep(50);
    }
}

static int has_backslash(const char *s)
{
    for (; *s; s++)
        if (*s == '\\')
            return 1;
    return 0;
}

/* Each value of the open key `k`: its name, type and data. */
static void values(HKEY k)
{
    DWORD i;
    for (i = 0;; i++) {
        char name[256], data[512];
        DWORD nl = sizeof name, dl = sizeof data - 1, type = 0;
        LONG r = RegEnumValueA(k, i, name, &nl, 0, &type, (BYTE *)data, &dl);
        if (r != ERROR_SUCCESS) {
            put("  RegEnumValueA(%lu) = %ld\r\n", i, r);
            break;
        }
        data[dl] = 0;
        /* A path or a named value's text is logged; a key's default
           text that is no path is Windows' own, and only its size is. */
        if ((type == REG_SZ || type == REG_EXPAND_SZ) && (name[0] || has_backslash(data)))
            put("  \"%s\" type %lu size %lu \"%s\"\r\n", name, type, dl, data);
        else
            put("  \"%s\" type %lu size %lu\r\n", name, type, dl);
    }
}

/* The key `path` under `root`: whether it opens, and its values. */
static void key(HKEY root, const char *rootname, const char *path)
{
    HKEY k;
    LONG r = RegOpenKeyExA(root, path, 0, KEY_READ, &k);
    put("RegOpenKeyExA(%s, \"%s\") = %ld\r\n", rootname, path, r);
    if (r != ERROR_SUCCESS)
        return;
    values(k);
    RegCloseKey(k);
}

/* The default value of `path` under `root` into `out`, or "". */
static void default_value(HKEY root, const char *path, char *out, DWORD size)
{
    HKEY k;
    out[0] = 0;
    if (RegOpenKeyExA(root, path, 0, KEY_READ, &k) != ERROR_SUCCESS)
        return;
    if (RegQueryValueExA(k, "", 0, 0, (BYTE *)out, &size) != ERROR_SUCCESS)
        out[0] = 0;
    RegCloseKey(k);
}

static char block[16384];

/* The file `path`: its attributes, and its version resource's fixed part,
   translation and the string `want` of its first translation. */
static void file(const char *path, const char *want)
{
    DWORD handle = 0, size;
    VS_FIXEDFILEINFO *fixed;
    DWORD *trans;
    char *text;
    UINT len;
    char query[128];
    put("GetFileAttributesA(\"%s\") = %08lX\r\n", path, GetFileAttributesA(path));
    size = GetFileVersionInfoSizeA((char *)path, &handle);
    put("  GetFileVersionInfoSizeA = %lu, error %lu\r\n", size, size ? 0 : GetLastError());
    if (!size || size > sizeof block)
        return;
    if (!GetFileVersionInfoA((char *)path, 0, sizeof block, block)) {
        put("  GetFileVersionInfoA failed, error %lu\r\n", GetLastError());
        return;
    }
    if (VerQueryValueA(block, "\\", (void **)&fixed, &len) && len >= sizeof *fixed) {
        put("  file %u.%u.%u.%u product %u.%u.%u.%u\r\n",
            HIWORD(fixed->dwFileVersionMS), LOWORD(fixed->dwFileVersionMS),
            HIWORD(fixed->dwFileVersionLS), LOWORD(fixed->dwFileVersionLS),
            HIWORD(fixed->dwProductVersionMS), LOWORD(fixed->dwProductVersionMS),
            HIWORD(fixed->dwProductVersionLS), LOWORD(fixed->dwProductVersionLS));
        put("  flags mask %08lX flags %08lX os %08lX type %08lX subtype %08lX\r\n",
            fixed->dwFileFlagsMask, fixed->dwFileFlags, fixed->dwFileOS,
            fixed->dwFileType, fixed->dwFileSubtype);
    } else {
        put("  no fixed part\r\n");
    }
    if (!VerQueryValueA(block, "\\VarFileInfo\\Translation", (void **)&trans, &len) || len < 4) {
        put("  no translation\r\n");
        return;
    }
    put("  translation %04X %04X\r\n", LOWORD(*trans), HIWORD(*trans));
    if (!want)
        return;
    wsprintfA(query, "\\StringFileInfo\\%04X%04X\\%s", LOWORD(*trans), HIWORD(*trans), want);
    /* Windows' own text stays out of the log: its length, and whether it
       is the one the Indeo setup's isdshow.exe looks for. */
    if (VerQueryValueA(block, query, (void **)&text, &len))
        put("  %s: %d characters, \"DirectShow\": %s\r\n", want, lstrlenA(text),
            lstrcmpA(text, "DirectShow") ? "no" : "yes");
    else
        put("  %s: none\r\n", want);
}

/* The Internet Explorer windows that are open, closed after they are
   logged. */
static BOOL CALLBACK each(HWND h, LPARAM l)
{
    char cls[64];
    GetClassNameA(h, cls, sizeof cls);
    if (lstrcmpA(cls, "IEFrame") && lstrcmpA(cls, "CabinetWClass"))
        return TRUE;
    put("  window %s%s\r\n", cls, IsWindowVisible(h) ? " visible" : "");
    PostMessageA(h, WM_CLOSE, 0, 0);
    ++*(int *)l;
    return TRUE;
}

static void ended(HANDLE p)
{
    DWORD r, code = 0;
    int n = 0;
    if (!p) {
        put("  no process handle\r\n");
    } else {
        r = WaitForSingleObject(p, 15000);
        if (r == WAIT_OBJECT_0) {
            GetExitCodeProcess(p, &code);
            put("  ended, exit code %08lX\r\n", code);
        } else {
            put("  still running after 15 s\r\n");
        }
    }
    EnumWindows(each, (LPARAM)&n);
    put("  browser windows: %d\r\n", n);
    if (p) {
        r = WaitForSingleObject(p, 10000);
        if (r == WAIT_OBJECT_0) {
            GetExitCodeProcess(p, &code);
            put("  after WM_CLOSE: ended, exit code %08lX\r\n", code);
        } else {
            put("  after WM_CLOSE: still running, terminated\r\n");
            TerminateProcess(p, 0);
        }
        CloseHandle(p);
    }
    pump(2000);
}

static const char page[] = "<html><head><title>probe</title></head><body>probe</body></html>";

void start(void)
{
    char path[MAX_PATH], line[2 * MAX_PATH], folder[MAX_PATH], shortname[MAX_PATH];
    char *found = 0;
    DWORD n, w;
    HANDLE h;
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    SHELLEXECUTEINFOA sei;
    BOOL ok;

    CreateDirectoryA("C:\\IEPROBE", 0);
    log = CreateFileA("C:\\IEPROBE\\IEPROBE.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, 0);
    h = CreateFileA("C:\\IEPROBE\\PAGE.HTM", GENERIC_WRITE, 0, 0, CREATE_ALWAYS,
                    FILE_ATTRIBUTE_NORMAL, 0);
    WriteFile(h, page, sizeof page - 1, &w, 0);
    CloseHandle(h);

    /* 1: the App Paths key, as the setup reads it, and its value's file. */
    key(HKEY_LOCAL_MACHINE, "HKLM",
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths\\iexplore.exe");
    default_value(HKEY_LOCAL_MACHINE,
                  "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths\\IEXPLORE.EXE",
                  path, sizeof path);
    put("App Paths default = \"%s\"\r\n", path);
    if (path[0])
        file(path, "ProductName");

    /* 2: the folder by its long name, its short name, and Plugins. */
    lstrcpyA(folder, "C:\\Program Files\\Internet Explorer");
    put("GetFileAttributesA(\"%s\") = %08lX\r\n", folder, GetFileAttributesA(folder));
    n = GetShortPathNameA(folder, shortname, sizeof shortname);
    put("GetShortPathNameA = %lu \"%s\"\r\n", n, n ? shortname : "");
    file("C:\\Program Files\\Internet Explorer\\IEXPLORE.EXE", 0);
    put("GetFileAttributesA(Plugins) = %08lX\r\n",
        GetFileAttributesA("C:\\Program Files\\Internet Explorer\\Plugins"));
    n = SearchPathA(0, "IEXPLORE.EXE", 0, sizeof line, line, &found);
    put("SearchPathA(NULL, \"IEXPLORE.EXE\") = %lu\r\n", n);

    /* 3: started by its path, with a page. */
    if (path[0]) {
        wsprintfA(line, "%s C:\\IEPROBE\\PAGE.HTM", path);
        zero(&si, sizeof si);
        si.cb = sizeof si;
        zero(&pi, sizeof pi);
        ok = CreateProcessA(0, line, 0, 0, FALSE, 0, 0, 0, &si, &pi);
        put("CreateProcessA(\"<App Paths default> C:\\IEPROBE\\PAGE.HTM\") = %d, error %lu\r\n",
            ok, ok ? 0 : GetLastError());
        if (ok)
            CloseHandle(pi.hThread);
        ended(ok ? pi.hProcess : 0);
    }

    /* 4: ShellExecuteExA of the bare name, which App Paths resolves. */
    zero(&sei, sizeof sei);
    sei.cbSize = sizeof sei;
    sei.fMask = SEE_MASK_NOCLOSEPROCESS;
    sei.lpFile = "IEXPLORE.EXE";
    sei.lpParameters = "C:\\IEPROBE\\PAGE.HTM";
    sei.nShow = SW_SHOWNORMAL;
    ok = ShellExecuteExA(&sei);
    put("ShellExecuteExA(\"IEXPLORE.EXE\", page) = %d, error %lu, hInstApp %lu, hProcess %s\r\n",
        ok, ok ? 0 : GetLastError(), (DWORD)sei.hInstApp, sei.hProcess ? "set" : "null");
    ended(ok ? sei.hProcess : 0);

    /* 5: the ActiveMovie Control's class and its file's ProductName. */
    key(HKEY_CLASSES_ROOT, "HKCR", "CLSID\\{05589FA1-C356-11CE-BF01-00AA0055595A}");
    key(HKEY_CLASSES_ROOT, "HKCR",
        "CLSID\\{05589FA1-C356-11CE-BF01-00AA0055595A}\\InprocServer32");
    default_value(HKEY_CLASSES_ROOT,
                  "CLSID\\{05589FA1-C356-11CE-BF01-00AA0055595A}\\InprocServer32", path,
                  sizeof path);
    if (path[0])
        file(path, "ProductName");

    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
