/* SHELLERR.EXE: what ShellExecuteExA and ShellExecuteA return and leave
   as the last error when they can't open a file, on Windows 98 SE.
   Metal Gear Solid's setup shows the system's message for the last error
   when its readme doesn't open (#4048).

   The types .zz1 to .zz6 are the probe's own: one whose key names a type
   without a key, one whose type has no verbs, one whose program isn't
   there, one whose program isn't a program, one whose program imports
   from a DLL that isn't there, and one whose program's folder isn't
   there. Each case runs through ShellExecuteExA with fMask 0,
   SEE_MASK_FLAG_NO_UI (400h), SEE_MASK_NOCLOSEPROCESS (40h) and both,
   through ShellExecuteA, and, without a verb, through FindExecutableA.
   Then come a class named with SEE_MASK_CLASSNAME, a URL of a scheme
   that nothing registers, and a shortcut to a program that isn't there.
   The last error is set to 1234 before each call. A second thread logs
   each dialog box that shows in the meantime and cancels it. Last come
   the URL schemes that have an open command, from a list of common ones.
   Writes C:\PRB\SHELLERR.TXT. Built without the C runtime (build.cmd). */
#define COBJMACROS
#define CINTERFACE
#include <windows.h>
#include <shlobj.h>
#include <shellapi.h>

static HANDLE log;
static HANDLE turn; /* a mutex: both threads write the log */
static volatile LONG boxes;
static volatile LONG ended;

static void put(const char *fmt, ...)
{
    static char line[1100];
    DWORD w;
    int n;
    va_list ap;
    WaitForSingleObject(turn, INFINITE);
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
    ReleaseMutex(turn);
}

/* A dialog box on the screen: logged once, then cancelled until it goes. */
static BOOL CALLBACK each(HWND hwnd, LPARAM lp)
{
    static HWND seen;
    char class[64], title[200];
    if (!IsWindowVisible(hwnd))
        return TRUE;
    GetClassNameA(hwnd, class, sizeof(class));
    if (lstrcmpA(class, "#32770"))
        return TRUE;
    if (hwnd != seen) {
        seen = hwnd;
        InterlockedIncrement((LONG *)&boxes);
        GetWindowTextA(hwnd, title, sizeof(title));
        put("    box \"%s\", %s\r\n", title,
            GetDlgItem(hwnd, IDCANCEL) ? "with Cancel" : "no Cancel");
    }
    PostMessageA(hwnd, WM_COMMAND, IDCANCEL, 0);
    PostMessageA(hwnd, WM_COMMAND, IDOK, 0);
    return TRUE;
}

static DWORD WINAPI watch(void *arg)
{
    while (!ended) {
        Sleep(400);
        EnumWindows(each, 0);
    }
    return 0;
}

static void run_class(const char *what, const char *verb, const char *file,
                      const char *directory, const char *class)
{
    static const DWORD masks[] = {0, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOCLOSEPROCESS,
                                  SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI};
    int i;
    DWORD r, e;
    put("%s\r\n", what);
    for (i = 0; i < 4; i++) {
        SHELLEXECUTEINFOA info;
        char *p = (char *)&info;
        DWORD n;
        for (n = 0; n < sizeof(info); n++)
            ((volatile char *)p)[n] = 0;
        info.cbSize = sizeof(info);
        info.fMask = masks[i] | (class ? SEE_MASK_CLASSNAME : 0);
        info.lpClass = class;
        info.lpVerb = verb;
        info.lpFile = file;
        info.lpDirectory = directory;
        info.nShow = SW_SHOWNORMAL;
        info.hInstApp = (HINSTANCE)77;
        boxes = 0;
        SetLastError(1234);
        r = ShellExecuteExA(&info);
        e = GetLastError();
        put("  ShellExecuteExA %lXh: %lu, hInstApp %lu, error %lu, process %s, %ld boxes\r\n",
            info.fMask, r, (DWORD)info.hInstApp, e, info.hProcess ? "yes" : "no", boxes);
        if (info.hProcess)
            CloseHandle(info.hProcess);
    }
    if (class)
        return;
    boxes = 0;
    SetLastError(1234);
    r = (DWORD)ShellExecuteA(0, verb, file, 0, directory, SW_SHOWNORMAL);
    e = GetLastError();
    put("  ShellExecuteA: %lu, error %lu, %ld boxes\r\n", r, e, boxes);
    if (!verb) {
        char found[MAX_PATH];
        found[0] = 0;
        SetLastError(1234);
        r = (DWORD)FindExecutableA(file, directory, found);
        e = GetLastError();
        put("  FindExecutableA: %lu, error %lu, \"%s\"\r\n", r > 32 ? 33 : r, e, found);
    }
}

