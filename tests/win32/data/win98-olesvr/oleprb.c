/* The second probe (issues 2441, 2430 and 2439): global memory and DDE
 * between processes, and OLE 1's server and client libraries, on Windows
 * 98 SE. Adds its results to D:\OLEPRB.TXT. It is built as one file.
 *
 * OLEPRB             runs everything, in this order: A and B, C, D, E
 * OLEPRB P           the DDE peer
 * OLEPRB K           posts one DDE message and ends
 * OLEPRB D n         case n of part D, in a process of its own
 * OLEPRB C n         case n of part E, the client, in its own process
 * ... /Embedding     the OLE server, as the client library starts it
 */
#include "oleprb.h"
#include "oleprb2.h"
#include <stdlib.h>
#include <string.h>

#include "oledde.c"
#include "oletest.c"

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

/* Runs a case in a process of its own, and logs how it ended. */
static void run_case(const char *mode, int n)
{
    char args[20];
    HANDLE p;
    DWORD code = 0xFFFFFFFF;
    wsprintfA(args, "%s %d", mode, n);
    p = start_self(args);
    if (p == NULL)
        return;
    if (WaitForSingleObject(p, 60000) != WAIT_OBJECT_0) {
        say("TIMEOUT: %s didn't end, stopped", (DWORD)args, 0, 0, 0);
        TerminateProcess(p, 94);
        WaitForSingleObject(p, WAIT_MS);
    }
    GetExitCodeProcess(p, &code);
    say("\"%s\" ended with code %lu", (DWORD)args, code, 0, 0);
    CloseHandle(p);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR line, int show)
{
    OSVERSIONINFOA v;
    char *p, *last = NULL;
    int i;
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
    if (line[0] == 'D')
        return run_server_case(atoi(line + 2));
    if (line[0] == 'C')
        return run_client_case(atoi(line + 2));
    if (strstr(line, "mbedding") != NULL)
        return run_ole_server(line);
    memset(&v, 0, sizeof v);
    v.dwOSVersionInfoSize = sizeof v;
    GetVersionExA(&v);
    say("OLE and DDE probe, Windows %lu.%lu, build %08lX, platform %lu",
        v.dwMajorVersion, v.dwMinorVersion, v.dwBuildNumber,
        v.dwPlatformId);
    say("control block at %08lX", (DWORD)ctl, 0, 0, 0);
    run_dde();
    run_exports();
    register_classes(1);
    for (i = 0; i < SERVER_CASES; i++)
        run_case("D", i);
    for (i = 0; i < CLIENT_CASES; i++) {
        run_case("C", i);
        end_server();
    }
    register_classes(0);
    put("== all done");
    MessageBeep(0);
    return 0;
}
