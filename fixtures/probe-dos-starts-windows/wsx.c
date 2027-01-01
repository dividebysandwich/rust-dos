/* WSX.EXE, the Windows program that starts the probe's DOS programs and
 * batch files, each in a DOS box of its own, waits for each and logs its
 * exit code. WSX2.EXE to WSX18.EXE are the same program, for the other
 * sessions. */
#include <windows.h>
#include <tlhelp32.h>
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

/* The tenth session: the screen after > NUL, EXIT, when LoadModule and
 * AX=4B00h return, other ways to start a batch file from a console, and a
 * program for another processor whose DOS stub ends with 5. */
static void tenth(void)
{
    run("z5", "COMMAND.COM /C C:\\WS\\Z5.BAT", 0, 0);
    run("z6", "COMMAND.COM /C C:\\WS\\Z6.BAT", 0, 0);
    run("o4", "COMMAND.COM /C C:\\WS\\O4.BAT", 0, 0);
    run("u5", "C:\\WS\\CHW.EXE u5 9000 0 /l0 /t", 0, 0);
    run("u6", "C:\\WS\\CHW.EXE u6 9000 0 /i0 /t", 0, 0);
    run("k10", "C:\\WS\\CHC.EXE k10 5000 0 /v /sh /x C:\\WS\\QS.BAT", 0, 0);
    show("QS.OUT");
    run("k11", "C:\\WS\\CHG.EXE k11 0 0 /v /ac /x C:\\WS\\Q.BAT K11", 0, 0);
    show("K11.OUT");
    dialogs = TRUE;
    run("x12", "C:\\WS\\DEX.EXE x12 n C:\\WS\\ALPHA5.EXE x12 0 7", 0, 0);
}

/* The programs of C:\\WS that run, and the DOS boxes, by Toolhelp. */
static void processes(const char *when)
{
    HANDLE all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    PROCESSENTRY32 p = { sizeof p };
    BOOL ok;
    for (ok = Process32First(all, &p); ok; ok = Process32Next(all, &p)) {
        char *name = strrchr(p.szExeFile, '\\');
        name = name ? name + 1 : p.szExeFile;
        if (strstr(p.szExeFile, "\\WS\\") || !lstrcmpiA(name, "WINOA386.MOD"))
            logf_("  %s: process %s", when, name);
    }
    CloseHandle(all);
}

/* As `run` for a box that may never end: after 25 s its process is ended. */
static void short_run(const char *tag, const char *command)
{
    PROCESS_INFORMATION pi;
    STARTUPINFOA si = { sizeof si };
    char line[256];
    DWORD code = 0, wait;
    strcpy(line, command);
    logf_("== %s: %s", tag, command);
    if (!CreateProcessA(0, line, 0, 0, FALSE, 0, environment, "C:\\WS", &si,
                        &pi)) {
        logf_("wsx %s: CreateProcessA fails with %lu", tag, GetLastError());
        return;
    }
    if (dialogs && WaitForSingleObject(pi.hProcess, 8000))
        EnumWindows(press, 0);
    wait = WaitForSingleObject(pi.hProcess, 25000);
    GetExitCodeProcess(pi.hProcess, &code);
    logf_("wsx %s: wait=%lX exit code=%lX", tag, wait, code);
    if (wait) {
        EnumWindows(title, 0);
        processes(tag);
        logf_("wsx %s: TerminateProcess=%d", tag,
              TerminateProcess(pi.hProcess, 0x77));
        Sleep(3000);
        processes("afterwards");
    }
    CloseHandle(pi.hProcess);
    CloseHandle(pi.hThread);
    Sleep(SETTLE);
}

/* As `short_run`, for a batch file. */
static void batch(const char *tag, const char *name)
{
    char line[64];
    sprintf(line, "COMMAND.COM /C C:\\WS\\%s.BAT", name);
    short_run(tag, line);
}

/* The eleventh session: how LoadModule, AX=4B00h and WinExec of a Windows
 * 3.1 program wait, the environment they give, and the other ways in which
 * a console program starts a batch file. */
