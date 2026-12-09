/* CoFileTimeNow on Windows 98 SE: its result, and whether the time it
   writes lies between GetSystemTimeAsFileTime's before and after the
   call, as UTC does. Command & Conquer: Tiberian Sun calls it when it
   saves a game. */
#include <windows.h>
#include <objbase.h>

#define LOG "C:\\COFILE\\RESULTS.TXT"

static HANDLE log_file;

static void line(const char *name, DWORD value)
{
    char text[128];
    DWORD written;
    wsprintfA(text, "%s: %08lX\r\n", name, value);
    WriteFile(log_file, text, lstrlenA(text), &written, 0);
    FlushFileBuffers(log_file);
}

static int not_after(const FILETIME *a, const FILETIME *b)
{
    return a->dwHighDateTime < b->dwHighDateTime ||
           (a->dwHighDateTime == b->dwHighDateTime &&
            a->dwLowDateTime <= b->dwLowDateTime);
}

void __stdcall start(void)
{
    FILETIME before, now, after, local, *ro;
    DWORD written;
    HRESULT hr;
    int i;

    CreateDirectoryA("C:\\COFILE", 0);
    log_file = CreateFileA(LOG, GENERIC_WRITE, FILE_SHARE_READ, 0,
                           CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, 0);

    /* Without CoInitialize, then with it. */
    for (i = 0; i < 2; ++i) {
        if (i == 1)
            line("CoInitialize", CoInitialize(0));
        now.dwLowDateTime = now.dwHighDateTime = 0xA5A5A5A5;
        GetSystemTimeAsFileTime(&before);
        hr = CoFileTimeNow(&now);
        GetSystemTimeAsFileTime(&after);
        line(i ? "init result" : "uninit result", hr);
        line(i ? "init written" : "uninit written",
             now.dwLowDateTime != 0xA5A5A5A5 ||
                 now.dwHighDateTime != 0xA5A5A5A5);
        line(i ? "init in range" : "uninit in range",
             not_after(&before, &now) && not_after(&now, &after));
    }
    /* UTC, not local time: 1 when the machine's zone puts local time
       elsewhere, so the in-range check above tells them apart. */
    FileTimeToLocalFileTime(&now, &local);
    line("local differs", local.dwHighDateTime != now.dwHighDateTime ||
                              local.dwLowDateTime != now.dwLowDateTime);
    /* A null pointer, and a page that can't be written. */
    line("null result", CoFileTimeNow(0));
    ro = (FILETIME *)VirtualAlloc(0, 4096, MEM_COMMIT, PAGE_READONLY);
    line("read-only page", ro != 0);
    if (ro)
        line("read-only result", CoFileTimeNow(ro));
    CoUninitialize();
    WriteFile(log_file, "done\r\n", 6, &written, 0);
    CloseHandle(log_file);
    ExitProcess(0);
}
