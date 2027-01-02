/* IMAGEHLP's SearchTreeForFile on Windows 98 SE: what it finds and in
 * which order, how it writes the path, the last error, and what the
 * arguments may be. Each call that could fault runs in a process of its
 * own. Writes C:\PRB\TREE.TXT. */
#include <windows.h>
#include <string.h>

static const char file[] = "C:\\PRB\\TREE.TXT";
typedef BOOL(WINAPI *SEARCH)(PSTR, PSTR, PSTR);
static SEARCH search;
static char out[4 * MAX_PATH];

static void put(const char *fmt, ...)
{
    char buf[1000];
    DWORD n;
    HANDLE h;
    va_list ap;
    va_start(ap, fmt);
    wvsprintfA(buf, fmt, ap);
    va_end(ap);
    lstrcatA(buf, "\r\n");
    h = CreateFileA(file, GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, NULL,
                    OPEN_ALWAYS, 0, NULL);
    SetFilePointer(h, 0, NULL, FILE_END);
    WriteFile(h, buf, lstrlenA(buf), &n, NULL);
    CloseHandle(h);
}

static void dir(const char *name)
{
    CreateDirectoryA(name, NULL);
}

static void make(const char *name, DWORD attributes)
{
    DWORD n;
    HANDLE h = CreateFileA(name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    if (h == INVALID_HANDLE_VALUE) {
        put("can't make %s: %lu", name, GetLastError());
        return;
    }
    WriteFile(h, "x", 1, &n, NULL);
    CloseHandle(h);
    if (attributes)
        SetFileAttributesA(name, attributes);
}

static void look(const char *root, const char *name)
{
    BOOL r;
    DWORD e;
    /* The arguments are in memory that can be written. */
    char a[2 * MAX_PATH], b[2 * MAX_PATH], cwd[MAX_PATH];
    lstrcpyA(a, root);
    lstrcpyA(b, name);
    memset(out, 'U', sizeof out);
    out[sizeof out - 1] = 0;
    SetLastError(4242);
    r = search(a, b, out);
    e = GetLastError();
    if (out[300] == 'U' && out[0] == 'U' && out[1] == 'U')
        lstrcpyA(out, "(untouched)");
    put("\"%s\" \"%s\": %d error %lu out \"%s\"", root, name, r, e, out);
    if (lstrcmpA(a, root) || lstrcmpA(b, name))
        put("    the arguments changed: \"%s\" \"%s\"", a, b);
    GetCurrentDirectoryA(sizeof cwd, cwd);
    if (lstrcmpiA(cwd, "C:\\PRB"))
        put("    the current directory is %s", cwd);
}

/* One call with a null argument, in this process. */
static void null_call(int which)
{
    BOOL r;
    char a[] = "C:\\PRB\\T", b[] = "one.txt", none[] = "missing.txt";
    SetLastError(4242);
    r = search(which == 0 ? NULL : a, which == 1 ? NULL : which == 3 ? none : b,
               which >= 2 ? NULL : out);
    put("    returned %d error %lu", r, GetLastError());
}

static LONG WINAPI fault(EXCEPTION_POINTERS *p)
{
    put("    exception %08lX", p->ExceptionRecord->ExceptionCode);
    ExitProcess(1);
    return 0;
}

static void child(const char *args)
{
    STARTUPINFOA si = {sizeof si};
    PROCESS_INFORMATION pi;
    char line[MAX_PATH];
    GetModuleFileNameA(NULL, line, sizeof line);
    lstrcatA(line, " ");
    lstrcatA(line, args);
    if (!CreateProcessA(NULL, line, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) {
        put("    no process: %lu", GetLastError());
        return;
    }
    WaitForSingleObject(pi.hProcess, 30000);
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    HMODULE dll = LoadLibraryA("IMAGEHLP.DLL");
    char path[MAX_PATH], deep[2 * MAX_PATH];
    int i;
    search = (SEARCH)GetProcAddress(dll, "SearchTreeForFile");
    SetCurrentDirectoryA("C:\\PRB");
    if (cmd[0] == 'n') {
        SetUnhandledExceptionFilter(fault);
        null_call(cmd[1] - '0');
        return 0;
    }
    if (cmd[0] == 'd') {
        /* A file of the deep tree: dir\\dir\\... with one at each level. */
        SetUnhandledExceptionFilter(fault);
        wsprintfA(path, cmd[1] < 'A' ? "level%s.txt" : "%s.txt", cmd + 1);
        put("in the deep tree, %s", path);
        look("C:\\PRB\\E", path);
        return 0;
    }
    if (cmd[0] == 'l') {
        SetUnhandledExceptionFilter(fault);
        put("a path of 254 characters");
        look("C:\\PRB\\L", "0123456789012345678901234567890123.end");
        return 0;
    }
    DeleteFileA(file);
    GetModuleFileNameA(dll, path, sizeof path);
    put("SearchTreeForFile, %s: %s", search ? "there" : "missing", path);
    if (!search) {
        put("done");
        return 0;
    }
    dir("C:\\PRB\\T");
    dir("C:\\PRB\\T\\Zeta");
    dir("C:\\PRB\\T\\Alpha");
    dir("C:\\PRB\\T\\Alpha\\Deep");
    dir("C:\\PRB\\T\\Long directory name");
    dir("C:\\PRB\\T\\Hidden");
    dir("C:\\PRB\\T\\Zeta\\one.txt");
    dir("C:\\PRB\\T\\Named");
    dir("C:\\PRB\\T\\Named\\folder.dir");
    dir("C:\\PRB\\E");
    SetFileAttributesA("C:\\PRB\\T\\Hidden", FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM);
    /* At the top and below: which one comes first? */
    make("C:\\PRB\\T\\Zeta\\Top.txt", 0);
    make("C:\\PRB\\T\\Top.txt", 0);
    /* Two subdirectories, made in the order Zeta, Alpha. */
    make("C:\\PRB\\T\\Alpha\\both.txt", 0);
    make("C:\\PRB\\T\\Zeta\\both.txt", 0);
    /* Deep in the first against shallow in the second. */
    dir("C:\\PRB\\T\\Zeta\\Sub");
    make("C:\\PRB\\T\\Zeta\\Sub\\depth.txt", 0);
    make("C:\\PRB\\T\\Alpha\\depth.txt", 0);
    make("C:\\PRB\\T\\Alpha\\Deep\\only.txt", 0);
    make("C:\\PRB\\T\\Alpha\\Deep\\one.txt", 0);
    make("C:\\PRB\\T\\Long directory name\\Long file name.text", 0);
    make("C:\\PRB\\T\\Hidden\\inhidden.txt", 0);
    make("C:\\PRB\\T\\Alpha\\hid.txt", FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM);
    make("C:\\PRB\\T\\noext", 0);

    look("C:\\PRB\\T", "Top.txt");
    look("C:\\PRB\\T\\", "Top.txt");
    look("C:\\PRB\\T", "TOP.TXT");
    look("c:\\prb\\t", "top.txt");
    look("C:/PRB/T", "Top.txt");
    look("C:\\PRB\\T", "both.txt");
    look("C:\\PRB\\T", "depth.txt");
    look("C:\\PRB\\T", "only.txt");
    look("C:\\PRB\\T\\", "only.txt");
    look("C:\\PRB\\T", "one.txt");
    look("C:\\PRB\\T", "folder.dir");
    look("C:\\PRB\\T", "Alpha");
    look("C:\\PRB\\T", "inhidden.txt");
    look("C:\\PRB\\T", "hid.txt");
    look("C:\\PRB\\T", "Long file name.text");
    look("C:\\PRB\\T", "LONGFI~1.TEX");
    look("C:\\PRB\\T\\LONGDI~1", "Long file name.text");
    look("C:\\PRB\\T", "noext");
    look("C:\\PRB\\T", "noext.");
    look("C:\\PRB\\T", "missing.txt");
    look("C:\\PRB\\T\\", "missing.txt");
    look("C:\\PRB\\E", "missing.txt");
    look("C:\\PRB\\T", "b*.txt");
    look("C:\\PRB\\T", "onl?.txt");
    look("C:\\PRB\\T", "*.*");
    look("C:\\PRB\\T", "Deep\\only.txt");
    look("C:\\PRB\\T", "\\Deep\\only.txt");
    look("C:\\PRB\\T", "D:\\Deep\\only.txt");
    look("C:\\PRB\\T", "Deep/only.txt");
    look("C:\\PRB\\T", "missing\\only.txt");
    look("C:\\PRB\\T", "..\\T\\only.txt");
    look("C:\\PRB\\T", "");
    look("C:\\PRB\\T", ".");
    look("C:\\PRB\\T", "C:\\PRB\\T\\Top.txt");
    look("C:\\PRB\\NOWHERE", "Top.txt");
    look("C:\\PRB\\T\\Top.txt", "Top.txt");
    look("C:\\PRB\\T\\Top.txt", "only.txt");
    look("Q:\\", "Top.txt");
    look("", "only.txt");
    look(".", "only.txt");
    look("T", "only.txt");
    look(".\\T", "only.txt");
    look("C:", "only.txt");
    look("C:\\", "Deep\\only.txt");
    look("\\PRB\\T", "only.txt");
    look("C:\\PRB\\T;C:\\PRB\\E", "only.txt");
    look("C:/PRB/T/", "only.txt");
    look("C:\\PRB\\T\\\\", "only.txt");
    look("C:\\PRB\\T", "C:only.txt");
    look("C:\\PRB\\T", "Deep\\");
    look("C:\\PRB\\T", " only.txt");
    look("C:\\PRB\\T\\*.*", "only.txt");
    look("C:\\PRB\\NOWHERE", "");
    look("C:\\PRB\\T\\Top.txt", "");
    look("C:\\PRB\\NOWHERE", "Deep\\");
    /* Case beyond ASCII. */
    {
        char a[] = "C:\\PRB\\T", lower[] = "\xE4rger.txt", upper[] = "\xC4RGER.TXT";
        make("C:\\PRB\\T\\Alpha\\\xE4rger.txt", 0);
        put("E4 in a name: %d as it is, %d as C4", search(a, lower, out), search(a, upper, out));
        DeleteFileA("C:\\PRB\\T\\Alpha\\\xE4rger.txt");
    }
    /* How deep it goes: a file at each level, and one in a directory that
     * comes after the deep one. */
    lstrcpyA(deep, "C:\\PRB\\E");
    for (i = 1; i <= 40; i++) {
        lstrcatA(deep, "\\dir");
        dir(deep);
        wsprintfA(path, "%s\\level%d.txt", deep, i);
        make(path, 0);
    }
    dir("C:\\PRB\\E\\later");
    make("C:\\PRB\\E\\later\\after.txt", 0);
    for (i = 30; i <= 35; i++) {
        wsprintfA(path, "d%d", i);
        child(path);
    }
    child("d40");
    child("dafter");
    child("dmissing");
    look("C:\\PRB\\E\\dir\\dir\\dir\\dir\\dir\\dir\\dir\\dir\\dir\\dir", "level40.txt");
    /* Names as long as they can be. */
    dir("C:\\PRB\\L");
    lstrcpyA(deep, "C:\\PRB\\L");
    for (i = 0; i < 4; i++) {
        lstrcatA(deep, "\\abcdefghijabcdefghijabcdefghijabcdefghijabcdefghij");
        dir(deep);
    }
    wsprintfA(path, "%s\\0123456789012345678901234567890123.end", deep);
    make(path, 0);
    child("l");

    for (i = 0; i < 4; i++) {
        char args[3] = {'n', (char)('0' + i), 0};
        put("null argument %d", i);
        child(args);
    }
    put("done");
    return 0;
}