static void run(const char *what, const char *verb, const char *file, const char *directory)
{
    run_class(what, verb, file, directory, 0);
}

static void set(const char *key, const char *value)
{
    RegSetValueA(HKEY_CLASSES_ROOT, key, REG_SZ, value, lstrlenA(value));
}

static void make(const char *name, const void *data, DWORD size)
{
    DWORD w;
    HANDLE f = CreateFileA(name, GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    WriteFile(f, data, size, &w, 0);
    CloseHandle(f);
}

/* A copy of this program that imports from SHELLQQ.DLL. */
static void make_unlinked(const char *name)
{
    static char image[0x10000];
    char self[MAX_PATH];
    DWORD n = 0, i;
    HANDLE f;
    GetModuleFileNameA(0, self, sizeof(self));
    f = CreateFileA(self, GENERIC_READ, FILE_SHARE_READ, 0, OPEN_EXISTING, 0, 0);
    ReadFile(f, image, sizeof(image), &n, 0);
    CloseHandle(f);
    for (i = 0; i + 8 < n; i++)
        if ((image[i] & 0xDF) == 'S' && (image[i + 1] & 0xDF) == 'H' &&
            (image[i + 2] & 0xDF) == 'E' && (image[i + 3] & 0xDF) == 'L' &&
            (image[i + 4] & 0xDF) == 'L' && image[i + 5] == '3' && image[i + 6] == '2' &&
            image[i + 7] == '.')
            image[i + 5] = image[i + 6] = 'Q';
    make(name, image, n);
}

/* A shortcut at `name` to a program that isn't there. */
static HRESULT make_link(const WCHAR *name)
{
    static const GUID class = {0x00021401, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
    static const GUID link_id = {0x000214EE, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
    static const GUID file_id = {0x0000010B, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
    IShellLinkA *link;
    IPersistFile *file;
    HRESULT r;
    CoInitialize(0);
    r = CoCreateInstance(&class, 0, CLSCTX_INPROC_SERVER, &link_id, (void **)&link);
    if (r)
        return r;
    link->lpVtbl->SetPath(link, "C:\\PRB\\GONE.EXE");
    r = link->lpVtbl->QueryInterface(link, &file_id, (void **)&file);
    if (!r) {
        r = file->lpVtbl->Save(file, name, TRUE);
        file->lpVtbl->Release(file);
    }
    link->lpVtbl->Release(link);
    return r;
}

/* Which of some common URL schemes have an open command. */
static void schemes(void)
{
    static const char *const names[] = {
        "http", "https", "ftp", "file", "gopher", "mailto", "news",
        "nntp", "snews", "telnet", "rlogin", "mms", "ldap", "callto",
    };
    char path[80];
    unsigned i;
    put("URL schemes with an open command:");
    for (i = 0; i < sizeof names / sizeof names[0]; i++) {
        HKEY key;
        wsprintfA(path, "%s\\shell\\open\\command", names[i]);
        if (RegOpenKeyExA(HKEY_CLASSES_ROOT, path, 0, KEY_READ, &key))
            continue;
        put(" %s", names[i]);
        RegCloseKey(key);
    }
    put("\r\n");
}

void start(void)
{
    /* A PE file for the Alpha. */
    static DWORD alpha[128] = {0x00005A4D};
    DWORD id;
    turn = CreateMutexA(0, FALSE, 0);
    log = CreateFileA("C:\\PRB\\SHELLERR.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS,
                      0, 0);
    alpha[15] = 64;
    alpha[16] = 0x00004550;
    alpha[17] = 0x00010184;
    alpha[21] = 0x010200E0;
    alpha[22] = 0x0000010B;
    make("C:\\PRB\\BAD.EXE", alpha, sizeof(alpha));
    make("C:\\PRB\\A.ZZ0", "x", 1);
    make("C:\\PRB\\A.ZZ1", "x", 1);
    make("C:\\PRB\\A.ZZ2", "x", 1);
    make("C:\\PRB\\A.ZZ3", "x", 1);
    make("C:\\PRB\\A.ZZ4", "x", 1);
    make("C:\\PRB\\A.ZZ5", "x", 1);
    make("C:\\PRB\\A.ZZ6", "x", 1);
    make("C:\\PRB\\NOEXT", "x", 1);
    make_unlinked("C:\\PRB\\NODLL.EXE");
    make("C:\\PRB\\A.TXT", "x", 1);
    set(".zz1", "zz1file");
    set(".zz2", "zz2file");
    set("zz2file", "Probe type");
    set(".zz3", "zz3file");
    set("zz3file\\shell\\open\\command", "C:\\PRB\\GONE.EXE %1");
    set(".zz4", "zz4file");
    set("zz4file\\shell\\open\\command", "C:\\PRB\\BAD.EXE %1");
    set(".zz5", "zz5file");
    set("zz5file\\shell\\open\\command", "C:\\PRB\\NODLL.EXE %1");
    set(".zz6", "zz6file");
    set("zz6file\\shell\\open\\command", "C:\\GONE\\A.EXE %1");
    put("link %08lX\r\n", make_link(L"C:\\PRB\\GONE.LNK"));
    CloseHandle(CreateThread(0, 0, watch, 0, 0, &id));

    run("no key for the extension", 0, "C:\\PRB\\A.ZZ0", 0);
    run("no extension", 0, "C:\\PRB\\NOEXT", 0);
    run("a type without a key", 0, "C:\\PRB\\A.ZZ1", 0);
    run("a type without verbs", 0, "C:\\PRB\\A.ZZ2", 0);
    run("a type whose program is missing", 0, "C:\\PRB\\A.ZZ3", 0);
    run("a type whose program is bad", 0, "C:\\PRB\\A.ZZ4", 0);
    run("a type whose program lacks a DLL", 0, "C:\\PRB\\A.ZZ5", 0);
    run("a type whose program's folder is missing", 0, "C:\\PRB\\A.ZZ6", 0);
    run("a verb the type lacks", "frob", "C:\\PRB\\A.TXT", 0);
    run("a missing document", 0, "C:\\PRB\\GONE.TXT", 0);
    run("a missing document of no type", 0, "C:\\PRB\\GONE.ZZ0", 0);
    run("a missing program", 0, "C:\\PRB\\GONE.EXE", 0);
    run("a missing program by name", 0, "GONE.EXE", 0);
    run("a document in a missing folder", 0, "C:\\GONE\\A.TXT", 0);
    run("a program in a missing folder", 0, "C:\\GONE\\A.EXE", 0);
    run("a bad program", 0, "C:\\PRB\\BAD.EXE", 0);
    run("a program that lacks a DLL", 0, "C:\\PRB\\NODLL.EXE", 0);
    run_class("a class without a key", 0, "C:\\PRB\\A.ZZ0", 0, "zz1file");
    run_class("a class whose program is missing", 0, "C:\\PRB\\A.ZZ0", 0, "zz3file");
    run("a URL of no scheme's", 0, "zzqq:thing", 0);
    run("a shortcut to a missing program", 0, "C:\\PRB\\GONE.LNK", 0);
    run("a missing document, with a missing directory", 0, "GONE.TXT", "C:\\GONE");
    ended = 1;
    Sleep(800);
    schemes();
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
