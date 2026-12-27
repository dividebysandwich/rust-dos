/* HUGOSTRM.EXE: starts Hugo: Wild River (Hugo Classic 4) from D: as its
   debugger, begins a game with Enter, then touches nothing. Logs the DLLs
   it loads and every exception: its code, its address, and the address
   that an access violation read or wrote. A breakpoint after the first
   fills of a sound (34601C22 in SFX32DIRX.DLL) logs its slot, whether it is
   streamed and loops, its length, its position and the loop flag that the
   slot still has from the sound before.
   With FIX as 1 it also writes the bytes of rust-dos's game fix,
   hugo-stream-loop, over the DLL's in memory.
   HUGOSTRM.EXE [SECONDS [RUNS [FIX]]] writes C:\HUGOSTRM.LOG: 660, 1, 0.
   A second run in one boot didn't start the game. */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>

#define STARTED 0x34601C22

static FILE *out;
static HANDLE process, thread;
static int step, fix;
static DWORD start;

static void key(BYTE vk, BYTE scan)
{
    keybd_event(vk, scan, 0, 0);
    Sleep(100);
    keybd_event(vk, scan, KEYEVENTF_KEYUP, 0);
}

static DWORD WINAPI keys(void *arg)
{

    /* The logo, then the menu, whose first line starts a game. The keys
       after that skip nothing: the film before the game takes them. */
    Sleep(60000);
    key(VK_RETURN, 0x1C);
    return 0;
}

static void line(const char *text)
{
    fprintf(out, "%4lu s  %s\n", (GetTickCount() - start) / 1000, text);
    fflush(out);
}

static BYTE poke(BYTE b)
{
    BYTE old = 0;
    DWORD n, was;
    VirtualProtectEx(process, (void *)STARTED, 1, PAGE_EXECUTE_READWRITE, &was);
    ReadProcessMemory(process, (void *)STARTED, &old, 1, &n);
    WriteProcessMemory(process, (void *)STARTED, &b, 1, &n);
    FlushInstructionCache(process, (void *)STARTED, 1);
    return old;
}

static void patch(void)
{
    static const BYTE old[11] = { 0xC6, 0x44, 0x07, 0x1A, 0x01, 0x8B, 0x8E, 0x78, 0x04, 0, 0 };
    static const BYTE new[11] = { 0x66, 0xC7, 0x44, 0x07, 0x19, 0, 1, 0x8B, 0xC8, 0x66, 0x90 };
    BYTE was[11];
    DWORD n, prot;
    void *at = (void *)0x34601B37;
    VirtualProtectEx(process, at, 11, PAGE_EXECUTE_READWRITE, &prot);
    ReadProcessMemory(process, at, was, 11, &n);
    if (memcmp(was, old, 11) || !WriteProcessMemory(process, at, new, 11, &n))
        line("fix not written");
    else
        line("fix written");
    FlushInstructionCache(process, at, 11);
}

/* The game is at the breakpoint: EDI is the slot's offset, EBP the sound
   and ESI the sound system, which has the slots at +478h. */
static void started(void)
{
    CONTEXT c;
    DWORD n, slots = 0;
    BYTE slot[0x50], sound[0x24];
    char text[200];
    c.ContextFlags = CONTEXT_FULL;
    GetThreadContext(thread, &c);
    ReadProcessMemory(process, (void *)(c.Esi + 0x478), &slots, 4, &n);
    ReadProcessMemory(process, (void *)(slots + c.Edi), slot, sizeof slot, &n);
    ReadProcessMemory(process, (void *)c.Ebp, sound, sizeof sound, &n);
    sprintf(text, "slot %lu: %s%s, length %lu, position %lu, flag before %d", c.Edi / 0x50,
            slot[0x1A] ? "streamed" : "in memory", sound[0x20] & 1 ? ", loops" : "",
            slot[0x1A] ? *(DWORD *)(slot + 0x44) : 0, slot[0x1A] ? *(DWORD *)(slot + 0x40) : 0,
            slot[0x19]);
    line(text);
    poke(0x8B);
    c.Eip = STARTED;
    c.EFlags |= 0x100;
    SetThreadContext(thread, &c);
    step = 1;
}

