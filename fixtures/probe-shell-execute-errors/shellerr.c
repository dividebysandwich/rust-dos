/* SHELLERR.EXE: what ShellExecuteExA and ShellExecuteA return and leave
   as the last error when they can't open a file, on Windows 98 SE.
   Metal Gear Solid's setup shows the system's message for the last error
   when its readme doesn't open (#4048).

   The types .zz1 to .zz4 are the probe's own: one whose key names a type
   without a key, one whose type has no verbs, one whose program isn't
   there and one whose program isn't a program. Each case runs through
   ShellExecuteExA without and with SEE_MASK_FLAG_NO_UI, and through
   ShellExecuteA. The last error is set to 1234 before each call. A
   second thread logs each dialog box that shows in the meantime and
   cancels it. Writes C:\PRB\SHELLERR.TXT. Built without the C runtime
   (build.cmd). */
#include <windows.h>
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

static void run(const char *what, const char *verb, const char *file, const char *directory)
{
    static const DWORD masks[] = {0, SEE_MASK_FLAG_NO_UI};
    int i;
    DWORD r, e;
    put("%s\r\n", what);
    for (i = 0; i < 2; i++) {
        SHELLEXECUTEINFOA info;
        char *p = (char *)&info;
        DWORD n;
        for (n = 0; n < sizeof(info); n++)
            ((volatile char *)p)[n] = 0;
        info.cbSize = sizeof(info);
        info.fMask = masks[i];
        info.lpVerb = verb;
        info.lpFile = file;
        info.lpDirectory = directory;
        info.nShow = SW_SHOWNORMAL;
        info.hInstApp = (HINSTANCE)77;
        boxes = 0;
        SetLastError(1234);
        r = ShellExecuteExA(&info);
        e = GetLastError();
        put("  ShellExecuteExA%s: %lu, hInstApp %lu, error %lu, %ld boxes\r\n",
            i ? " NO_UI" : "", r, (DWORD)info.hInstApp, e, boxes);
    }
    boxes = 0;
    SetLastError(1234);
    r = (DWORD)ShellExecuteA(0, verb, file, 0, directory, SW_SHOWNORMAL);
    e = GetLastError();
    put("  ShellExecuteA: %lu, error %lu, %ld boxes\r\n", r, e, boxes);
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
    make("C:\\PRB\\NOEXT", "x", 1);
    make("C:\\PRB\\A.TXT", "x", 1);
    set(".zz1", "zz1file");
    set(".zz2", "zz2file");
    set("zz2file", "Probe type");
    set(".zz3", "zz3file");
    set("zz3file\\shell\\open\\command", "C:\\PRB\\GONE.EXE %1");
    set(".zz4", "zz4file");
    set("zz4file\\shell\\open\\command", "C:\\PRB\\BAD.EXE %1");
    CloseHandle(CreateThread(0, 0, watch, 0, 0, &id));

    run("no key for the extension", 0, "C:\\PRB\\A.ZZ0", 0);
    run("no extension", 0, "C:\\PRB\\NOEXT", 0);
    run("a type without a key", 0, "C:\\PRB\\A.ZZ1", 0);
    run("a type without verbs", 0, "C:\\PRB\\A.ZZ2", 0);
    run("a type whose program is missing", 0, "C:\\PRB\\A.ZZ3", 0);
    run("a type whose program is bad", 0, "C:\\PRB\\A.ZZ4", 0);
    run("a verb the type lacks", "frob", "C:\\PRB\\A.TXT", 0);
    run("a missing document", 0, "C:\\PRB\\GONE.TXT", 0);
    run("a missing document of no type", 0, "C:\\PRB\\GONE.ZZ0", 0);
    run("a missing program", 0, "C:\\PRB\\GONE.EXE", 0);
    run("a missing program by name", 0, "GONE.EXE", 0);
    run("a document in a missing folder", 0, "C:\\GONE\\A.TXT", 0);
    run("a program in a missing folder", 0, "C:\\GONE\\A.EXE", 0);
    run("a bad program", 0, "C:\\PRB\\BAD.EXE", 0);
    run("a missing document, with a missing directory", 0, "GONE.TXT", "C:\\GONE");
    ended = 1;
    Sleep(800);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
