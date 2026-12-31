/* WSX.EXE, the Windows program that starts the probe's DOS programs and
 * batch files, each in a DOS box of its own, waits for each and logs its
 * exit code. WSX2.EXE is the same program, for the second session. */
#include <windows.h>
#include <stdio.h>
#include <string.h>
#include "log.h"

#define SETTLE 4000

/* The titles of the visible windows, logged when a DOS box doesn't end. */
static BOOL CALLBACK title(HWND w, LPARAM l)
{
    char text[128];
    if (IsWindowVisible(w) && GetWindowTextA(w, text, sizeof text))
        logf_("  window [%s]", text);
    return TRUE;
}

static void run(const char *tag, const char *command, DWORD kill, HANDLE out)
{
    PROCESS_INFORMATION pi;
    STARTUPINFOA si = { sizeof si };
    char line[256];
    DWORD code = 0, wait;
    BOOL ok;
    strcpy(line, command);
    SetCurrentDirectoryA("C:\\WS");
    logf_("== %s: %s", tag, command);
    if (out) {
        si.dwFlags = STARTF_USESTDHANDLES;
        si.hStdInput = GetStdHandle(STD_INPUT_HANDLE);
        si.hStdOutput = si.hStdError = out;
    }
    ok = CreateProcessA(0, line, 0, 0, out != 0, 0, 0, 0, &si, &pi);
    if (!ok) {
        logf_("wsx %s: CreateProcessA fails with %lu", tag, GetLastError());
        return;
    }
    if (kill) {
        Sleep(kill);
        ok = TerminateProcess(pi.hProcess, 0x77);
        logf_("wsx %s: TerminateProcess=%d", tag, ok);
    }
    wait = WaitForSingleObject(pi.hProcess, 60000);
    GetExitCodeProcess(pi.hProcess, &code);
    logf_("wsx %s: wait=%lX exit code=%lX", tag, wait, code);
    if (wait) {
        EnumWindows(title, 0);
        wait = WaitForSingleObject(pi.hProcess, 60000);
        GetExitCodeProcess(pi.hProcess, &code);
        logf_("wsx %s: 60 s later: wait=%lX exit code=%lX", tag, wait, code);
    }
    CloseHandle(pi.hProcess);
    CloseHandle(pi.hThread);
    Sleep(SETTLE);
}

/* Log the lines of a file that a redirection wrote. */
static void show(const char *name)
{
    char path[64], buf[600];
    DWORD n = 0, i;
    HANDLE h;
    sprintf(path, "C:\\WS\\%s", name);
    h = CreateFileA(path, GENERIC_READ, 3, 0, OPEN_EXISTING, 0, 0);
    if (h == INVALID_HANDLE_VALUE) {
        logf_("file %s: isn't there", name);
        return;
    }
    ReadFile(h, buf, sizeof buf - 1, &n, 0);
    CloseHandle(h);
    for (i = 0; i < n; i++)
        if (buf[i] == '\r')
            buf[i] = ' ';
        else if (buf[i] == '\n')
            buf[i] = '|';
    buf[n] = 0;
    logf_("file %s: [%s]", name, buf);
}

static HANDLE file(const char *path)
{
    SECURITY_ATTRIBUTES sa = { sizeof sa, 0, TRUE };
    return CreateFileA(path, GENERIC_WRITE, 3, &sa, CREATE_ALWAYS, 0, 0);
}

/* The second session: exit codes of COMMAND.COM, whether a DOS box ends
 * after a console program, and the current directory. */
static void second(void)
{
    /* The same exit codes from DOS programs. */
    run("e1", "COMMAND.COM /C C:\\WS\\TK.EXE e1 /e9", 0, 0);
    run("e2", "C:\\WS\\E2.BAT", 0, 0);
    run("e3", "C:\\WS\\TK.EXE e3 /e9", 0, 0);
    /* A console program last, or before a DOS program, again. */
    run("f1", "C:\\WS\\F1.BAT", 0, 0);
    run("f2", "C:\\WS\\F2.BAT", 0, 0);
    run("f3", "COMMAND.COM /C C:\\WS\\F3.BAT", 0, 0);
    run("f4", "C:\\WS\\DEX.EXE f4 n C:\\WS\\CHC.EXE f4 2000 5", 0, 0);
    run("f5", "C:\\WS\\F5.BAT", 0, 0);
    show("F5.OUT");
}