static void eleventh(void)
{
    static const char *const load[] = {
        "l0:CHG.EXE:u7n_5000_0_/n", "l0:CHG.EXE:u7s_1000_0_/s",
        "l0:CHC.EXE:u7c_5000_0", "i0:CHG.EXE:u8n_5000_0_/n",
        "i0:CHG.EXE:u8s_1000_0_/s", "i0:CHC.EXE:u8c_5000_0",
        "w0:CHG.EXE:u9n_5000_0_/n", "w0:CHG.EXE:u9s_1000_0_/s",
        "w0:CHC.EXE:u9c_5000_0", "l0:TK.EXE:y1_/v_/p", "l1:TK.EXE:y2_/v",
        "i0:TK.EXE:y3_/v_/p", "i1:TK.EXE:y4_/v", "l1:Q.BAT:Y5",
        "i1:Q.BAT:Y6", "l0:SELFP16.EXE:", "l1:SELFP16.EXE:",
        "i1:SELFP16.EXE:", "l3:CHW.EXE:y7_0_0", "l3:CHG.EXE:y8_0_0",
        "l3:TK.EXE:y9_/v", "l3:SELFP16.EXE:", "l2:CHW.EXE:ya_0_0",
        "l2:CHG.EXE:yb_0_0", "l2:TK.EXE:yc_/v", "i2:CHW.EXE:yd_0_0",
        "l2:SELFP16.EXE:" };
    static const char *const start[] = {
        "k12 0 0 /v /fc /x C:\\WS\\Q.BAT K12",
        "k13 0 0 /v /fc /ac /x C:\\WS\\Q.BAT K13",
        "k15 5000 0 /v /pd /x C:\\WS\\QS.BAT",
        "k16 5000 0 /v /pn /x C:\\WS\\QS.BAT",
        "k17 5000 0 /v /shn /x C:\\WS\\QS.BAT", "k20 0 0 /nul" };
    static char block[] = "PATH=C:\\WINDOWS;C:\\WINDOWS\\COMMAND\0"
                          "PRBVAR=given\0";
    char line[128];
    int i;
    dialogs = TRUE;
    for (i = 0; i < 6; i++) {
        DeleteFileA("C:\\WS\\QS.OUT");
        sprintf(line, "C:\\WS\\CHC.EXE %s", start[i]);
        short_run("k", line);
        show(i == 0 ? "K12.OUT" : i == 1 ? "K13.OUT" : "QS.OUT");
    }
    for (i = 0; i < 27; i++) {
        environment = i > 8 ? block : 0;
        sprintf(line, "C:\\WS\\CHW.EXE u 7000 0 /+%s", load[i]);
        short_run("u", line);
    }
    environment = 0;
    show("Y5.OUT");
    show("Y6.OUT");
}

/* Starts `first`, and `second` 1.5 s later, and waits for both. */
static void both(const char *tag, const char *first, const char *second)
{
    PROCESS_INFORMATION a, b;
    STARTUPINFOA si = { sizeof si };
    char line[128];
    DWORD code = 0, wait;
    logf_("== %s: %s and %s", tag, first, second);
    strcpy(line, first);
    CreateProcessA(0, line, 0, 0, FALSE, 0, 0, 0, &si, &a);
    Sleep(1500);
    strcpy(line, second);
    CreateProcessA(0, line, 0, 0, FALSE, 0, 0, 0, &si, &b);
    wait = WaitForSingleObject(b.hProcess, 30000);
    GetExitCodeProcess(b.hProcess, &code);
    logf_("wsx %s: the second: wait=%lX exit code=%lX", tag, wait, code);
    wait = WaitForSingleObject(a.hProcess, 30000);
    GetExitCodeProcess(a.hProcess, &code);
    logf_("wsx %s: the first: wait=%lX exit code=%lX", tag, wait, code);
    Sleep(SETTLE);
}

/* Starts `command` with `in`, `out` and `err` as its standard handles. */
static void redirected(const char *tag, const char *command, HANDLE in,
                       HANDLE out, HANDLE err, BOOL inherit)
{
    PROCESS_INFORMATION pi;
    STARTUPINFOA si = { sizeof si };
    char line[128];
    DWORD code = 0, wait;
    logf_("== %s: %s", tag, command);
    strcpy(line, command);
    si.dwFlags = STARTF_USESTDHANDLES;
    si.hStdInput = in;
    si.hStdOutput = out;
    si.hStdError = err;
    if (!CreateProcessA(0, line, 0, 0, inherit, 0, 0, 0, &si, &pi)) {
        logf_("wsx %s: CreateProcessA fails with %lu", tag, GetLastError());
        return;
    }
    wait = WaitForSingleObject(pi.hProcess, 25000);
    GetExitCodeProcess(pi.hProcess, &code);
    logf_("wsx %s: wait=%lX exit code=%lX", tag, wait, code);
    if (wait) {
        EnumWindows(title, 0);
        TerminateProcess(pi.hProcess, 0x77);
    }
    Sleep(SETTLE);
}

