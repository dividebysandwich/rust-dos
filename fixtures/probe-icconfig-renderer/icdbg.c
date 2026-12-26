/* Runs Impossible Creatures' ICConfig.exe with several local.ini files.
 * See README.md. Log: C:\PRB\ICDBG.TXT, ends with "done". */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#define DIR "C:\\PRB\\IC"

static HANDLE out;
static char first[128];
static int listed;
/* Memory that the other process sees at the same address, as Windows 9x
 * maps it, for the list boxes to write their texts to. */
static char *text;

static void say(const char *format, ...)
{
    char line[512];
    DWORD done;
    va_list args;
    va_start(args, format);
    wvsprintfA(line, format, args);
    va_end(args);
    lstrcatA(line, "\r\n");
    WriteFile(out, line, lstrlenA(line), &done, NULL);
    FlushFileBuffers(out);
}

static BOOL CALLBACK combo(HWND w, LPARAM want)
{
    char name[64];
    LRESULT n, i;
    GetClassNameA(w, name, sizeof name);
    if (lstrcmpiA(name, "ComboBox")) {
        text[0] = 0;
        SendMessageA(w, WM_GETTEXT, 300, (LPARAM)text);
        if (want && text[0])
            say("  %s: %s", name, text);
        return TRUE;
    }
    n = SendMessageA(w, CB_GETCOUNT, 0, 0);
    for (i = 0; i < n && i < 40; i++) {
        text[0] = 0;
        if (SendMessageA(w, CB_GETLBTEXTLEN, i, 0) < 128)
            SendMessageA(w, CB_GETLBTEXT, i, (LPARAM)text);
        /* The renderers' names start with the driver's: "Dx8 : ". */
        if ((text[0] == 'D' || text[0] == 'd') && text[1] == 'x') {
            say("  renderer %ld: \"%s\"%s", i, text,
                SendMessageA(w, CB_GETCURSEL, 0, 0) == i ? ", chosen" : "");
            if (!listed)
                lstrcpyA(first, text);
            listed = 1;
        }
    }
    return TRUE;
}

static DWORD process;
static HWND found;
static int messages;

static BOOL CALLBACK window(HWND w, LPARAM unused)
{
    DWORD p;
    char title[128];
    GetWindowThreadProcessId(w, &p);
    if (p == process && IsWindowVisible(w) && GetWindowTextA(w, title, sizeof title)) {
        found = w;
        messages = title[0] != 'I' || title[1] != 'm';
        say("  window \"%s\"", title);
    }
    return TRUE;
}

static DWORD peek(HANDLE p, DWORD at)
{
    DWORD v = 0xDEADDEAD, n;
    ReadProcessMemory(p, (void *)at, &v, 4, &n);
    return v;
}

static void poke(HANDLE p, DWORD at, BYTE v)
{
    DWORD n;
    WriteProcessMemory(p, (void *)at, &v, 1, &n);
    FlushInstructionCache(p, (void *)at, 1);
}

/* 401F48, after the search for the renderer's name (EBX) in the list whose
 * vector [ESP+10h] points to: EBP is the entry it found, or the list's end.
 * The program goes on with the entry's modes, from +34h to +38h. */
#define FOUND 0x401F48

static void lookup(HANDLE p, CONTEXT *c)
{
    char name[64];
    DWORD n, list = peek(p, c->Esp + 0x10), i;
    for (i = 0; i < 63; i++) {
        name[i] = 0;
        if (!ReadProcessMemory(p, (char *)c->Ebx + i, name + i, 1, &n) || !name[i])
            break;
    }
    name[i] = 0;
    say("  looks for \"%s\" among %lu: %s; its modes from %08lX to %08lX", name,
        (peek(p, list + 4) - peek(p, list)) / 0x80,
        c->Ebp == peek(p, list + 4) ? "NOT FOUND, takes the entry past the end" : "found",
        peek(p, c->Ebp + 0x34), peek(p, c->Ebp + 0x38));
}

/* ICConfig.exe with the local.ini that is there. It gets 25 s, then its
 * window is looked at and it is stopped. */
