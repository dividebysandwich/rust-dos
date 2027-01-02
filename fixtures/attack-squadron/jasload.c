/* Plays Attack Squadron's first campaign save and load on real Windows 98
 * with input of its own, and logs the exception that ends the game.
 *
 *     JASLOAD.EXE SCRIPT LOG
 *
 * SCRIPT's lines are "run DIR|EXE" first, then "wait MS", "click X Y" (in
 * pixels of the screen that the game set), "type TEXT", "key VK",
 * "state NAME" and "end". The game runs as this program's debuggee, so the
 * log gets the exception's code and address.
 *
 * "state" reads two pointers of the 1.01b program: whether the side and
 * the mission of the campaign's start are the parser's placeholder for a
 * name that it didn't find. */
#include <windows.h>
#include <stdio.h>
#include <stdarg.h>
#include <string.h>

#define NOT_FOUND 0xB02E50 /* the placeholder */
#define STARTS 0x89CC38    /* start missions: an array, then their number */

static FILE *out;
static HANDLE game;
static volatile LONG over;
static char script[4096], *at = script;

/* The script's next line, or NULL. */
static char *next(void)
{
    char *l = at;
    if (!*l)
        return NULL;
    at += strcspn(at, "\r\n");
    while (*at == '\r' || *at == '\n')
        *at++ = 0;
    return l;
}

static void say(const char *f, ...)
{
    va_list a;
    va_start(a, f);
    vfprintf(out, f, a);
    va_end(a);
    fputc('\n', out);
    fflush(out);
}

static DWORD peek(DWORD at)
{
    DWORD v = 0, n = 0;
    if (!ReadProcessMemory(game, (void *)at, &v, 4, &n) || n != 4)
        return 0xFFFFFFFF;
    return v;
}

static void state(const char *name)
{
    DWORD first = peek(peek(STARTS));
    say("%s: start missions %ld, side %s, mission %s", name, peek(STARTS + 4),
        peek(first) == NOT_FOUND ? "not found" : "found",
        peek(first + 4) == NOT_FOUND ? "not found" : "found");
}

static void press(int vk)
{
    keybd_event((BYTE)vk, (BYTE)MapVirtualKey(vk, 0), 0, 0);
    Sleep(120);
    keybd_event((BYTE)vk, (BYTE)MapVirtualKey(vk, 0), KEYEVENTF_KEYUP, 0);
    Sleep(120);
}

static void click(int x, int y)
{
    int w = GetSystemMetrics(SM_CXSCREEN), h = GetSystemMetrics(SM_CYSCREEN);
    mouse_event(MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE,
                (x * 65536 + w / 2) / w, (y * 65536 + h / 2) / h, 0, 0);
    Sleep(300);
    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    Sleep(150);
    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
}

static DWORD WINAPI play(void *unused)
{
    char *l;
    while ((l = next())) {
        int x, y;
        if (over)
            return 0;
        if (sscanf(l, "wait %d", &x) == 1)
            Sleep(x);
        else if (sscanf(l, "click %d %d", &x, &y) == 2)
            click(x, y);
        else if (sscanf(l, "key %d", &x) == 1)
            press(x);
        else if (!strncmp(l, "type ", 5)) {
            char *c;
            for (c = l + 5; *c; c++)
                press(VkKeyScan(*c) & 0xFF);
        } else if (!strncmp(l, "state ", 6))
            state(l + 6);
        else if (!strcmp(l, "end"))
            break;
    }
    say("the script ended, game %s",
        WaitForSingleObject(game, 0) == WAIT_TIMEOUT ? "running" : "ended");
    over = 1;
    return 0;
}

int main(int argc, char **argv)
{
    STARTUPINFO si;
    PROCESS_INFORMATION pi;
    DEBUG_EVENT e;
    DWORD id;
    char *l, *exe;
    FILE *s;
    OSVERSIONINFO v;

    if (argc != 3 || !(s = fopen(argv[1], "rb")))
        return 2;
    script[fread(script, 1, sizeof script - 1, s)] = 0;
    fclose(s);
    out = fopen(argv[2], "w");
    v.dwOSVersionInfoSize = sizeof v;
    GetVersionEx(&v);
    say("Windows %ld.%ld.%ld%s", v.dwMajorVersion, v.dwMinorVersion,
        v.dwBuildNumber & 0xFFFF, v.szCSDVersion);
    l = next();
    l += 4; /* run */
    exe = strchr(l, '|');
    *exe++ = 0;
    memset(&si, 0, sizeof si);
    si.cb = sizeof si;
    SetCurrentDirectory(l);
    if (!CreateProcess(exe, NULL, NULL, NULL, FALSE,
                       DEBUG_ONLY_THIS_PROCESS, NULL, l, &si, &pi)) {
        say("CreateProcess: error %ld", GetLastError());
        say("done");
        return 1;
    }
    game = pi.hProcess;
    CreateThread(NULL, 0, play, NULL, 0, &id);
    while (!over) {
        DWORD go = DBG_CONTINUE;
        if (!WaitForDebugEvent(&e, 200))
            continue;
        if (e.dwDebugEventCode == EXCEPTION_DEBUG_EVENT) {
            EXCEPTION_RECORD *r = &e.u.Exception.ExceptionRecord;
            if (r->ExceptionCode != EXCEPTION_BREAKPOINT) {
                go = DBG_EXCEPTION_NOT_HANDLED;
                say("exception %08lX at %08lX, %s chance, parameters %lX %08lX",
                    r->ExceptionCode, (DWORD)r->ExceptionAddress,
                    e.u.Exception.dwFirstChance ? "first" : "last",
                    r->NumberParameters > 0 ? (DWORD)r->ExceptionInformation[0] : 0,
                    r->NumberParameters > 1 ? (DWORD)r->ExceptionInformation[1] : 0);
            }
        } else if (e.dwDebugEventCode == EXIT_PROCESS_DEBUG_EVENT) {
            say("the game ended with %08lX", e.u.ExitProcess.dwExitCode);
            over = 1;
        }
        ContinueDebugEvent(e.dwProcessId, e.dwThreadId, go);
    }
    say("done");
    fclose(out);
    return 0;
}
