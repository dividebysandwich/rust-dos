#include <windows.h>
typedef BOOL (CALLBACK *Visitor)(char *, DWORD, DWORD, void *);
__declspec(dllimport) BOOL WINAPI EnumerateLoadedModules(HANDLE, Visitor, void *);

static HANDLE out;
static DWORD count;
static char longname[] = "LongExampleModuleName\351.dll";

static void line(char *fmt, ...) {
    char text[256];
    DWORD wrote;
    va_list ap;
    va_start(ap, fmt);
    wvsprintfA(text, fmt, ap);
    va_end(ap);
    WriteFile(out, text, lstrlenA(text), &wrote, NULL);
}

static BOOL CALLBACK visit(char *name, DWORD base, DWORD size, void *ctx) {
    ++count;
    if (ctx && !lstrcmpiA(name, longname))
        line("long match %u upper %u length %u\r\n", 1,
             !lstrcmpA(name, "LONGEXAMPLEMODULENAME\311.DLL"), lstrlenA(name));
    return TRUE;
}

static void walk(HANDLE arg, int own) {
    DWORD result, last;
    count = 0;
    SetLastError(12345);
    result = EnumerateLoadedModules(arg, visit, (void *)own);
    last = GetLastError();
    line("result %u count %u last %u\r\n", result, count, last);
}

void start(void) {
    static STARTUPINFOA si = {sizeof si};
    PROCESS_INFORMATION pi;
    char cmd[] = "C:\\PRB.EXE child";
    HANDLE ready = CreateEventA(NULL, TRUE, FALSE, "EnumModuleReady");
    HANDLE stop = CreateEventA(NULL, TRUE, FALSE, "EnumModuleStop");
    if (lstrlenA(GetCommandLineA()) >= 5 && !lstrcmpiA(GetCommandLineA() + lstrlenA(GetCommandLineA()) - 5, "child")) {
        SetEvent(ready);
        WaitForSingleObject(stop, 20000);
        ExitProcess(0);
    }
    out = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, 0, NULL,
                      CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    line("copy %u\r\n", CopyFileA("LLDLL.DLL", longname, FALSE));
    line("loaded %u\r\n", LoadLibraryA(longname) != NULL);
    walk(NULL, 1);
    if (CreateProcessA(NULL, cmd, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) {
        line("ready %u\r\n", WaitForSingleObject(ready, 10000));
        walk((HANDLE)pi.dwProcessId, 0);
        walk(pi.hProcess, 0);
        SetEvent(stop);
        line("ended %u\r\n", WaitForSingleObject(pi.hProcess, 10000));
        CloseHandle(pi.hThread);
        CloseHandle(pi.hProcess);
        walk((HANDLE)pi.dwProcessId, 0);
    }
    line("done\r\n");
    CloseHandle(out);
    ExitProcess(0);
}