static void run(const char *what, int debug)
{
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    DEBUG_EVENT e;
    DWORD start, code, i;
    BYTE *z = (BYTE *)&si;
    int looked = 0, faults = 0, armed;
    CONTEXT c;
    say("%s", what);
    for (i = 0; i < sizeof si; i++)
        ((volatile BYTE *)z)[i] = 0;
    si.cb = sizeof si;
    if (!CreateProcessA(DIR "\\ICConfig.exe", NULL, NULL, NULL, FALSE,
                        debug ? DEBUG_ONLY_THIS_PROCESS : 0, NULL, DIR, &si, &pi)) {
        say("  CreateProcess failed: %lu", GetLastError());
        return;
    }
    process = pi.dwProcessId;
    armed = 0;
    found = NULL;
    start = GetTickCount();
    for (;;) {
        if (debug && WaitForDebugEvent(&e, 100)) {
            DWORD answer = DBG_CONTINUE;
            if (e.dwDebugEventCode == EXCEPTION_DEBUG_EVENT) {
                EXCEPTION_RECORD *r = &e.u.Exception.ExceptionRecord;
                HANDLE t = pi.hThread;
                c.ContextFlags = CONTEXT_CONTROL | CONTEXT_INTEGER;
                if (r->ExceptionCode == EXCEPTION_BREAKPOINT && !armed) {
                    /* The loader's own breakpoint: the program is there. */
                    armed = 1;
                    if ((BYTE)peek(pi.hProcess, FOUND) == 0x8B)
                        poke(pi.hProcess, FOUND, 0xCC);
                    else
                        say("  another version of the program");
                } else if (r->ExceptionCode == EXCEPTION_BREAKPOINT &&
                           (DWORD)r->ExceptionAddress == FOUND && GetThreadContext(t, &c)) {
                    lookup(pi.hProcess, &c);
                    poke(pi.hProcess, FOUND, 0x8B);
                    c.Eip = FOUND;
                    c.EFlags |= 0x100;
                    SetThreadContext(t, &c);
                } else if (r->ExceptionCode == EXCEPTION_SINGLE_STEP) {
                    poke(pi.hProcess, FOUND, 0xCC);
                }
                if (r->ExceptionCode != EXCEPTION_BREAKPOINT &&
                    r->ExceptionCode != EXCEPTION_SINGLE_STEP) {
                    answer = DBG_EXCEPTION_NOT_HANDLED;
                    say("  exception %08lX at %08lX, %s chance, for %08lX", r->ExceptionCode,
                        r->ExceptionAddress, e.u.Exception.dwFirstChance ? "first" : "last",
                        r->NumberParameters > 1 ? r->ExceptionInformation[1] : 0);
                    if (!e.u.Exception.dwFirstChance || ++faults > 20)
                        TerminateProcess(pi.hProcess, 0xDEAD);
                }
            }
            if (e.dwDebugEventCode == EXIT_PROCESS_DEBUG_EVENT) {
                say("  exit code %lX", e.u.ExitProcess.dwExitCode);
                ContinueDebugEvent(e.dwProcessId, e.dwThreadId, answer);
                break;
            }
            ContinueDebugEvent(e.dwProcessId, e.dwThreadId, answer);
        }
        if (!debug && WaitForSingleObject(pi.hProcess, 100) == WAIT_OBJECT_0) {
            GetExitCodeProcess(pi.hProcess, &code);
            say("  exit code %lX", code);
            break;
        }
        if (!looked && GetTickCount() - start > 25000) {
            looked = 1;
            EnumWindows(window, 0);
            if (!found)
                say("  no window after 25 s");
            /* A debugged program that waits here still gets its events,
             * since its list boxes don't raise any. */
            if (found)
                EnumChildWindows(found, combo, messages);
            TerminateProcess(pi.hProcess, 0);
        }
    }
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
}

static void put(const char *renderer)
{
    char text[400];
    DWORD done;
    HANDLE f = CreateFileA(DIR "\\local.ini", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    wsprintfA(text,
              "[]\r\ncurrentmod=IC\r\nscreendepth=16\r\nscreendevice=%s\r\n"
              "screengamma=8\r\nscreenheight=600\r\nscreenwidth=800\r\n",
              renderer);
    WriteFile(f, text, lstrlenA(text), &done, NULL);
    CloseHandle(f);
}

void start(void)
{
    static const char *const names[][2] = {
        {"FILESYS.DLL", "Filesystem.dll"},
        {"LOCALIZE.DLL", "Localizer.dll"},
        {"Profiles\\Profile1\\PLAYERCF.LUA", "Profiles\\Profile1\\playercfg.lua"},
    };
    char from[MAX_PATH], to[MAX_PATH], lower[128];
    int i, debug = 1;
    const char *line = GetCommandLineA();
    for (; *line; line++)
        if (!lstrcmpiA(line, "/nodebug"))
            debug = 0;
    out = CreateFileA("C:\\PRB\\ICDBG.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                      CREATE_ALWAYS, 0, NULL);
    say("Windows %08lX", GetVersion());
    text = MapViewOfFile(CreateFileMappingA(INVALID_HANDLE_VALUE, NULL, PAGE_READWRITE, 0, 4096,
                                            NULL),
                         FILE_MAP_WRITE, 0, 0, 0);
    for (i = 0; i < 3; i++) {
        wsprintfA(from, DIR "\\%s", names[i][0]);
        wsprintfA(to, DIR "\\%s", names[i][1]);
        if (!CopyFileA(from, to, FALSE))
            say("CopyFile(%s) failed: %lu", to, GetLastError());
    }
    DeleteFileA(DIR "\\local.ini");
    run("no local.ini", debug);
    if (first[0]) {
        put(first);
        run("local.ini with the first renderer's name", debug);
        lstrcpyA(lower, first);
        CharLowerA(lower);
        put(lower);
        run("local.ini with that name in lower case", debug);
    }
    if (CopyFileA(DIR "\\GAME.INI", DIR "\\local.ini", FALSE))
        run("the local.ini the game wrote", debug);
    say("done");
    CloseHandle(out);
    ExitProcess(0);
}
