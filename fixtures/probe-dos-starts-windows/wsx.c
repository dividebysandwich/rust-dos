/* WSX.EXE, the Windows program that starts the probe's DOS programs and
 * batch files, each in a DOS box of its own, waits for each and logs its
 * exit code. WSX2.EXE to WSX9.EXE are the same program, for the other
 * sessions. */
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

/* Presses OK in each dialog box. */
static BOOL CALLBACK press(HWND w, LPARAM l)
{
    char name[64], text[128] = "";
    if (IsWindowVisible(w) && GetClassNameA(w, name, sizeof name) &&
        !strcmp(name, "#32770")) {
        GetWindowTextA(w, text, sizeof text);
        logf_("  dialog box [%s]: OK", text);
        PostMessageA(w, WM_COMMAND, IDOK, 0);
        PostMessageA(w, WM_COMMAND, IDCANCEL, 0);
    }
    return TRUE;
}

static BOOL dialogs;
static char *environment;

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
    ok = CreateProcessA(0, line, 0, 0, out != 0, 0, environment, 0,
                        &si, &pi);
    if (!ok) {
        logf_("wsx %s: CreateProcessA fails with %lu", tag, GetLastError());
        return;
    }
    if (kill) {
        Sleep(kill);
        ok = TerminateProcess(pi.hProcess, 0x77);
        logf_("wsx %s: TerminateProcess=%d", tag, ok);
    }
    if (dialogs && WaitForSingleObject(pi.hProcess, 10000))
        EnumWindows(press, 0);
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

/* The fourth session: the end of a DOS box with programs of both kinds,
 * a variable named in small letters, a Windows 3.1 program that starts
 * a DOS program, and a program that can't start. */
static void fourth(void)
{
    run("t3", "COMMAND.COM /C C:\\WS\\T3.BAT", 5000, 0);
    Sleep(10000);
    SetEnvironmentVariableA("prbsmall", "1");
    run("s1", "COMMAND.COM /C C:\\WS\\S1.BAT", 0, 0);
    show("S1.OUT");
    run("w1", "C:\\WS\\CHW.EXE w1 12000 3 /x C:\\WS\\W1.BAT", 0, 0);
    run("w2", "COMMAND.COM /C C:\\WS\\W2.BAT", 0, 0);
    Sleep(6000);
    run("x1", "COMMAND.COM /C C:\\WS\\X1.BAT", 0, 0);
}

/* The fifth session: the environment of a DOS box, the caller's own and
 * one it gives, and a program that needs a DLL that isn't there. */
static void fifth(void)
{
    static char block[] = "PATH=C:\\WINDOWS;C:\\WINDOWS\\COMMAND\0"
                          "PRBVAR=given\0prblow=given\0";
    SetEnvironmentVariableA("PRBVAR", "changed");
    SetEnvironmentVariableA("prblow", "changed");
    run("s2", "COMMAND.COM /C C:\\WS\\S2.BAT s2", 0, 0);
    show("S2.OUT");
    environment = block;
    run("s3", "COMMAND.COM /C C:\\WS\\S2.BAT s3", 0, 0);
    show("S2.OUT");
    run("s4", "C:\\WS\\CHG.EXE s4 0 0", 0, 0);
    environment = 0;
    dialogs = TRUE;
    run("x2", "COMMAND.COM /C C:\\WS\\X2.BAT", 0, 0);
}

/* The sixth session: the environment again, for a DOS program, windir in a
 * batch file, and what EXEC gives for programs that can't start. */