static HANDLE input(void)
{
    SECURITY_ATTRIBUTES sa = { sizeof sa, 0, TRUE };
    return CreateFileA("C:\\WS\\IN.TXT", GENERIC_READ, 3, &sa, OPEN_EXISTING,
                       0, 0);
}

/* What a pipe holds, and whether its other ends are closed. */
static void drain(const char *tag, HANDLE from)
{
    char text[300];
    DWORD n = 0, i, there = 0;
    BOOL ok = PeekNamedPipe(from, 0, 0, 0, &there, 0);
    if (ok && there)
        ReadFile(from, text, sizeof text - 1, &n, 0);
    text[n] = 0;
    for (i = 0; i < n; i++)
        if (text[i] < 32)
            text[i] = text[i] == '\n' ? '|' : ' ';
    logf_("wsx %s: the pipe has [%s]", tag, text);
    CloseHandle(from);
}

/* The twelfth session: two DOS boxes at once, the end of a DOS box and of
 * the programs in it, CreateProcessA's standard handles, and START. */
static void twelfth(void)
{
    SECURITY_ATTRIBUTES sa = { sizeof sa, 0, TRUE };
    HANDLE in, out, err, r, w;
    DWORD n;
    both("a1", "C:\\WS\\TK.EXE a1a /l", "C:\\WS\\TK.EXE a1b /l");
    both("a2", "C:\\WS\\TK.EXE a2a /l", "COMMAND.COM /C C:\\WS\\A2.BAT");
    both("a3", "C:\\WS\\TK.EXE a3a /wC:\\WS\\A3.OUT",
         "COMMAND.COM /C C:\\WS\\Q.BAT A3");
    two("a4", "C:\\WS\\TK.EXE a4a /l", "C:\\WS\\TK.EXE a4b /l");
    batch("r4", "R4");
    batch("r5", "R5");
    logf_("== r6: R6.BAT, ended after 2.5 s");
    run("r6", "COMMAND.COM /C C:\\WS\\R6.BAT", 2500, 0);
    processes("r6");
    Sleep(5000);
    run("r7", "COMMAND.COM /C C:\\WS\\R7.BAT", 3500, 0);
    processes("r7");
    Sleep(9000);
    processes("r7, later");
    in = input();
    out = file("C:\\WS\\H3.OUT");
    redirected("h3", "C:\\WS\\TK.EXE h3 /r /o", in, out, out, TRUE);
    CloseHandle(in);
    CloseHandle(out);
    show("H3.OUT");
    in = input();
    out = file("C:\\WS\\H4.OUT");
    err = file("C:\\WS\\H4E.OUT");
    redirected("h4", "COMMAND.COM /C C:\\WS\\CHC.EXE h4 0 0 /r /err", in, out,
               err, TRUE);
    CloseHandle(in);
    CloseHandle(out);
    CloseHandle(err);
    show("H4.OUT");
    show("H4E.OUT");
    out = file("C:\\WS\\H5.OUT");
    err = file("C:\\WS\\H5E.OUT");
    redirected("h5", "COMMAND.COM /C C:\\WS\\H5.BAT", 0, out, err, TRUE);
    CloseHandle(out);
    CloseHandle(err);
    show("H5.OUT");
    show("H5E.OUT");
    CreatePipe(&r, &w, &sa, 0);
    redirected("h6", "C:\\WS\\TK.EXE h6 /o", 0, w, w, TRUE);
    CloseHandle(w);
    drain("h6", r);
    CreatePipe(&r, &w, &sa, 0);
    redirected("h7", "COMMAND.COM /C C:\\WS\\H5.BAT", 0, w, w, TRUE);
    CloseHandle(w);
    drain("h7", r);
    CreatePipe(&r, &w, &sa, 0);
    WriteFile(w, "piped\r\n", 7, &n, 0);
    out = file("C:\\WS\\H8.OUT");
    redirected("h8", "C:\\WS\\TK.EXE h8 /r /o", r, out, out, TRUE);
    CloseHandle(r);
    CloseHandle(w);
    CloseHandle(out);
    show("H8.OUT");
    out = file("C:\\WS\\H9.OUT");
    redirected("h9", "C:\\WS\\TK.EXE h9 /o", 0, out, out, FALSE);
    CloseHandle(out);
    show("H9.OUT");
    out = CreateFileA("C:\\WS\\HA.OUT", GENERIC_WRITE, 3, 0, CREATE_ALWAYS, 0,
                      0);
    redirected("ha", "C:\\WS\\TK.EXE ha /o", 0, out, out, TRUE);
    CloseHandle(out);
    show("HA.OUT");
    batch("hb", "HB");
    show("HB.OUT");
    batch("st1", "ST1");
    batch("st2", "ST2");
    show("ST2.OUT");
    dialogs = TRUE;
    batch("st3", "ST3");
    batch("st4", "ST4");
    short_run("x13", "C:\\WS\\BAD.EXE x13 0 7");
    batch("x14", "X14");
    short_run("x15", "C:\\WS\\DEX.EXE x15 n C:\\WS\\BAD.EXE x15 0 7");
}