static void run(DWORD limit)
{
    STARTUPINFO si;
    PROCESS_INFORMATION pi;
    DEBUG_EVENT e;
    DWORD id;
    char text[200];
    int first = 1, over = 0;
    start = GetTickCount();
    step = 0;
    memset(&si, 0, sizeof si);
    si.cb = sizeof si;
    if (!CreateProcess("D:\\HUGO.EXE", "D:\\HUGO.EXE", 0, 0, FALSE, DEBUG_ONLY_THIS_PROCESS, 0, "D:\\", &si, &pi)) {
        fprintf(out, "CreateProcess failed, error %lu\n", GetLastError());
        return;
    }
    CreateThread(0, 0, keys, 0, 0, &id);
    while (!over && GetTickCount() - start < limit) {
        DWORD how = DBG_CONTINUE;
        if (!WaitForDebugEvent(&e, 500))
            continue;
        switch (e.dwDebugEventCode) {
        case CREATE_PROCESS_DEBUG_EVENT:
            line("process started");
            process = e.u.CreateProcessInfo.hProcess;
            thread = e.u.CreateProcessInfo.hThread;
            break;
        case LOAD_DLL_DEBUG_EVENT:
            if ((DWORD)e.u.LoadDll.lpBaseOfDll >> 28 == 3) {
                sprintf(text, "DLL at %08lX", (DWORD)e.u.LoadDll.lpBaseOfDll);
                line(text);
            }
            if ((DWORD)e.u.LoadDll.lpBaseOfDll == 0x34600000) {
                poke(0xCC);
                if (fix)
                    patch();
            }
            break;
        case EXCEPTION_DEBUG_EVENT: {
            EXCEPTION_RECORD *r = &e.u.Exception.ExceptionRecord;
            if (r->ExceptionCode == EXCEPTION_BREAKPOINT && first) {
                first = 0;
                break;
            }
            if (r->ExceptionCode == EXCEPTION_BREAKPOINT && (DWORD)r->ExceptionAddress == STARTED) {
                started();
                break;
            }
            if (r->ExceptionCode == EXCEPTION_SINGLE_STEP && step) {
                step = 0;
                poke(0xCC);
                break;
            }
            how = DBG_EXCEPTION_NOT_HANDLED;
            if (r->NumberParameters >= 2)
                sprintf(text, "%s chance exception %08lX at %08lX, %s %08lX",
                        e.u.Exception.dwFirstChance ? "first" : "second", r->ExceptionCode,
                        (DWORD)r->ExceptionAddress, r->ExceptionInformation[0] ? "wrote" : "read",
                        r->ExceptionInformation[1]);
            else
                sprintf(text, "%s chance exception %08lX at %08lX",
                        e.u.Exception.dwFirstChance ? "first" : "second", r->ExceptionCode,
                        (DWORD)r->ExceptionAddress);
            line(text);
            if (!e.u.Exception.dwFirstChance)
                over = 1;
            break;
        }
        case EXIT_PROCESS_DEBUG_EVENT:
            sprintf(text, "process ended with %08lX", e.u.ExitProcess.dwExitCode);
            line(text);
            over = 1;
            break;
        }
        ContinueDebugEvent(e.dwProcessId, e.dwThreadId, how);
    }
    GetWindowText(GetForegroundWindow(), text, 60);
    line(text);
    line(over ? "stopped" : "still running");
    TerminateProcess(pi.hProcess, 0);
    Sleep(5000);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    int seconds = 660, runs = 1, i;
    sscanf(cmd, "%d %d %d", &seconds, &runs, &fix);
    out = fopen("C:\\HUGOSTRM.LOG", "w");
    /* Windows 98's Welcome window would take the game's place. */
    for (i = 0; i < 60; ++i) {
        HWND w = FindWindow(0, "Welcome to Windows 98");
        if (w)
            PostMessage(w, WM_CLOSE, 0, 0);
        Sleep(1000);
    }
    for (i = 1; i <= runs; ++i) {
        fprintf(out, "run %d\n", i);
        run(seconds * 1000);
    }
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
