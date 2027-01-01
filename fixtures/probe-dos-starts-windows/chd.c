/* The Windows program that a DOS program starts: CHC.EXE as a console
 * program, CHG.EXE as one with a window (GUI subsystem).
 * CHC TAG MS CODE [/r | /v | /d DIR | other options] [/x COMMAND...]
 * logs what it was given, writes a line to its standard output, runs for
 * MS ms and ends with CODE. /r reads its standard input, /d makes DIR
 * its current directory, /v sets PRBVAR to "own", /x starts COMMAND with
 * CreateProcessA and waits for it. The other options: /s sleeps for 3 s
 * before the window, /n makes no window and gets no messages, /b gives
 * /x's program an environment block with PRBVAR=block, /new and /det
 * start it with CREATE_NEW_CONSOLE and DETACHED_PROCESS, /nowait doesn't
 * wait for it, /2 starts it a second time, /t ends with TerminateProcess
 * and /f with an access violation, /sh starts /x's program, one name, with
 * ShellExecuteA, /shn with ShellExecuteExA and SEE_MASK_NO_CONSOLE, /pd
 * and /pn with _spawnl's _P_DETACH and _P_NOWAIT. /fc calls FreeConsole
 * first and /ac AllocConsole, after /fc. /k ends /x's program with
 * TerminateProcess after 1.5 s, and logs when. /nul asks about a handle of
 * NUL that it opens itself. /ci puts a line in the console's input
 * before /r, /q writes nothing to the standard output, and /err writes a
 * line to the standard error. /so makes C:\WS\TAG.OUT the standard output
 * with SetStdHandle, before /x, and /ni has CreateProcessA's
 * bInheritHandles FALSE. /con calls the console functions with the
 * standard handles. */
#include <windows.h>
#include <process.h>
#include <shellapi.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "log.h"

static int options;
static char **option;

static BOOL has(const char *name)
{
    int i;
    for (i = 0; i < options && strcmp(option[i], "/x"); i++)
        if (!strcmp(option[i], name))
            return TRUE;
    return FALSE;
}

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