/* The thirteenth session: what a DOS box's screen has after a program that
 * can't start, and the devices as standard handles. */
static void thirteenth(void)
{
    static const char *const bad[] = { "CHG", "CHC", "ALPHA", "ALPHA5",
        "ALPHAG", "NODLL", "NODLLG", "NOFUNC", "HALF", "HALFG", "HALFW" };
    static const char *const box[] = { "Z7", "Z8", "Z4", "D9", "D6", "D7",
                                       "D8", "DA", "DB" };
    char line[80];
    int i;
    dialogs = TRUE;
    short_run("t9", "C:\\WS\\DEX.EXE t9 s C:\\WS\\CHC.EXE t9 0 7 /q");
    for (i = 0; i < 11; i++) {
        sprintf(line, "C:\\WS\\DEX.EXE x%d s C:\\WS\\%s.EXE x%d 0 7", i + 16,
                bad[i], i + 16);
        short_run(bad[i], line);
    }
    for (i = 0; i < 9; i++)
        batch(box[i], box[i]);
}

/* The fourteenth session: when the end of a DOS program that a console
 * program started comes, and what START's programs get. */
static void fourteenth(void)
{
    DWORD from;
    batch("r8", "R4");
    batch("st5", "ST5");
    from = GetTickCount();
    run("r9", "COMMAND.COM /C C:\\WS\\R6.BAT", 2500, 0);
    from = GetTickCount() - from;
    logf_("wsx r9: all that took %s", from < 9000 ? "less than 9 s" :
          "more than 9 s");
    processes("r9");
}

/* The fifteenth session: a program information file. */
static void fifteenth(void)
{
    short_run("k19", "C:\\WS\\QPIF.PIF");
    show("QS.OUT");
    DeleteFileA("C:\\WS\\QS.OUT");
    short_run("k18", "C:\\WS\\CHC.EXE k18 5000 0 /v /sh /x C:\\WS\\QPIF.PIF");
    show("QS.OUT");
    DeleteFileA("C:\\WS\\QS.OUT");
    short_run("k14", "C:\\WS\\CHC.EXE k14 0 0 /v /x C:\\WS\\QPIF.PIF K14");
    show("QS.OUT");
}

/* The sixteenth session: two DOS programs that one console program starts,
 * and START without a program. */
static void sixteenth(void)
{
    short_run("k21", "C:\\WS\\CHC.EXE k21 0 0 /2 /x C:\\WS\\TK.EXE k21t /l /e");
    batch("st6", "ST6");
}

/* What the pipe `from` has, and whether it ends within 5 s of its writers'
 * end, as ReadFile would wait for that. */
