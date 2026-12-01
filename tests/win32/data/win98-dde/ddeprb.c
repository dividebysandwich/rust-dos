/* The DDE probe (issue 2441): global memory and DDE messages between
 * processes, and in one, on Windows 98 SE. Adds its results to
 * D:\OLEPRB.TXT. It is built as one file.
 *
 * OLEPRB             runs parts A and B
 * OLEPRB P           the DDE peer
 * OLEPRB K           posts one DDE message and ends
 */
#include "oleprb.h"
#include "oleprb2.h"
#include <stdlib.h>
#include <string.h>

#include "oledde.c"

static void signal_event(const char *name)
{
    HANDLE h = CreateEventA(NULL, FALSE, FALSE, name);
    SetEvent(h);
    /* The handle stays open on purpose: an event goes with its last
     * handle, and the other process may not have it open yet.
     */
}

static void reset_event(const char *name)
{
    HANDLE h = CreateEventA(NULL, FALSE, FALSE, name);
    ResetEvent(h);
    /* Kept open, as above. */
}

static int wait_event(const char *name, const char *what)
{
    HANDLE h = CreateEventA(NULL, FALSE, FALSE, name);
    DWORD r = WaitForSingleObject(h, WAIT_MS);
    CloseHandle(h);
    if (r == WAIT_OBJECT_0)
        return 1;
    say("TIMEOUT waiting for %s", (DWORD)what, 0, 0, 0);
    return 0;
}

static HANDLE start_self(const char *args)
{
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    char line[MAX_PATH + 40];
    memset(&si, 0, sizeof si);
    si.cb = sizeof si;
    wsprintfA(line, "\"%s\" %s", exe_path, args);
    if (!CreateProcessA(exe_path, line, NULL, NULL, FALSE, 0, NULL, NULL,
                        &si, &pi)) {
        say("CreateProcess of %s failed, error %lu", (DWORD)args,
            GetLastError(), 0, 0);
        return NULL;
    }
    CloseHandle(pi.hThread);
    say("started \"%s\", pid %08lX", (DWORD)args, pi.dwProcessId, 0, 0);
    return pi.hProcess;
}

/* A fault ends the process with a line in the log, and no message box. */
static LONG WINAPI faulted(EXCEPTION_POINTERS *e)
{
    say("FAULT %08lX at %08lX", e->ExceptionRecord->ExceptionCode,
        (DWORD)e->ExceptionRecord->ExceptionAddress, 0, 0);
    ExitProcess(77);
    return EXCEPTION_EXECUTE_HANDLER;
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR line, int show)
{
    OSVERSIONINFOA v;
    char *p, *last = NULL;
    (void)inst;
    (void)prev;
    (void)show;
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX |
                 SEM_NOOPENFILEERRORBOX);
    SetUnhandledExceptionFilter(faulted);
    ctl = open_control();
    GetModuleFileNameA(NULL, exe_path, sizeof exe_path);
    lstrcpyA(exe_folder, exe_path);
    for (p = exe_folder; *p; p++)
        if (*p == '\\')
            last = p;
    if (last)
        last[1] = 0;
    if (line[0] == 'P')
        return run_peer();
    if (line[0] == 'K')
        return run_poker();
    memset(&v, 0, sizeof v);
    v.dwOSVersionInfoSize = sizeof v;
    GetVersionExA(&v);
    say("OLE and DDE probe, Windows %lu.%lu, build %08lX, platform %lu",
        v.dwMajorVersion, v.dwMinorVersion, v.dwBuildNumber,
        v.dwPlatformId);
    say("control block at %08lX", (DWORD)ctl, 0, 0, 0);
    run_dde();
    put("== all done");
    MessageBeep(0);
    return 0;
}
