#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <tlhelp32.h>

static HANDLE out;
static const char *names[] = {
    "IPHLPAPI.DLL", "MSVCRT.DLL", "KERNEL32.DLL", "WS2_32.DLL",
    "ICMP.DLL", "DHCPCSVC.DLL", "IPCFGDLL.DLL", "WS2HELP.DLL",
    "MSAFD.DLL", "WSOCK32.DLL", "MSWSOCK.DLL", "WININET.DLL", "SHLWAPI.DLL"
};

static LONG WINAPI marker(EXCEPTION_POINTERS *p) {
    return EXCEPTION_CONTINUE_SEARCH;
}

static void record(const char *stage, int ok) {
    MODULEENTRY32 m;
    DWORD count = 0, i, wrote, crt = 0;
    char line[256], present[sizeof names / sizeof names[0] + 1];
    LPTOP_LEVEL_EXCEPTION_FILTER current = SetUnhandledExceptionFilter(marker);
    SetUnhandledExceptionFilter(current);
    HANDLE snap = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, GetCurrentProcessId());
    m.dwSize = sizeof m;
    if (snap != INVALID_HANDLE_VALUE) {
        if (Module32First(snap, &m)) {
            do {
                ++count;
                if (!lstrcmpiA(m.szModule, "MSVCRT.DLL"))
                    crt = (DWORD)current - (DWORD)m.modBaseAddr < m.modBaseSize;
            } while (Module32Next(snap, &m));
        }
        CloseHandle(snap);
    }
    for (i = 0; i < sizeof names / sizeof names[0]; ++i)
        present[i] = GetModuleHandleA(names[i]) ? '1' : '0';
    present[i] = 0;
    wsprintfA(line, "%s ok=%d modules=%u present=%s marker=%d null=%d crt=%u\r\n",
              stage, ok, count, present, current == marker, current == NULL, crt);
    WriteFile(out, line, lstrlenA(line), &wrote, NULL);
}

#ifdef CONTROL
#define LIBRARY "ws2_32.dll"
#else
#define LIBRARY "iphlpapi.dll"
#endif

void start(void) {
    DWORD wrote;
    HMODULE a, b;
    out = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, 0, NULL,
                      CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    SetUnhandledExceptionFilter(marker);
    record("before", 1);
    a = LoadLibraryA(LIBRARY);
    record("load", a != NULL);
    b = LoadLibraryA(LIBRARY);
    record("again", b && b == a);
    record("release", b && FreeLibrary(b));
    record("last", a && FreeLibrary(a));
    a = LoadLibraryA(LIBRARY);
    record("reload", a != NULL);
    record("free", a && FreeLibrary(a));
    WriteFile(out, "done\r\n", 6, &wrote, NULL);
    CloseHandle(out);
    ExitProcess(0);
}