static void read_all(const char *tag, HANDLE from)
{
    char text[200];
    DWORD n, i, there, tries = 0;
    while (tries < 50) {
        if (!PeekNamedPipe(from, 0, 0, 0, &there, 0)) {
            logf_("wsx %s: the pipe has ended: %lu", tag, GetLastError());
            break;
        }
        if (!there) {
            tries++;
            Sleep(100);
            continue;
        }
        ReadFile(from, text, sizeof text - 1, &n, 0);
        text[n] = 0;
        for (i = 0; i < n; i++)
            if (text[i] < 32)
                text[i] = text[i] == '\n' ? '|' : ' ';
        logf_("wsx %s: ReadFile gives [%s]", tag, text);
    }
    if (tries == 50)
        logf_("wsx %s: the pipe is empty and hasn't ended", tag);
    CloseHandle(from);
}

/* `command` reads a pipe, which gets `text` after 3 s, or nothing before
 * its end. */
static void late_pipe(const char *tag, const char *command, const char *text)
{
    SECURITY_ATTRIBUTES sa = { sizeof sa, 0, FALSE };
    PROCESS_INFORMATION pi;
    STARTUPINFOA si = { sizeof si };
    char line[128];
    HANDLE r, w, in;
    DWORD n, wait;
    logf_("== %s: %s", tag, command);
    CreatePipe(&r, &w, &sa, 0);
    DuplicateHandle(GetCurrentProcess(), r, GetCurrentProcess(), &in, 0, TRUE,
                    DUPLICATE_SAME_ACCESS);
    CloseHandle(r);
    strcpy(line, command);
    si.dwFlags = STARTF_USESTDHANDLES;
    si.hStdInput = in;
    si.hStdOutput = si.hStdError = file("C:\\WS\\LATE.OUT");
    CreateProcessA(0, line, 0, 0, TRUE, 0, 0, 0, &si, &pi);
    CloseHandle(in);
    wait = WaitForSingleObject(pi.hProcess, 3000);
    logf_("wsx %s: after 3 s: wait=%lX", tag, wait);
    if (text)
        WriteFile(w, text, strlen(text), &n, 0);
    else
        CloseHandle(w);
    wait = WaitForSingleObject(pi.hProcess, 15000);
    logf_("wsx %s: then: wait=%lX", tag, wait);
    if (text)
        CloseHandle(w);
    if (wait) {
        wait = WaitForSingleObject(pi.hProcess, 10000);
        logf_("wsx %s: at the pipe's end: wait=%lX", tag, wait);
        TerminateProcess(pi.hProcess, 0x77);
    }
    CloseHandle(si.hStdOutput);
    Sleep(SETTLE);
}

/* The seventeenth session: the standard handles that a starter has and
 * doesn't name, the console functions on NUL, START of a Windows 3.1
 * program, and more of LoadModule, AX=4B00h and WinExec. */
static void seventeenth(void)
{
    static const char *const load[] = {
        "l3:CHW.EXE:yl_0_0_/w", "l0:CHW.EXE:ym_0_0_/w", "i0:YB.BAT:",
        "i0:YB.BAT:arg", "w0:YB.BAT:arg", "w0:CHG.EXE:u11_4000_0" };
    static const char *const slow[] = {
        "l0:CHG.EXE:u12l_20000_0_/n", "i0:CHG.EXE:u12i_20000_0_/n",
        "w0:CHG.EXE:u12w_20000_0_/n" };
    PROCESS_INFORMATION pi;
    STARTUPINFOA si = { sizeof si };
    char line[128];
    DWORD code = 0, wait;
    int i;
    dialogs = TRUE;
    short_run("c1", "C:\\WS\\CHC.EXE c1 0 0 /so /x C:\\WS\\TK.EXE c1t /o");
    show("C1.OUT");
    short_run("c2", "C:\\WS\\CHC.EXE c2 0 0 /so /ni /x C:\\WS\\TK.EXE c2t /o");
    show("C2.OUT");
    short_run("c3", "C:\\WS\\CHG.EXE c3 0 0 /so /x C:\\WS\\TK.EXE c3t /o");
    show("C3.OUT");
    batch("hc", "HC");
    show("C4.OUT");
    show("C5.OUT");
    show("C6.OUT");
    show("C7.OUT");
    show("C8.OUT");
    show("C9.OUT");
    show("CP.OUT");
    batch("nc", "NC");
    show("NC4.OUT");
    batch("st7", "ST7");
    for (i = 0; i < 6; i++) {
        sprintf(line, "C:\\WS\\CHW.EXE u 7000 0 /+%s", load[i]);
        short_run("u", line);
    }
    show("YB.OUT");
    for (i = 0; i < 3; i++) {
        sprintf(line, "C:\\WS\\CHW.EXE u 24000 0 /+%s", slow[i]);
        run("u12", line, 0, 0);
    }
    batch("r10", "R5");
    logf_("== r11: R6.BAT, ended after 2.5 s");
    strcpy(line, "COMMAND.COM /C C:\\WS\\R6.BAT");
    CreateProcessA(0, line, 0, 0, FALSE, 0, 0, 0, &si, &pi);
    Sleep(2500);
    i = TerminateProcess(pi.hProcess, 0x77);
    GetExitCodeProcess(pi.hProcess, &code);
    wait = WaitForSingleObject(pi.hProcess, 0);
    logf_("wsx r11: TerminateProcess=%d, then exit code=%lX wait=%lX", i, code,
          wait);
    wait = WaitForSingleObject(pi.hProcess, 20000);
    logf_("wsx r11: wait=%lX", wait);
}

