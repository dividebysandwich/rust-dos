/* What LoadModule with a parameter block, WinExec and INT 21h AH=4Bh give
   for the name of a library that is loaded, and for the path of another
   file with that name. Writes C:\LOADLIB.TXT. Started with an argument,
   it only leaves C:\LM\STARTED.TXT. */
#include <windows.h>
#include <stdarg.h>
#include <dos.h>
#include <string.h>

static HFILE file;
static char block[2] = {0, 13};

static void line(char *fmt, ...) {
  static char text[500];
  va_list ap;
  va_start(ap, fmt);
  wvsprintf(text, fmt, (LPSTR)ap);
  va_end(ap);
  lstrcat(text, "\r\n");
  _lwrite(file, text, lstrlen(text));
  _lclose(file);
  file = _lopen("C:\\LOADLIB.TXT", OF_WRITE);
  _llseek(file, 0, 2);
}
static void copy(char *from, char *to) {
  static char buffer[8192];
  HFILE a = _lopen(from, OF_READ | OF_SHARE_DENY_NONE), b = _lcreat(to, 0);
  int n;
  if (a == HFILE_ERROR || b == HFILE_ERROR) line("copy of %s to %s failed", (LPSTR)from, (LPSTR)to);
  while ((n = _lread(a, buffer, sizeof buffer)) > 0) _lwrite(b, buffer, n);
  _lclose(a);
  _lclose(b);
}
static void folder(char *path) {
  union REGS r;
  struct SREGS s;
  segread(&s);
  r.h.ah = 0x39;
  r.x.dx = OFFSETOF(path);
  s.ds = SELECTOROF(path);
  intdosx(&r, &r, &s);
}
static void wait(DWORD ms) {
  DWORD end = GetTickCount() + ms;
  MSG m;
  while (GetTickCount() < end) {
    if (PeekMessage(&m, 0, 0, 0, PM_REMOVE)) DispatchMessage(&m);
    Yield();
  }
}
static WORD exec(char *name) {
  static struct { WORD env; char FAR *cmd; void FAR *fcb1, *fcb2; } p;
  union REGS r;
  struct SREGS s;
  segread(&s);
  p.env = 0;
  p.cmd = block;
  p.fcb1 = p.fcb2 = block;
  r.x.ax = 0x4B00;
  r.x.dx = OFFSETOF(name);
  s.ds = SELECTOROF(name);
  r.x.bx = OFFSETOF((void FAR *)&p);
  s.es = SELECTOROF((void FAR *)&p);
  intdosx(&r, &r, &s);
  return r.x.ax;
}
/* `name` with each call; `module` is the loaded library's name. */
static void test(char *name, char *module, int calls) {
  static char *what[3] = {"LoadModule", "WinExec", "AH=4Bh"};
  int i;
  for (i = 0; i < calls; i++) {
    struct { WORD env; LPSTR cmd; LPVOID show; LPVOID reserved; } p;
    static WORD shown[2] = {2, SW_SHOWNOACTIVATE};
    static char command[100];
    char kind[60], file_name[80];
    HMODULE m = GetModuleHandle(module);
    int uses = m ? GetModuleUsage(m) : 0, tasks = GetNumTasks(), started;
    OFSTRUCT of;
    WORD h, data = 0;
    DWORD at;
    FARPROC f = m ? GetProcAddress(m, "LMDATA") : 0;
    if (f) data = ((WORD(FAR PASCAL *)(void))f)();
    OpenFile("C:\\LM\\STARTED.TXT", &of, OF_DELETE);
    if (i == 0) {
      p.env = 0; p.cmd = "\4MARK"; p.show = shown; p.reserved = 0;
      h = (WORD)LoadModule(name, &p);
    } else if (i == 1) {
      wsprintf(command, "%s MARK", (LPSTR)name);
      h = WinExec(command, SW_SHOWNOACTIVATE);
    } else {
      h = exec(name);
    }
    wait(1500);
    started = OpenFile("C:\\LM\\STARTED.TXT", &of, OF_EXIST) != HFILE_ERROR;
    kind[0] = 0;
    if (h > 32) {
      at = (DWORD)GlobalLock((HGLOBAL)h);
      if (h == (WORD)m) lstrcat(kind, " the module's handle,");
      if (data && HIWORD(at) == data) lstrcat(kind, " its data segment,");
      if (at) GlobalUnlock((HGLOBAL)h);
      file_name[0] = 0;
      GetModuleFileName((HINSTANCE)h, file_name, sizeof file_name);
      line("%s %s: a handle,%s usage of %s grew by %d, %d more tasks, %s; its usage %d, file %s",
           (LPSTR)what[i], (LPSTR)name, (LPSTR)kind, (LPSTR)module,
           m ? GetModuleUsage(m) - uses : 0, GetNumTasks() - tasks,
           (LPSTR)(started ? "started" : "not started"), GetModuleUsage((HMODULE)h),
           (LPSTR)file_name);
      if (m && GetModuleUsage(m) != uses) {
        FreeLibrary((HINSTANCE)h);
        line("  after FreeLibrary the usage is %d more", GetModuleUsage(m) - uses);
      }
    } else {
      line("%s %s: error %u, usage grew by %d, %d more tasks, %s", (LPSTR)what[i], (LPSTR)name, h,
           m ? GetModuleUsage(m) - uses : 0, GetNumTasks() - tasks,
           (LPSTR)(started ? "started" : "not started"));
    }
  }
}
/* What LoadLibrary gives for a library, whether LoadModule gives the same
   with no parameter block and with one, and the segment's limit. */
