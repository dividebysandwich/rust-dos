/* Agile Warrior F-111X 1.0.1's frame limiter (AW.BIN, 00416403) on Windows
   98 SE: the program is started under this one as its debugger, and its main
   thread runs the limiter's own code twice in a row at the first breakpoint,
   before the game itself runs. The limiter reads timeGetTime, and the second
   run finds the time that the first one kept, as after a frame that takes no
   time. Then the same with the bytes of the game fix f111x-frame-time.
   Needs the game's AW.BIN in this program's folder. */
#include <windows.h>
#include <stdio.h>

#define LIMITER 0x416403
#define KEPT 0x4bbd9c
#define RATE 0x52af78
#define MOST 0x52af8c

static const unsigned char shipped[] = {0x8b, 0xc8, 0x8b, 0xf8, 0xa1, 0x9c, 0xbd, 0x4b, 0x00, 0x2b, 0xd2, 0x2b, 0xc8},
                           fixed[] = {0x8b, 0xf8, 0x91, 0x2b, 0x0d, 0x9c, 0xbd, 0x4b, 0x00, 0x74, 0xf3, 0x2b, 0xd2};
static FILE *out;
static void line(const char *text, DWORD a, DWORD b, DWORD c) {
  fprintf(out, text, a, b, c);
  fputc('\n', out);
  fflush(out);
}
static DWORD get(HANDLE p, DWORD at) {
  DWORD v = 0xdeadbeef, n;
  ReadProcessMemory(p, (void *)at, &v, 4, &n);
  return v;
}
static void set(HANDLE p, DWORD at, const void *v, DWORD size) {
  DWORD n = 0;
  if (!WriteProcessMemory(p, (void *)at, v, size, &n) || n != size) line("write at %08lx fails, %lu", at, GetLastError(), 0);
}
/* One start of the program. `fix`: with the fix's bytes. `most`: the
   limiter's most frames a second, 30 as the game sets it. */
static void run(const char *name, int fix, DWORD most) {
  STARTUPINFOA s;
  PROCESS_INFORMATION pi;
  DEBUG_EVENT e;
  CONTEXT c;
  HANDLE main_thread = NULL;
  DWORD stop = 0, start = 0, how;
  unsigned char code[sizeof shipped], int3 = 0xcc;
  int begun = 0;
  DWORD n;
  fprintf(out, "%s, at most %lu a second\n", name, most);
  memset(&s, 0, sizeof s);
  s.cb = sizeof s;
  if (!CreateProcessA("AW.BIN", NULL, NULL, NULL, FALSE, DEBUG_ONLY_THIS_PROCESS, NULL, NULL, &s, &pi)) {
    line(" CreateProcess fails, %lu", GetLastError(), 0, 0);
    return;
  }
  for (;;) {
    if (!WaitForDebugEvent(&e, 15000)) { line(" no event", 0, 0, 0); break; }
    how = DBG_CONTINUE;
    if (e.dwDebugEventCode == CREATE_PROCESS_DEBUG_EVENT) {
      main_thread = e.u.CreateProcessInfo.hThread;
      stop = (DWORD)e.u.CreateProcessInfo.lpStartAddress;
    } else if (e.dwDebugEventCode == EXIT_PROCESS_DEBUG_EVENT) {
      line(" it ended", 0, 0, 0);
      break;
    } else if (e.dwDebugEventCode == EXCEPTION_DEBUG_EVENT) {
      EXCEPTION_RECORD *x = &e.u.Exception.ExceptionRecord;
      c.ContextFlags = CONTEXT_FULL;
      if (!begun && x->ExceptionCode == EXCEPTION_BREAKPOINT) {
        /* EDI, ESI and the return of each run, the second's return being
           a breakpoint. */
        DWORD stack[6] = {0, 0, LIMITER, 0, 0, 0}, last = timeGetTime() - 1000;
        begun = 1;
        stack[5] = stop;
        ReadProcessMemory(pi.hProcess, (void *)0x41640b, code, sizeof code, &n);
        line(" the code is there: %lu", !memcmp(code, shipped, sizeof code), 0, 0);
        if (fix) set(pi.hProcess, 0x41640b, fixed, sizeof fixed);
        set(pi.hProcess, KEPT, &last, 4);
        set(pi.hProcess, MOST, &most, 4);
        set(pi.hProcess, stop, &int3, 1);
        FlushInstructionCache(pi.hProcess, NULL, 0);
        GetThreadContext(main_thread, &c);
        c.Esp = (c.Esp & ~3) - 0x100;
        set(pi.hProcess, c.Esp, stack, sizeof stack);
        c.Eip = LIMITER;
        SetThreadContext(main_thread, &c);
        start = timeGetTime();
      } else if (begun) {
        GetThreadContext(main_thread, &c);
        line(" exception %08lx at %08lx, ecx=%lu", x->ExceptionCode, (DWORD)x->ExceptionAddress, c.Ecx);
        line(" the clock less the kept time %lu, rate=%lu, took under 200 ms: %lu", c.Edi - get(pi.hProcess, KEPT),
             get(pi.hProcess, RATE), timeGetTime() - start < 200);
        /* The thread ends its process itself. */
        {
          DWORD stack[2] = {0, 0};
          c.Esp = (c.Esp & ~3) - 0x200;
          set(pi.hProcess, c.Esp, stack, sizeof stack);
          c.Eip = (DWORD)GetProcAddress(GetModuleHandleA("kernel32"), "ExitProcess");
          SetThreadContext(main_thread, &c);
        }
      } else
        how = DBG_EXCEPTION_NOT_HANDLED;
    }
    ContinueDebugEvent(e.dwProcessId, e.dwThreadId, how);
  }
  ContinueDebugEvent(e.dwProcessId, e.dwThreadId, DBG_CONTINUE);
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR l, int d) {
  (void)a; (void)b; (void)l; (void)d;
  out = fopen("C:\\LIMITER.TXT", "w");
  run("as shipped", 0, 30);
  run("as shipped again", 0, 30);
  run("with the fix", 1, 30);
  run("with the fix", 1, 1000);
  line("done", 0, 0, 0);
  fclose(out);
  ExitProcess(0);
}
