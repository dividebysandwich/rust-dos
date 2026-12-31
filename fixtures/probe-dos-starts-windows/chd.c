/* The Windows program that a DOS program starts: CHC.EXE as a console
 * program, CHG.EXE as one with a window (GUI subsystem).
 * CHC TAG MS CODE [/r | /v | /d DIR] [/x COMMAND...]
 * logs what it was given, writes a line to its standard output, runs for
 * MS ms and ends with CODE. /r reads its standard input, /d makes DIR
 * its current directory, /v sets PRBVAR to "own", /x starts COMMAND with
 * CreateProcessA and waits for it. */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "log.h"

static void handle(char *out, DWORD which)
{
    HANDLE h = GetStdHandle(which);
    DWORD mode;
    if (h == NULL)
        strcpy(out, "null");
    else if (h == INVALID_HANDLE_VALUE)
        strcpy(out, "invalid");
    else
        sprintf(out, "type%lu%s", GetFileType(h),
                GetConsoleMode(h, &mode) ? "+console" : "");
}

int main(int argc, char **argv)
{
    const char *tag = argc > 1 ? argv[1] : "none";
    DWORD ms = argc > 2 ? strtoul(argv[2], 0, 0) : 0;
    DWORD code = argc > 3 ? strtoul(argv[3], 0, 0) : 0;
    char cwd[MAX_PATH], module[MAX_PATH], var[64] = "", windir[64] = "";
    char in[32], out[32], err[32], text[128];
    STARTUPINFOA si;
    DWORD n, start = GetTickCount();
    BOOL gui;
    char *x;
    IMAGE_DOS_HEADER *mz = (IMAGE_DOS_HEADER *)GetModuleHandleA(0);
    IMAGE_NT_HEADERS *pe = (IMAGE_NT_HEADERS *)((char *)mz + mz->e_lfanew);

    gui = pe->OptionalHeader.Subsystem == IMAGE_SUBSYSTEM_WINDOWS_GUI;
    GetCurrentDirectoryA(sizeof cwd, cwd);
    GetModuleFileNameA(0, module, sizeof module);
    GetEnvironmentVariableA("PRBVAR", var, sizeof var);
    GetEnvironmentVariableA("windir", windir, sizeof windir);
    handle(in, STD_INPUT_HANDLE);
    handle(out, STD_OUTPUT_HANDLE);
    handle(err, STD_ERROR_HANDLE);
    GetStartupInfoA(&si);
    logf_("%s %s starts: line=[%s] module=[%s]", gui ? "gui" : "console", tag,
          GetCommandLineA(), module);
    logf_("  %s: cwd=[%s] PRBVAR=[%s] windir=[%s]", tag, cwd, var, windir);
    logf_("  %s: in=%s out=%s err=%s flags=%lX show=%u", tag, in, out, err,
          si.dwFlags, (si.dwFlags & 1) ? si.wShowWindow : 0);
    if (gui) {
        HWND w = CreateWindowA("STATIC", "CHG", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                               20, 20, 200, 100, 0, 0, GetModuleHandleA(0), 0);
        logf_("  %s: window=%d", tag, w != 0);
    }
    sprintf(text, "out-%s\r\n", tag);
    n = 0;
    SetLastError(0);
    {
        BOOL ok = WriteFile(GetStdHandle(STD_OUTPUT_HANDLE), text,
                            strlen(text), &n, 0);
        logf_("  %s: WriteFile to stdout=%d wrote=%lu error=%lu", tag, ok, n,
              ok ? 0 : GetLastError());
    }
    if (argc > 4 && !strcmp(argv[4], "/r")) {
        char buf[64];
        BOOL ok;
        n = 0;
        ok = ReadFile(GetStdHandle(STD_INPUT_HANDLE), buf, sizeof buf - 1, &n, 0);
        buf[n] = 0;
        while (n && (buf[n - 1] == '\r' || buf[n - 1] == '\n'))
            buf[--n] = 0;
        logf_("  %s: ReadFile of stdin=%d [%s]", tag, ok, buf);
    }
    if (argc > 5 && !strcmp(argv[4], "/d"))
        logf_("  %s: SetCurrentDirectoryA=%d", tag, SetCurrentDirectoryA(argv[5]));
    if (argc > 4 && !strcmp(argv[4], "/v"))
        SetEnvironmentVariableA("PRBVAR", "own");
    x = strstr(GetCommandLineA(), " /x ");
    if (x) {
        PROCESS_INFORMATION pi;
        STARTUPINFOA s2 = { sizeof s2 };
        DWORD got = 0, w;
        BOOL ok = CreateProcessA(0, x + 4, 0, 0, TRUE, 0, 0, 0, &s2, &pi);
        logf_("  %s: CreateProcessA=%d", tag, ok);
        if (ok) {
            w = WaitForSingleObject(pi.hProcess, 30000);
            GetExitCodeProcess(pi.hProcess, &got);
            logf_("  %s: its child: wait=%lX exit code=%lX", tag, w, got);
        }
    }
    while (GetTickCount() - start < ms) {
        MSG m;
        while (gui && PeekMessageA(&m, 0, 0, 0, PM_REMOVE))
            DispatchMessageA(&m);
        Sleep(20);
    }
    logf_("%s %s ends with %lX", gui ? "gui" : "console", tag, code);
    ExitProcess(code);
}