static void sixth(void)
{
    static char block[] = "PATH=C:\\WINDOWS;C:\\WINDOWS\\COMMAND\0"
                          "PRBVAR=given\0";
    environment = block;
    run("p1", "C:\\WS\\DEX.EXE p1 n C:\\WS\\CHG.EXE p1 0 0", 0, 0);
    environment = 0;
    run("v1", "COMMAND.COM /C C:\\WS\\V1.BAT", 0, 0);
    show("V1.OUT");
    dialogs = TRUE;
    run("x3", "C:\\WS\\DEX.EXE x3 n C:\\WS\\NODLL.EXE x3 0 7", 0, 0);
    run("x4", "C:\\WS\\DEX.EXE x4 n C:\\WS\\NODLLG.EXE x4 0 7", 0, 0);
    run("x5", "C:\\WS\\DEX.EXE x5 n C:\\WS\\ALPHA.EXE x5 0 7", 0, 0);
}

/* The seventh session: the environment of what the programs of a DOS box
 * and Windows 3.1 programs start, and SET of windir again. */
static void seventh(void)
{
    static char block[] = "PATH=C:\\WINDOWS;C:\\WINDOWS\\COMMAND\0"
                          "PRBVAR=given\0";
    run("v2", "COMMAND.COM /C C:\\WS\\V2.BAT", 0, 0);
    show("V2.OUT");
    run("q1", "COMMAND.COM /C C:\\WS\\Q1.BAT", 0, 0);
    show("Q1C.OUT");
    show("Q1G.OUT");
    environment = block;
    run("q2", "C:\\WS\\CHW.EXE q2 3000 0 /x C:\\WS\\CHG.EXE q2g 0 0", 0, 0);
    run("q3", "C:\\WS\\CHW.EXE q3 3000 0 /x C:\\WS\\CHW.EXE q3w 0 0", 0, 0);
    run("q4", "C:\\WS\\CHW.EXE q4 9000 0 /x C:\\WS\\Q.BAT Q4", 0, 0);
    show("Q4.OUT");
    environment = 0;
    run("q5", "COMMAND.COM /C C:\\WS\\Q5.BAT", 0, 0);
    Sleep(9000);
    show("Q5.OUT");
    run("q6", "COMMAND.COM /C C:\\WS\\Q6.BAT", 0, 0);
    show("Q6.OUT");
}

/* Starts `first`, and `second` 2 s later, ends the first one's process
 * after 2 more, and waits for both. */
static void two(const char *tag, const char *first, const char *second)
{
    PROCESS_INFORMATION a, b;
    STARTUPINFOA si = { sizeof si };
    char line[128];
    DWORD code = 0;
    logf_("== %s: %s and %s", tag, first, second);
    strcpy(line, first);
    CreateProcessA(0, line, 0, 0, FALSE, 0, 0, 0, &si, &a);
    Sleep(2000);
    strcpy(line, second);
    CreateProcessA(0, line, 0, 0, FALSE, 0, 0, 0, &si, &b);
    Sleep(2000);
    logf_("wsx %s: TerminateProcess=%d", tag,
          TerminateProcess(a.hProcess, 0x77));
    WaitForSingleObject(a.hProcess, 20000);
    GetExitCodeProcess(a.hProcess, &code);
    logf_("wsx %s: the first: exit code=%lX", tag, code);
    WaitForSingleObject(b.hProcess, 30000);
    GetExitCodeProcess(b.hProcess, &code);
    logf_("wsx %s: the second: exit code=%lX", tag, code);
    Sleep(SETTLE);
}

/* The eighth session: when the start of a program with windows returns,
 * console programs with a console of their own, two DOS boxes at once, and
 * the exit code of a COMMAND.COM in a DOS box. */
