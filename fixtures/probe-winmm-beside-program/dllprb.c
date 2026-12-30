/* Which WINMM.DLL does a program get that has another winmm.dll in its
 * own folder? Built twice: LINKED.EXE imports timeGetTime from WINMM.dll,
 * PLAIN.EXE doesn't import WINMM at all and loads it by name. PLAIN.EXE
 * runs first and starts LINKED.EXE. Each appends to C:\PRB\PRB.TXT.
 *
 * PLAIN.EXE takes an argument: "" loads winmm.dll by its bare name with no
 * WINMM in the process; "sys" loads the system folder's by its path
 * first, then by the bare name; "lower" loads MSACM32.DLL first, which
 * imports WINMM itself. No C runtime. */
#include <windows.h>
#include <stdarg.h>

static HANDLE out;

void *memset(void *d, int c, unsigned int n)
{
    unsigned char *p = d;
    while (n--)
        *p++ = (unsigned char)c;
    return d;
}

/* Open the log to write at its end. */
static void log_open(void)
{
    out = CreateFileA("C:\\PRB\\PRB.TXT", GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, 0,
                      OPEN_ALWAYS, 0, 0);
    SetFilePointer(out, 0, 0, FILE_END);
}

static void say(const char *fmt, ...)
{
    char line[600];
    DWORD n;
    va_list a;
    va_start(a, fmt);
    n = (DWORD)wvsprintfA(line, fmt, a);
    va_end(a);
    WriteFile(out, line, n, &n, 0);
}

/* Whose DLL a module is, by its file and its marker export. */
static void whose(const char *what, HMODULE m)
{
    char file[MAX_PATH];
    file[0] = 0;
    if (!m) {
        say("  %s: not loaded, error %lu\r\n", what, GetLastError());
        return;
    }
    GetModuleFileNameA(m, file, sizeof file);
    say("  %s: %s, %s\r\n", what, file, GetProcAddress(m, "marker") ? "ours" : "the system's");
}

#ifdef LINKED
__declspec(dllimport) DWORD WINAPI timeGetTime(void);
#else
static void known_dlls(void)
{
    static const char *const keys[] = {
        "System\\CurrentControlSet\\Control\\SessionManager\\KnownDLLs",
        "System\\CurrentControlSet\\Control\\SessionManager\\Known16DLLs",
    };
    HKEY k;
    int i, j;
    for (i = 0; i < 2; i++) {
        int found = 0;
        if (RegOpenKeyExA(HKEY_LOCAL_MACHINE, keys[i], 0, KEY_READ, &k)) {
            say("  no key %s\r\n", keys[i]);
            continue;
        }
        for (j = 0;; j++) {
            char name[100], data[200];
            DWORD n = sizeof name, d = sizeof data, type;
            if (RegEnumValueA(k, j, name, &n, 0, &type, (BYTE *)data, &d))
                break;
            if (!lstrcmpiA(name, "WINMM") || !lstrcmpiA(name, "WINMM.DLL") ||
                !lstrcmpiA(data, "WINMM.DLL")) {
                say("  %s: %s = %s\r\n", keys[i], name, data);
                found = 1;
            }
        }
        say("  %s: %d values, WINMM %s\r\n", keys[i], j, found ? "listed" : "not listed");
        RegCloseKey(k);
    }
}

static void run(const char *line)
{
    STARTUPINFOA s;
    PROCESS_INFORMATION p;
    char copy[200];
    memset(&s, 0, sizeof s);
    s.cb = sizeof s;
    lstrcpyA(copy, line);
    CloseHandle(out);
    if (!CreateProcessA(0, copy, 0, 0, FALSE, 0, 0, 0, &s, &p)) {
        DWORD error = GetLastError();
        log_open();
        say("%s: not started, error %lu\r\n", line, error);
        return;
    }
    WaitForSingleObject(p.hProcess, 30000);
    log_open();
}

static int ends(const char *line, const char *word)
{
    int a = lstrlenA(line), b = lstrlenA(word);
    return a >= b && !lstrcmpiA(line + a - b, word);
}
#endif

void WINAPI WinMainCRTStartup(void)
{
    log_open();
#ifdef LINKED
    say("linked at load time:\r\n");
    whose("WINMM", GetModuleHandleA("WINMM.DLL"));
    say("  timeGetTime is %s\r\n", timeGetTime() == 0x0BADCAFE ? "ours" : "the system's");
    whose("LoadLibrary of the bare name", LoadLibraryA("winmm.dll"));
#else
    {
        const char *line = GetCommandLineA();
        char path[MAX_PATH];
        GetSystemDirectoryA(path, sizeof path);
        lstrcatA(path, "\\WINMM.DLL");
        if (ends(line, " sys")) {
            say("the system's loaded first by its path:\r\n");
            whose("by path", LoadLibraryA(path));
            whose("LoadLibrary of the bare name", LoadLibraryA("winmm.dll"));
        } else if (ends(line, " lower")) {
            say("MSACM32, which imports WINMM, loaded first:\r\n");
            say("  MSACM32 %s\r\n", LoadLibraryA("MSACM32.DLL") ? "loaded" : "not loaded");
            whose("WINMM then", GetModuleHandleA("WINMM.DLL"));
            whose("LoadLibrary of the bare name", LoadLibraryA("winmm.dll"));
        } else {
            say("not linked, WINMM not loaded in the process:\r\n");
            whose("before", GetModuleHandleA("WINMM.DLL"));
            whose("LoadLibrary of the bare name", LoadLibraryA("winmm.dll"));
            whose("then the system's by its path", LoadLibraryA(path));
            say("KnownDLLs:\r\n");
            known_dlls();
            run("C:\\PRB\\PLAIN.EXE sys");
            run("C:\\PRB\\PLAIN.EXE lower");
            run("C:\\PRB\\LINKED.EXE");
            say("done\r\n");
        }
    }
#endif
    CloseHandle(out);
    ExitProcess(0);
}