/* The console functions with the standard handles. */
static void console_calls(const char *tag)
{
    HANDLE out = GetStdHandle(STD_OUTPUT_HANDLE);
    HANDLE in = GetStdHandle(STD_INPUT_HANDLE);
    CONSOLE_SCREEN_BUFFER_INFO info;
    COORD at = { 0, 0 };
    DWORD mode = 0, n = 0;
#define CALL(name, call) do { BOOL ok; SetLastError(0); ok = call; \
        logf_("  %s: " name "=%d error=%lu", tag, ok, \
              ok ? 0 : GetLastError()); } while (0)
    CALL("GetConsoleMode of stdout", GetConsoleMode(out, &mode));
    logf_("  %s: mode=%lX", tag, mode);
    CALL("SetConsoleMode of stdout", SetConsoleMode(out, mode));
    memset(&info, 0, sizeof info);
    CALL("GetConsoleScreenBufferInfo", GetConsoleScreenBufferInfo(out, &info));
    logf_("  %s: size=%dx%d attributes=%X", tag, info.dwSize.X, info.dwSize.Y,
          info.wAttributes);
    CALL("SetConsoleTextAttribute", SetConsoleTextAttribute(out, 7));
    CALL("SetConsoleCursorPosition",
         SetConsoleCursorPosition(out, info.dwCursorPosition));
    CALL("FillConsoleOutputCharacterA",
         FillConsoleOutputCharacterA(out, ' ', 1, at, &n));
    CALL("WriteConsoleA", WriteConsoleA(out, "wcon\r\n", 6, &n, 0));
    CALL("GetConsoleMode of stdin", GetConsoleMode(in, &mode));
    logf_("  %s: mode=%lX", tag, mode);
    CALL("SetConsoleMode of stdin", SetConsoleMode(in, mode));
    CALL("GetNumberOfConsoleInputEvents",
         GetNumberOfConsoleInputEvents(in, &n));
    CALL("FlushConsoleInputBuffer", FlushConsoleInputBuffer(in));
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

    options = argc > 4 ? argc - 4 : 0;
    option = argv + 4;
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
    if (has("/s")) {
        Sleep(3000);
        logf_("  %s: slept", tag);
    }
    if (gui && !has("/n")) {
        HWND w = CreateWindowA("STATIC", "CHG", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                               20, 20, 200, 100, 0, 0, GetModuleHandleA(0), 0);
        logf_("  %s: window=%d", tag, w != 0);
    }
    sprintf(text, "out-%s\r\n", tag);
    n = 0;
    SetLastError(0);
    if (!has("/q")) {
        BOOL ok = WriteFile(GetStdHandle(STD_OUTPUT_HANDLE), text,
                            strlen(text), &n, 0);
        logf_("  %s: WriteFile to stdout=%d wrote=%lu error=%lu", tag, ok, n,
              ok ? 0 : GetLastError());
    }
    if (has("/con"))
        console_calls(tag);
    if (has("/so")) {
        SECURITY_ATTRIBUTES sa = { sizeof sa, 0, TRUE };
        char name[40];
        HANDLE file;
        sprintf(name, "C:\\WS\\%s.OUT", tag);
        file = CreateFileA(name, GENERIC_READ | GENERIC_WRITE, 3, &sa,
                           CREATE_ALWAYS, 0, 0);
        logf_("  %s: SetStdHandle=%d", tag,
              SetStdHandle(STD_OUTPUT_HANDLE, file));
    }
    if (has("/nul")) {
        HANDLE nul = CreateFileA("NUL", GENERIC_READ | GENERIC_WRITE, 3, 0,
                                 OPEN_EXISTING, 0, 0);
        DWORD mode = 0;
        BOOL ok = GetConsoleMode(nul, &mode);
        logf_("  %s: NUL: type=%lu GetConsoleMode=%d", tag, GetFileType(nul),
              ok);
        CloseHandle(nul);
    }
    if (has("/err")) {
        BOOL ok;
        sprintf(text, "err-%s\r\n", tag);
        ok = WriteFile(GetStdHandle(STD_ERROR_HANDLE), text, strlen(text), &n,
                       0);
        logf_("  %s: WriteFile to stderr=%d wrote=%lu", tag, ok, n);
    }
    if (has("/ci")) {
        HANDLE keys = CreateFileA("CONIN$", GENERIC_READ | GENERIC_WRITE, 3, 0,
                                  OPEN_EXISTING, 0, 0);
        INPUT_RECORD r[10];
        const char *line = "keys\r";
        int i;
        BOOL ok;
        memset(r, 0, sizeof r);
        for (i = 0; i < 10; i++) {
            char c = line[i / 2];
            r[i].EventType = KEY_EVENT;
            r[i].Event.KeyEvent.bKeyDown = !(i & 1);
            r[i].Event.KeyEvent.wRepeatCount = 1;
            r[i].Event.KeyEvent.wVirtualKeyCode = c == '\r' ? 13 : c - 32;
            r[i].Event.KeyEvent.wVirtualScanCode =
                MapVirtualKeyA(c == '\r' ? 13 : c - 32, 0);
            r[i].Event.KeyEvent.uChar.AsciiChar = c;
        }
        ok = WriteConsoleInputA(keys, r, 10, &n);
        logf_("  %s: WriteConsoleInputA=%d wrote=%lu", tag, ok, n);
        CloseHandle(keys);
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
    while (x && x[strlen(x) - 1] == ' ')
        x[strlen(x) - 1] = 0;
    if (has("/fc"))
        logf_("  %s: FreeConsole=%d", tag, FreeConsole());
    if (has("/ac"))
        logf_("  %s: AllocConsole=%d", tag, AllocConsole());
    if (x && has("/sh")) {
        INT_PTR got = (INT_PTR)ShellExecuteA(0, "open", x + 4, "", 0,
                                             SW_SHOWNORMAL);
        logf_("  %s: ShellExecuteA gives %s", tag,
              got > 32 ? "over 32" : "an error");
    } else if (x && has("/shn")) {
        SHELLEXECUTEINFOA e = { sizeof e };
        BOOL ok;
        e.fMask = 0x8000;
        e.lpFile = x + 4;
        e.nShow = SW_SHOWNORMAL;
        ok = ShellExecuteExA(&e);
        logf_("  %s: ShellExecuteExA=%d", tag, ok);
    } else if (x && (has("/pd") || has("/pn"))) {
        intptr_t got = _spawnl(has("/pd") ? _P_DETACH : _P_NOWAIT, x + 4, x + 4,
                               NULL);
        logf_("  %s: _spawnl %s", tag, got == -1 ? "fails" : "succeeds");
    } else if (x) {
        PROCESS_INFORMATION pi;
        STARTUPINFOA s2 = { sizeof s2 };
        DWORD got = 0, w;
        static char block[] = "PATH=C:\\WINDOWS;C:\\WINDOWS\\COMMAND\0"
                              "PRBVAR=block\0";
        DWORD flags = has("/new") ? CREATE_NEW_CONSOLE
                      : has("/det") ? DETACHED_PROCESS : 0;
        char command[256];
        BOOL ok;
        strcpy(command, x + 4);
        ok = CreateProcessA(0, command, 0, 0, !has("/ni"), flags,
                            has("/b") ? block : 0, 0, &s2, &pi);
        logf_("  %s: CreateProcessA=%d", tag, ok);
        if (ok && has("/2")) {
            PROCESS_INFORMATION second;
            Sleep(1000);
            strcpy(command, x + 4);
            strcat(command, "2");
            ok = CreateProcessA(0, command, 0, 0, TRUE, flags, 0, 0, &s2,
                                &second);
            logf_("  %s: the second CreateProcessA=%d", tag, ok);
            if (ok) {
                w = WaitForSingleObject(second.hProcess, 30000);
                logf_("  %s: the second child: wait=%lX", tag, w);
            }
            ok = TRUE;
        }
        if (ok && has("/k")) {
            DWORD from = GetTickCount(), before;
            Sleep(1500);
            before = GetTickCount();
            logf_("  %s: slept for %s", tag,
                  before - from < 3000 ? "less than 3 s" : "more than 3 s");
            ok = TerminateProcess(pi.hProcess, 0x55);
            logf_("  %s: TerminateProcess=%d after %s", tag, ok,
                  GetTickCount() - before < 1000 ? "less than 1 s"
                                                 : "more than 1 s");
        }
        if (ok && !has("/nowait")) {
            w = WaitForSingleObject(pi.hProcess, 30000);
            GetExitCodeProcess(pi.hProcess, &got);
            logf_("  %s: its child: wait=%lX exit code=%lX", tag, w, got);
        }
    }
    while (GetTickCount() - start < ms) {
        MSG m;
        while (gui && !has("/n") && PeekMessageA(&m, 0, 0, 0, PM_REMOVE))
            DispatchMessageA(&m);
        Sleep(20);
    }
    logf_("%s %s ends with %lX", gui ? "gui" : "console", tag, code);
    if (has("/t"))
        TerminateProcess(GetCurrentProcess(), code);
    if (has("/f"))
        *(volatile int *)4 = 0;
    ExitProcess(code);
}