static void eighth(void)
{
    static const char *const box[] = { "i1", "i2", "i3", "i4", "m1", "m2",
                                       "o1", "o2", "j1", "z1" };
    char line[64];
    int i;
    for (i = 0; i < 10; i++) {
        sprintf(line, "COMMAND.COM /C C:\\WS\\%s.BAT", box[i]);
        CharUpperA(line);
        run(box[i], line, 0, 0);
        if (i < 4)
            Sleep(8000);
    }
    show("J1.OUT");
    show("J2.OUT");
    show("J3.OUT");
    run("i5", "C:\\WS\\DEX.EXE i5 n C:\\WS\\CHG.EXE i5 500 0 /s", 0, 0);
    run("i6", "C:\\WS\\DEX.EXE i6 n C:\\WS\\CHG.EXE i6 6000 0 /n", 0, 0);
    run("i7", "C:\\WS\\DEX.EXE i7 n C:\\WS\\CHW.EXE i7 500 0 /s", 0, 0);
    run("k1", "C:\\WS\\CHC.EXE k1 0 0 /v /x C:\\WS\\Q.BAT K1", 0, 0);
    show("K1.OUT");
    run("k2", "C:\\WS\\CHC.EXE k2 0 0 /v /x C:\\WS\\DEX.EXE k2 n "
              "C:\\WS\\CHC.EXE k2c 0 0", 0, 0);
    run("k3", "C:\\WS\\CHC.EXE k3 0 0 /v /new /x C:\\WS\\Q.BAT K3", 0, 0);
    show("K3.OUT");
    run("k4", "C:\\WS\\CHC.EXE k4 0 0 /v /det /x C:\\WS\\Q.BAT K4", 0, 0);
    show("K4.OUT");
    run("k5", "C:\\WS\\CHC.EXE k5 0 0 /v /b /x C:\\WS\\Q.BAT K5", 0, 0);
    show("K5.OUT");
    run("k6", "COMMAND.COM /C C:\\WS\\K6.BAT", 0, 0);
    show("K6.OUT");
    show("K7.OUT");
    show("K8.OUT");
    show("K9.OUT");
    show("K92.OUT");
    two("r1", "COMMAND.COM /C C:\\WS\\R1.BAT",
        "COMMAND.COM /C C:\\WS\\R2.BAT");
    run("r3", "COMMAND.COM /C C:\\WS\\R3.BAT", 4000, 0);
    Sleep(9000);
}

/* The ninth session: how a Windows 3.1 program's LoadModule and EXEC give
 * the environment, console programs that end in other ways, and more
 * programs that can't start. */
static void ninth(void)
{
    static const char *const bad[] = { "ALPHAG", "NOFUNC", "NOFUNCG", "HALF",
                                       "HALFG", "HALFW" };
    static char block[] = "PATH=C:\\WINDOWS;C:\\WINDOWS\\COMMAND\0"
                          "PRBVAR=given\0";
    char line[80];
    int i;
    environment = block;
    for (i = 0; i < 4; i++) {
        sprintf(line, "C:\\WS\\CHW.EXE u%d 4000 0 /%c%d", i + 1,
                i > 1 ? 'i' : 'l', i & 1);
        run("u", line, 0, 0);
    }
    environment = 0;
    run("e4", "C:\\WS\\DEX.EXE e4 n C:\\WS\\CHC.EXE e4 0 0x1207 /t", 0, 0);
    dialogs = TRUE;
    run("e5", "C:\\WS\\DEX.EXE e5 n C:\\WS\\CHC.EXE e5 0 0 /f", 0, 0);
    for (i = 0; i < 6; i++) {
        sprintf(line, "C:\\WS\\DEX.EXE x%d n C:\\WS\\%s.EXE x%d 0 7", i + 6,
                bad[i], i + 6);
        run(bad[i], line, 0, 0);
    }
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
    if (strstr(argv[0], "WSX8")) {
        eighth();
        logf_("done");
        return 0;
    }
    if (strstr(argv[0], "WSX9")) {
        ninth();
        logf_("done");
        return 0;
    }
    if (strstr(argv[0], "WSX7")) {
        seventh();
        logf_("done");
        return 0;
    }
    if (strstr(argv[0], "WSX6")) {
        sixth();
        logf_("done");
        return 0;
    }
    if (strstr(argv[0], "WSX5")) {
        fifth();
        logf_("done");
        return 0;
    }
    if (strstr(argv[0], "WSX4")) {
        fourth();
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