/* The whole limit: a 16-bit LSL gives its low half alone, 021Fh of Windows
   98 SE's GDI segment's 1021Fh. */
static DWORD limit(WORD);
#pragma aux limit = ".386p" "movzx edx,dx" "xor eax,eax" "lsl eax,edx" "jz ok" "xor eax,eax" "ok:" "mov edx,eax" "shr edx,16" parm[dx] value[dx ax];
static void instance(char *name) {
  struct { WORD env; LPSTR cmd; LPVOID show; LPVOID reserved; } p;
  static WORD shown[2] = {2, SW_SHOWNOACTIVATE};
  HMODULE m = GetModuleHandle(name);
  int uses = m ? GetModuleUsage(m) : 0;
  HINSTANCE h = LoadLibrary(name), none, block;
  WORD at;
  if (h <= (HINSTANCE)32) {
    line("%s: LoadLibrary gives error %u", (LPSTR)name, h);
    return;
  }
  none = LoadModule(name, (LPVOID)-1L);
  p.env = 0; p.cmd = "\0"; p.show = shown; p.reserved = 0;
  block = LoadModule(name, &p);
  m = GetModuleHandle(name);
  at = HIWORD((DWORD)GlobalLock((HGLOBAL)h));
  line("%s, %s: LoadLibrary gives %s, limit %05lX, LoadModule %s and with a block %s",
       (LPSTR)name, (LPSTR)(uses ? "in use" : "not in use"),
       (LPSTR)(h == (HINSTANCE)m ? "the module's handle" : "a segment"), limit(at),
       (LPSTR)(none == h ? "the same" : "another"), (LPSTR)(block == h ? "the same" : "another"));
  if (none > (HINSTANCE)32) FreeLibrary(none);
  if (block > (HINSTANCE)32) FreeLibrary(block);
  FreeLibrary(h);
}
int PASCAL WinMain(HINSTANCE app, HINSTANCE before, LPSTR cmd, int show) {
  static char self[100];
  static char *names[] = {"KERNEL", "USER", "GDI", "KEYBOARD", "SOUND", "SYSTEM", "WIN87EM.DLL",
                          "TOOLHELP.DLL", "SHELL.DLL", "COMMDLG.DLL", "MMSYSTEM.DLL",
                          "LZEXPAND.DLL", "VER.DLL", "DISPLAY", "DDEML.DLL", "COMPOBJ.DLL",
                          "STORAGE.DLL", "OLE2.DLL", "OLE2NLS.DLL", "OLE2DISP.DLL", "TYPELIB.DLL",
                          "AVIFILE.DLL", "MSVIDEO.DLL", "DISPDIB.DLL", "SETUPX.DLL",
                          "WING.DLL", "WIN32S16.DLL", "MOUSE", "COMM", "CTL3D.DLL", "OLECLI.DLL",
                          "OLESVR.DLL", "WINASPI.DLL"};
  static BYTE com[] = {0xB4, 0x3C, 0x31, 0xC9, 0xBA, 0x0E, 0x01, 0xCD, 0x21, 0xB8, 0x00, 0x4C, 0xCD, 0x21};
  WORD v = (WORD)GetVersion();
  int i;
  BYTE exe[32];
  static BYTE pif[0x171];
  HINSTANCE lib;
  HFILE f;
  while (*cmd == ' ') cmd++;
  if (*cmd) {
    f = _lcreat("C:\\LM\\STARTED.TXT", 0);
    _lclose(f);
    return 0;
  }
  wait(5000);
  SetErrorMode(SEM_NOOPENFILEERRORBOX | SEM_FAILCRITICALERRORS);
  file = _lcreat("C:\\LOADLIB.TXT", 0);
  line("Windows %d.%d", LOBYTE(v), HIBYTE(v));
  GetModuleFileName(app, self, sizeof self);
  folder("C:\\LM");
  folder("C:\\LM\\N");
  folder("C:\\LM\\D");
  folder("C:\\LM\\P");
  copy("C:\\LMDLL.DLL", "C:\\LM\\LMDLL.DLL");
  copy(self, "C:\\LM\\N\\LMDLL.EXE");
  copy(self, "C:\\LM\\N\\SOUND.EXE");
  copy(self, "C:\\LM\\N\\GDI.EXE");
  copy(self, "C:\\LM\\N\\MARKER.EXE");
  f = _lcreat("C:\\LM\\D\\SOUND.COM", 0);
  _lwrite(f, com, sizeof com);
  _lwrite(f, "C:\\LM\\STARTED.TXT", 18);
  _lclose(f);
  /* The same code as an EXE file, its segments 16 bytes before it. */
  _fmemset(exe, 0, sizeof exe);
  exe[0] = 'M'; exe[1] = 'Z'; exe[2] = 64; exe[4] = 1; exe[8] = 2; exe[10] = 16; exe[12] = exe[13] = 0xFF;
  exe[14] = 0xF0; exe[15] = 0xFF; exe[17] = 2; exe[21] = 1; exe[22] = 0xF0; exe[23] = 0xFF; exe[24] = 28;
  f = _lcreat("C:\\LM\\D\\SOUND.EXE", 0);
  _lwrite(f, exe, sizeof exe);
  _lwrite(f, com, sizeof com);
  _lwrite(f, "C:\\LM\\STARTED.TXT", 18);
  _lclose(f);
  copy("C:\\LM\\D\\SOUND.EXE", "C:\\LM\\D\\OTHER.EXE");
  f = _lcreat("C:\\LM\\D\\SOUND.BAT", 0);
  _lwrite(f, "echo x>C:\\LM\\STARTED.TXT\r\n", 26);
  _lclose(f);
  /* A PIF of the first format that starts SOUND.COM. */
  _fmemset(pif, 0, sizeof pif);
  pif[0] = 0x00; pif[1] = 0x78;
  _fmemset(pif + 2, ' ', 30);
  pif[2] = 'S';
  pif[0x20] = 0x80; pif[0x21] = 0x02; pif[0x22] = 0x80;
  lstrcpy((LPSTR)pif + 0x24, "C:\\LM\\D\\SOUND.COM");
  pif[0x63] = 0x10;
  lstrcpy((LPSTR)pif + 0x65, "C:\\LM\\D");
  f = _lcreat("C:\\LM\\D\\SOUND.PIF", 0);
  _lwrite(f, pif, sizeof pif);
  _lclose(f);
  lib = LoadLibrary("C:\\LM\\LMDLL.DLL");
  line("LMDLL loaded: %s", (LPSTR)(lib > (HINSTANCE)32 ? "yes" : "no"));
  line("== a program with a name of its own");
  test("C:\\LM\\N\\MARKER.EXE", "LMDLL", 2);
  line("== the names");
  test("GDI", "GDI", 3);
  test("GDI.EXE", "GDI", 3);
  test("USER", "USER", 3);
  test("KERNEL", "KERNEL", 3);
  test("SOUND", "SOUND", 3);
  test("LMDLL", "LMDLL", 3);
  test("LMDLL.DLL", "LMDLL", 3);
  test("LMDLL.EXE", "LMDLL", 3);
  line("== a library LMFILE.DLL, whose module is named LMMOD");
  copy("C:\\LMFILE.DLL", "C:\\LM\\LMFILE.DLL");
  lib = LoadLibrary("C:\\LM\\LMFILE.DLL");
  line("LMFILE.DLL loaded: %s", (LPSTR)(lib > (HINSTANCE)32 ? "yes" : "no"));
  test("LMFILE", "LMMOD", 2);
  test("LMFILE.DLL", "LMMOD", 2);
  test("LMFILE.EXE", "LMMOD", 2);
  test("LMMOD", "LMMOD", 2);
  test("LMMOD.DLL", "LMMOD", 2);
  test("LMMOD.EXE", "LMMOD", 2);
  test("C:\\LM\\D\\LMFILE.DLL", "LMMOD", 2);
  test("C:\\LM\\D\\LMFILE.EXE", "LMMOD", 2);
  test("C:\\LM\\D\\LMMOD.DLL", "LMMOD", 2);
  line("== the library's own path");
  test("C:\\LM\\LMDLL.DLL", "LMDLL", 3);
  test("C:\\WINDOWS\\SYSTEM\\USER.EXE", "USER", 3);
  line("== a file that isn't there");
  test("C:\\LM\\D\\LMDLL.DLL", "LMDLL", 3);
  test("C:\\LM\\D\\LMDLL.EXE", "LMDLL", 3);
  test("C:\\LM\\D\\GDI.EXE", "GDI", 3);
  test("C:\\LM\\D\\SYSTEM.EXE", "SYSTEM", 3);
  line("== another 16-bit program");
  test("C:\\LM\\N\\LMDLL.EXE", "LMDLL", 3);
  test("C:\\LM\\N\\SOUND.EXE", "SOUND", 3);
  test("C:\\LM\\N\\GDI.EXE", "GDI", 3);
  copy("C:\\LMPE.EXE", "C:\\LM\\P\\SOUND.EXE");
  copy("C:\\LMPE.EXE", "C:\\LM\\P\\LMDLL.EXE");
  line("== a Win32 program");
  test("C:\\LM\\P\\SOUND.EXE", "SOUND", 3);
  test("C:\\LM\\P\\LMDLL.EXE", "LMDLL", 3);
  line("== the instances of the system's libraries");
  for (i = 0; i < sizeof names / sizeof names[0]; i++) instance(names[i]);
  line("== a DOS program");
  test("C:\\LM\\D\\OTHER.EXE", "SOUND", 2);
  test("C:\\LM\\D\\SOUND.EXE", "SOUND", 3);
  test("C:\\LM\\D\\SOUND.COM", "SOUND", 3);
  test("C:\\LM\\D\\SOUND.PIF", "SOUND", 3);
  test("C:\\LM\\D\\SOUND.BAT", "SOUND", 3);
  line("== a DOS program that isn't there");
  test("C:\\LM\\N\\SOUND.COM", "SOUND", 3);
  test("C:\\LM\\N\\SOUND.BAT", "SOUND", 3);
  test("C:\\LM\\N\\SOUND.PIF", "SOUND", 3);
  line("done");
  _lclose(file);
  return 0;
}