/* The eighteenth session: a DOS program's and a batch file's pipes, and
 * DOS's console input functions with a file or a pipe. */
static void eighteenth(void)
{
    static const char *const piped[] = { "HP1", "HP2", "HP3", "H5" };
    SECURITY_ATTRIBUTES sa = { sizeof sa, 0, TRUE };
    HANDLE in, out, r, w;
    DWORD n;
    int i;
    char line[64];
    static const char typed[] = "abcdline\r\nABCDLINE\r\nq";
    dialogs = TRUE;
    CreatePipe(&r, &w, &sa, 0);
    in = input();
    redirected("p1", "C:\\WS\\TK.EXE p1 /h /o /O", in, w, w, TRUE);
    CloseHandle(in);
    CloseHandle(w);
    read_all("p1", r);
    out = file("C:\\WS\\P2.OUT");
    in = input();
    redirected("p2", "C:\\WS\\TK.EXE p2 /h /o /O", in, out, out, TRUE);
    CloseHandle(in);
    CloseHandle(out);
    show("P2.OUT");
    late_pipe("p3", "C:\\WS\\TK.EXE p3 /h /r", "late\r\n");
    late_pipe("p4", "C:\\WS\\TK.EXE p4 /r", 0);
    CreatePipe(&r, &w, &sa, 0);
    WriteFile(w, typed, strlen(typed), &n, 0);
    out = file("C:\\WS\\P5.OUT");
    redirected("p5", "C:\\WS\\TK.EXE p5 /i /i", r, out, out, TRUE);
    CloseHandle(r);
    CloseHandle(w);
    CloseHandle(out);
    show("P5.OUT");
    batch("i1", "IA");
    show("IA.OUT");
    for (i = 0; i < 4; i++) {
        CreatePipe(&r, &w, &sa, 0);
        in = input();
        sprintf(line, "COMMAND.COM /C C:\\WS\\%s.BAT", piped[i]);
        redirected(piped[i], line, in, w, w, TRUE);
        CloseHandle(in);
        CloseHandle(w);
        read_all(piped[i], r);
    }
    batch("i2", "IB");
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
    if (strstr(argv[0], "WSX11") || strstr(argv[0], "WSX12") ||
        strstr(argv[0], "WSX13") || strstr(argv[0], "WSX14") ||
        strstr(argv[0], "WSX15") || strstr(argv[0], "WSX16") ||
        strstr(argv[0], "WSX17") || strstr(argv[0], "WSX18")) {
        SetCurrentDirectoryA("C:\\WS");
        if (strstr(argv[0], "WSX11"))
            eleventh();
        else if (strstr(argv[0], "WSX12"))
            twelfth();
        else if (strstr(argv[0], "WSX13"))
            thirteenth();
        else if (strstr(argv[0], "WSX14"))
            fourteenth();
        else if (strstr(argv[0], "WSX15"))
            fifteenth();
        else if (strstr(argv[0], "WSX16"))
            sixteenth();
        else if (strstr(argv[0], "WSX17"))
            seventeenth();
        else
            eighteenth();
        logf_("done");
        return 0;
    }
    if (strstr(argv[0], "WSX10")) {
        tenth();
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