/* The third session: a second COMMAND.COM's environment, and a command
 * line without arguments. */
static void third(void)
{
    run("g1", "COMMAND.COM /C C:\\WS\\G1.BAT", 0, 0);
    run("g2", "COMMAND.COM /C C:\\WS\\CHC.EXE", 0, 0);
    run("g3", "COMMAND.COM /C C:\\WS\\CHG.EXE", 0, 0);
}

int main(int argc, char **argv)
{
    HANDLE h;
    (void)argc;
    DeleteFileA(LOG);
    logf_("GetVersion=%lX", GetVersion());
    if (strstr(argv[0], "WSX2")) {
        second();
        logf_("done");
        return 0;
    }
    if (strstr(argv[0], "WSX3")) {
        third();
        logf_("done");
        return 0;
    }
    /* Batch files: a console program, one with a window, a Win16 one. */
    run("b1", "COMMAND.COM /C C:\\WS\\B1.BAT", 0, 0);
    run("b2", "COMMAND.COM /C C:\\WS\\B2.BAT", 0, 0);
    run("b3", "C:\\WS\\B3.BAT", 0, 0);
    /* Redirections. */
    run("b4", "C:\\WS\\B4.BAT", 0, 0);
    show("B4A.OUT");
    show("B4C.OUT");
    /* START and START /W. */
    run("b5", "C:\\WS\\B5.BAT", 0, 0);
    /* Exit codes of more than a byte. */
    run("b6", "C:\\WS\\B6.BAT", 0, 0);
    /* The end of the batch file while the window is up, and the DOS
     * box's own exit code. */
    run("b7", "C:\\WS\\B7.BAT", 0, 0);
    run("b8", "C:\\WS\\B8.BAT", 0, 0);
    run("c1", "COMMAND.COM /C C:\\WS\\CHC.EXE c1 500 5", 0, 0);
    run("c2", "COMMAND.COM /C C:\\WS\\CHG.EXE c2 2000 5", 0, 0);
    /* INT 21h AX=4B00h. */
    run("d1", "C:\\WS\\DEX.EXE d1 n C:\\WS\\CHC.EXE d1 2000 5 tail", 0, 0);
    run("d2", "C:\\WS\\DEX.EXE d2 n C:\\WS\\CHG.EXE d2 2000 5 tail", 0, 0);
    run("d3", "C:\\WS\\DEX.EXE d3 n C:\\WS\\CHW.EXE d3 2000 5 tail", 0, 0);
    run("d4", "C:\\WS\\DEX.EXE d4 e C:\\WS\\CHC.EXE d4 2000 5", 0, 0);
    show("D4.OUT");
    run("d5", "C:\\WS\\DEX.EXE d5 n C:\\WS\\CHC.EXE d5 0 0x1234", 0, 0);
    /* A DOS program that the console program starts. */
    run("n1", "C:\\WS\\N1.BAT", 0, 0);
    /* The end of the DOS box while its child runs. */
    run("t1", "COMMAND.COM /C C:\\WS\\CHC.EXE t1 5000 5", 3000, 0);
    run("t2", "COMMAND.COM /C C:\\WS\\CHG.EXE t2 5000 5", 3000, 0);
    /* The standard output that CreateProcessA gives the DOS box. */
    h = file("C:\\WS\\H1.OUT");
    run("h1", "COMMAND.COM /C C:\\WS\\CHC.EXE h1 500 0", 0, h);
    CloseHandle(h);
    show("H1.OUT");
    h = file("C:\\WS\\H2.OUT");
    run("h2", "C:\\WS\\TK.EXE h2 /o", 0, h);
    CloseHandle(h);
    show("H2.OUT");
    logf_("done");
    return 0;
}
