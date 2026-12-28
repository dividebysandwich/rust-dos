#include <windows.h>
/* The application object: idle messages, the message filter, the main
   window, the wait cursor. See README.md. */
static HMODULE mfc, app;
static HANDLE file;
static DWORD object[256], methods[41];

static void note(char *format, ...) {
  char text[400];
  DWORD n;
  va_list ap;
  va_start(ap, format);
  wvsprintfA(text, format, ap);
  va_end(ap);
  lstrcatA(text, "\r\n");
  WriteFile(file, text, lstrlenA(text), &n, NULL);
  FlushFileBuffers(file);
}
static DWORD fn(WORD n) {
  DWORD p = (DWORD)GetProcAddress(mfc, MAKEINTRESOURCEA(n));
  if (!p) {
    note("no ordinal %d", n);
    ExitProcess(3);
  }
  return p;
}
/* Calls a thiscall method with last error 4242 and checks that it pops
   its arguments. */
static DWORD call(DWORD target, void *self, int argc, DWORD a, DWORD b,
                  DWORD c, DWORD d) {
  DWORD v[4], before, after, result;
  v[0] = a; v[1] = b; v[2] = c; v[3] = d;
  SetLastError(4242);
  __asm {
    mov before, esp
    mov ecx, argc
  next:
    test ecx, ecx
    jz go
    dec ecx
    push dword ptr v[ecx * 4]
    jmp next
  go:
    mov ecx, self
    call target
    mov result, eax
    mov after, esp
    mov esp, before
  }
  if (before != after) note("unbalanced call");
  return result;
}
#define p(x) ((DWORD)(x))
/* The result is stored before the error is read, as C may evaluate a
   call's arguments in either order. */
static void result(char *name, DWORD value) {
  DWORD last = GetLastError();
  note("%s=%d last=%d", name, value, last);
}

static void clear(void *data, int size) {
  volatile char *at = data;
  while (size--) *at++ = 0;
}
static DWORD window[64], windowvt[64];
static HWND top, control;
static WNDPROC former;
static int quiet = 1;
#define COUNT(a) (sizeof(a) / sizeof(a)[0])
static LRESULT CALLBACK control_proc(HWND h, UINT msg, WPARAM w, LPARAM l) {
  if (!quiet && msg != WM_GETDLGCODE) note("    control gets %x", msg);
  return CallWindowProcA(former, h, msg, w, l);
}
/* Where the virtual methods are. */
static void slots(void) {
  static WORD names[] = {5289, 5307, 4698, 4079, 2725, 5302, 5300,
                         3346, 2396, 5199, 1089, 3922, 5731, 2512,
                         2554, 4486, 6375};
  int i, k;
  note("== slots");
  for (i = 0; i < COUNT(names); i++)
    for (k = 0; k < 41; k++)
      if (methods[k] == fn(names[i])) note("%d is slot %d", names[i], k);
}
/* The fields of the application that a call changed. */
static DWORD before[49];
static void snapshot(void) {
  int i;
  for (i = 0; i < 49; i++) before[i] = object[i];
}
static void changes(void) {
  int i;
  for (i = 0; i < 49; i++)
    if (before[i] != object[i])
      note("  field %d: %x -> %x", i, before[i] > 0xffff ? 0xffff : before[i],
           object[i] > 0xffff ? 0xffff : object[i]);
}
static void fields(void) {
  int i;
  note("== fields");
  for (i = 1; i < 49; i++)
    if (object[i])
      note("field %d=%x", i, object[i] > 0xffff ? 0xffff : object[i]);
  for (i = 31; i < 38; i++)
    if (object[i] > 0xffff && !IsBadStringPtrA((char *)object[i], 260))
      note("string %d=%s", i, (char *)object[i]);
}
static void idle(void) {
  static struct {
    UINT msg;
    int x, y;
    WPARAM w;
  } list[] = {{WM_MOUSEMOVE, 5, 5, 0},   {WM_MOUSEMOVE, 5, 5, 0},
              {WM_MOUSEMOVE, 6, 5, 0},   {WM_NCMOUSEMOVE, 6, 5, 0},
              {WM_NCMOUSEMOVE, 6, 5, 0}, {WM_MOUSEMOVE, 6, 5, 0},
              {WM_PAINT, 0, 0, 0},       {0x118, 0, 0, 0},
              {WM_TIMER, 0, 0, 1},       {WM_KEYDOWN, 0, 0, 65},
              {WM_USER, 0, 0, 0},        {WM_NULL, 0, 0, 0}};
  int i;
  note("== idle messages");
  for (i = 0; i < COUNT(list); i++) {
    MSG m;
    clear(&m, sizeof m);
    m.hwnd = top;
    m.message = list[i].msg;
    m.wParam = list[i].w;
    m.pt.x = list[i].x;
    m.pt.y = list[i].y;
    note("%x at %d,%d", list[i].msg, list[i].x, list[i].y);
    snapshot();
    result("IsIdleMessage", call(fn(4079), object, 1, p(&m), 0, 0, 0));
    changes();
  }
}
static LRESULT CALLBACK command_proc(HWND h, UINT msg, WPARAM w, LPARAM l) {
  if (msg == WM_COMMAND) note("    top gets command %x %x", w, l);
  return DefWindowProcA(h, msg, w, l);
}
static int translate;
static DWORD framevt[47], frame;
static DWORD __fastcall yes(DWORD *self) { return 1; }
static BOOL __fastcall Translate(DWORD *self, DWORD unused, MSG *m) {
  note("    PreTranslateMessage %x", m->message);
  return translate;
}
/* Which messages the stock filter takes, with a main window (1), an
   active one (2), or both. */
static void taken(void) {
  static UINT msgs[] = {WM_KEYDOWN, WM_KEYDOWN, WM_KEYUP, WM_CHAR,
                        WM_SYSKEYDOWN, WM_MOUSEMOVE};
  static int codes[] = {0, 2, 1, 0x8001};
  DWORD old = object[8], active = object[9];
  LONG proc = SetWindowLongA(top, GWL_WNDPROC, (LONG)command_proc);
  int i, k, n;
  MSG m;
  methods[24] = p(Translate);
  for (n = 0; n < 4; n++)
    for (i = 0; i < COUNT(codes); i++) {
      object[8] = n & 1 ? p(window) : 0;
      object[9] = n & 2 ? p(window) : 0;
      translate = i & 1;
      note("windows %d code %x", n, codes[i]);
      for (k = 0; k < COUNT(msgs); k++) {
        clear(&m, sizeof m);
        m.hwnd = control;
        m.message = msgs[k];
        m.wParam = k == 1 ? 'A' : VK_F1;
        result("filter", call(fn(5300), object, 2, codes[i], p(&m), 0, 0));
      }
      /* A repeated F1. */
      m.message = WM_KEYDOWN;
      m.lParam = 0x40000000;
      result("repeat", call(fn(5300), object, 2, codes[i], p(&m), 0, 0));
    }
  translate = 1;
  result("translated", call(fn(5300), object, 2, 0, p(&m), 0, 0));
  /* The main window is a frame. */
  for (i = 0; i < 47; i++) framevt[i] = ((DWORD *)window[0])[i];
  framevt[46] = p(yes);
  frame = window[0];
  window[0] = p(framevt);
  object[9] = 0;
  m.lParam = 0;
  m.wParam = VK_F1;
  result("frame's dialog", call(fn(5300), object, 2, 0, p(&m), 0, 0));
  result("frame's menu", call(fn(5300), object, 2, 2, p(&m), 0, 0));
  window[0] = frame;
  object[9] = p(window);
  EnableWindow(top, FALSE);
  m.lParam = 0;
  m.wParam = 'A';
  result("disabled", call(fn(5300), object, 2, 0, p(&m), 0, 0));
  EnableWindow(top, TRUE);
  SetWindowLongA(top, GWL_WNDPROC, proc);
  methods[24] = fn(5289);
  object[8] = old;
  object[9] = active;
}
static BOOL __fastcall Filter(DWORD *self, DWORD unused, int code, MSG *m) {
  BOOL r = call(fn(5300), self, 2, code, p(m), 0, 0);
  note("    filter code=%d msg=%x stock=%d", code, m ? m->message : 0, r);
  return r;
}
static void filters(void) {
  static int codes[] = {-1, 0, 1, 2, 5, 6, 8, 0x1000, 0x8001};
  static UINT msgs[] = {WM_KEYDOWN, WM_SYSKEYDOWN, WM_CHAR,      WM_MOUSEMOVE,
                        WM_LBUTTONDOWN, WM_PAINT,  WM_USER + 7,  WM_NCMOUSEMOVE,
                        WM_TIMER,   0x36a,         WM_LBUTTONUP, WM_NULL};
  int i, k, pass;
  MSG m;
  note("== filter");
  for (i = 0; i < COUNT(codes); i++) {
    DWORD taken = 0;
    for (k = 0; k < COUNT(msgs); k++) {
      clear(&m, sizeof m);
      m.hwnd = control;
      m.message = msgs[k];
      m.wParam = msgs[k] == WM_KEYDOWN ? VK_F1 : 0;
      if (call(fn(5300), object, 2, codes[i], p(&m), 0, 0)) taken |= 1 << k;
    }
    note("code %x takes %x", codes[i], taken);
  }
  result("null message", call(fn(5300), object, 2, 0, 0, 0, 0));
  /* The hook of the running application, with the stock method and with
     an override. */
  for (pass = 0; pass < 2; pass++) {
    if (pass) methods[30] = p(Filter);
    note("pass %d", pass);
    for (k = 0; k < COUNT(msgs); k++) {
      BOOL r;
      clear(&m, sizeof m);
      m.hwnd = control;
      m.message = msgs[k];
      note("  message %x", msgs[k]);
      quiet = 0;
      r = IsDialogMessageA(top, &m);
      quiet = 1;
      note("  IsDialogMessage=%d", r);
      note("  CallMsgFilter=%d", CallMsgFilterA(&m, 5) != 0);
    }
  }
  methods[30] = fn(5300);
  taken();
}
static void main_window(void) {
  DWORD old = object[8], active = object[9];
  int i;
  note("== main window");
  note("same=%d fields %d %d %d", old == 0, active, object[10], object[11] != 0);
  for (i = 0; i < 4; i++) {
    DWORD r;
    object[8] = i & 1 ? p(window) : 0;
    object[9] = i & 2 ? p(window) + 4 : 0;
    r = call(fn(3346), object, 0, 0, 0, 0, 0);
    note("main=%d active=%d: %d", i & 1, i >> 1,
         r == p(window) ? 1 : r == p(window) + 4 ? 2 : r ? 3 : 0);
  }
  object[9] = 0;
  object[8] = p(window);
  object[8] = old;
  object[9] = active;
}
static void *__fastcall Destroy(DWORD *self, DWORD unused, UINT flags) {
  note("  deleted flags=%d", flags);
  return self;
}
static void deletes(void) {
  static DWORD thread[64], vt[64];
  int i, k;
  note("== delete");
  call(fn(561), thread, 1, 0, 0, 0, 0);
  for (i = 0; i < 41; i++) vt[i] = ((DWORD *)thread[0])[i];
  vt[1] = p(Destroy);
  thread[0] = p(vt);
  for (k = 10; k < 14; k++) note("field %d=%d", k, k == 12 ? thread[k] != 0 : thread[k]);
  for (i = 0; i < 2; i++) {
    thread[10] = i;
    note("auto delete=%d", i);
    result("Delete", call(fn(2396), thread, 0, 0, 0, 0, 0) & 0);
  }
}
static char *cursor(void) {
  HCURSOR c = GetCursor();
  if (c == LoadCursorA(NULL, IDC_WAIT)) return "wait";
  if (c == LoadCursorA(NULL, IDC_ARROW)) return "arrow";
  if (c == LoadCursorA(NULL, IDC_IBEAM)) return "beam";
  return c ? "other" : "none";
}
static void __fastcall WaitCursor(DWORD *self, DWORD unused, int code) {
  note("  DoWaitCursor %d", code);
  call(fn(2554), self, 1, code, 0, 0, 0);
}
static void waits(void) {
  static int steps[] = {0, -1, 1, 0, 1, 0, -1, -1, 1, -1, -1, 0, 1, -1};
  int i;
  note("== wait cursor");
  SetCursor(LoadCursorA(NULL, IDC_IBEAM));
  for (i = 0; i < COUNT(steps); i++) {
    snapshot();
    result("DoWaitCursor", call(fn(2554), object, 1, steps[i], 0, 0, 0) & 0);
    changes();
    note("  %d: %s", steps[i], cursor());
  }
  methods[38] = p(WaitCursor);
  for (i = 0; i < 2; i++) {
    result("Begin", call(fn(1669), window, 0, 0, 0, 0, 0) & 0);
    note("  %s", cursor());
  }
  for (i = 0; i < 3; i++) {
    result("End", call(fn(2652), window, 0, 0, 0, 0, 0) & 0);
    note("  %s", cursor());
  }
  methods[38] = fn(2554);
}
static LRESULT CALLBACK top_proc(HWND h, UINT msg, WPARAM w, LPARAM l) {
  if (msg == WM_CANCELMODE) note("    %s gets WM_CANCELMODE",
                                 h == top ? "top" : "child");
  return DefWindowProcA(h, msg, w, l);
}
/* HELP_QUIT opens no window. */
static void help(void) {
  static DWORD inner[64];
  DWORD old = object[8];
  int i;
  note("== help");
  SetWindowLongA(top, GWL_WNDPROC, (LONG)top_proc);
  SetWindowLongA(control, GWL_WNDPROC, (LONG)top_proc);
  call(fn(567), inner, 0, 0, 0, 0, 0);
  inner[8] = p(control);
  object[8] = p(window);
  methods[38] = p(WaitCursor);
  for (i = 0; i < 3; i++) {
    if (i == 1) SetCapture(control);
    note("capture=%d", GetCapture() == control);
    result("window's WinHelp",
           call(fn(6376), window, 2, 0, HELP_QUIT, 0, 0) & 0);
    if (i == 2) {
      result("child's WinHelp",
             call(fn(6376), inner, 2, 0, HELP_QUIT, 0, 0) & 0);
      result("application's WinHelp",
             call(fn(6375), object, 2, 0, HELP_QUIT, 0, 0) & 0);
    }
    note("capture=%d", GetCapture() == control);
    ReleaseCapture();
  }
  methods[38] = fn(2554);
  inner[8] = 0;
  /* A child with an object, and an owned window. */
  note("child with an object=%d", call(fn(6242), inner, 1, p(control), 0, 0, 0));
  call(fn(6376), window, 2, 0, HELP_QUIT, 0, 0);
  note("the child's own");
  call(fn(6376), inner, 2, 0, HELP_QUIT, 0, 0);
  call(fn(6320), inner, 0, 0, 0, 0, 0);
  object[8] = old;
}
static BOOL __fastcall report(DWORD *self, DWORD unused, UINT type, UINT id) {
  note("  ReportError type=%x id=%x", type, id);
  return 77;
}
static void documents(void) {
  static DWORD error[8], errorvt[8];
  static UINT msgs[] = {WM_CREATE, WM_PAINT, WM_COMMAND, WM_COMMAND, WM_USER};
  RECT rc;
  MSG m;
  int i;
  note("== documents");
  snapshot();
  result("AddToRecentFileList",
         call(fn(1089), object, 1, p("C:\\X.TXT"), 0, 0, 0) & 0);
  result("SaveAllModified", call(fn(5731), object, 0, 0, 0, 0, 0));
  result("OnDDECommand",
         call(fn(4486), object, 1, p("[open(\"x\")]"), 0, 0, 0));
  changes();
  note("== exceptions");
  call(fn(350), error, 0, 0, 0, 0, 0);
  for (i = 0; i < 8; i++) errorvt[i] = ((DWORD *)error[0])[i];
  note("slot 6 is ReportError=%d", errorvt[6] == fn(5651));
  errorvt[6] = p(report);
  error[0] = p(errorvt);
  ShowWindow(top, SW_SHOWNA);
  for (i = 0; i < 5; i++) {
    clear(&m, sizeof m);
    m.hwnd = top;
    m.message = msgs[i];
    m.lParam = i == 3 ? p(control) : 0;
    InvalidateRect(top, NULL, FALSE);
    result("ProcessWndProcException",
           call(fn(5302), object, 2, p(error), p(&m), 0, 0));
    note("  %x update=%d", msgs[i], GetUpdateRect(top, &rc, FALSE));
  }
  ShowWindow(top, SW_HIDE);
}
/* The message loop: each message that IsIdleMessage judges, and OnIdle. */
static int loops;
static BOOL __fastcall Idle(DWORD *self, DWORD unused, LONG count) {
  if (loops++ < 12) note("  OnIdle %d", count);
  return count < 1;
}
static BOOL __fastcall Judge(DWORD *self, DWORD unused, MSG *m) {
  BOOL r = call(fn(4079), self, 1, p(m), 0, 0, 0);
  note("  IsIdleMessage %x=%d", m->message, r);
  return r;
}
static LRESULT CALLBACK loop_proc(HWND h, UINT msg, WPARAM w, LPARAM l) {
  if (msg == 0x8000 + 1) PostMessageA(h, WM_PAINT, 0, 0);
  if (msg == 0x8000 + 2) PostMessageA(h, 0x118, 0, 0);
  if (msg == 0x8000 + 3) PostQuitMessage(7);
  if (msg == WM_TIMER)
    PostMessageA(h, 0x8000 + w, 0, 0), KillTimer(h, w);
  if (msg == WM_PAINT || msg == 0x118) return 0;
  return DefWindowProcA(h, msg, w, l);
}
static DWORD *__fastcall Main(DWORD *self) {
  note("  GetMainWnd");
  return window;
}
static void loop(void) {
  int i;
  note("== message loop");
  SetWindowLongA(top, GWL_WNDPROC, (LONG)loop_proc);
  for (i = 1; i < 4; i++) SetTimer(top, i, i * 300, NULL);
  methods[26] = p(Idle);
  methods[27] = p(Judge);
}
static BOOL __fastcall init(DWORD *self) {
  DWORD old = object[8];
  top = CreateWindowA("STATIC", "Top", WS_POPUP, 0, 0, 200, 200, NULL, NULL,
                      app, NULL);
  control = CreateWindowA("BUTTON", "Child", WS_CHILD | WS_VISIBLE, 5, 5, 50,
                          20, top, (HMENU)507, app, NULL);
  former = (WNDPROC)SetWindowLongA(control, GWL_WNDPROC, (LONG)control_proc);
  call(fn(567), window, 0, 0, 0, 0, 0);
  call(fn(6242), window, 1, p(top), 0, 0, 0);
  fields();
  slots();
  idle();
  filters();
  main_window();
  waits();
  help();
  documents();
  note("== main window's override");
  methods[31] = p(Main);
  object[8] = p(window);
  call(fn(6375), object, 2, 0, HELP_QUIT, 0, 0);
  methods[31] = fn(3346);
  loop();
  return TRUE;
}
/* ExitInstance's result, by where the last message was put. */
static void exits(DWORD code) {
  MSG m;
  note("== exit code");
  note("AfxWinMain=%d m_msgCur %x %d", code, object[14], object[15]);
  object[15] = 42;
  note("ExitInstance=%d", call(fn(2725), object, 0, 0, 0, 0, 0));
  PostQuitMessage(9);
  while (GetMessageA(&m, NULL, 0, 0)) ;
  note("own message: %d", call(fn(2725), object, 0, 0, 0, 0, 0));
  PostQuitMessage(9);
  while (GetMessageA((MSG *)&object[13], NULL, 0, 0)) ;
  note("m_msgCur: %d", call(fn(2725), object, 0, 0, 0, 0, 0));
}
/* An object whose memory isn't clear, and an InitInstance that pumps no
   message and returns FALSE. */
static BOOL __fastcall none(DWORD *self) {
  note("InitInstance: m_msgCur %x %x", self[14], self[15]);
  return FALSE;
}
static void unclear(char *cmd) {
  static DWORD second[256], table[41];
  int i;
  note("== an object of unclear memory");
  for (i = 0; i < 256; i++) second[i] = 0x77;
  call(fn(561), second, 1, 0, 0, 0, 0);
  note("constructed: m_msgCur %x %x", second[14], second[15]);
  for (i = 0; i < 41; i++) table[i] = ((DWORD *)second[0])[i];
  table[22] = p(none);
  second[0] = p(table);
  note("AfxWinMain=%x",
       ((DWORD(WINAPI *)(HMODULE, DWORD, char *, DWORD))fn(1576))(app, 0, cmd,
                                                                  7));
}
void start(void) {
  DWORD i;
  char cmd[] = "prb", path[MAX_PATH];
  mfc = LoadLibraryA("MFC42.DLL");
  app = GetModuleHandleA(NULL);
  if (!mfc || !GetModuleFileNameA(mfc, path, MAX_PATH)) ExitProcess(1);
  file = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, 0, NULL, CREATE_NEW, 0, NULL);
  if (file == INVALID_HANDLE_VALUE) ExitProcess(2);
  note("%s", path);
  call(fn(561), object, 1, 0, 0, 0, 0);
  for (i = 0; i < 41; i++) methods[i] = ((DWORD *)object[0])[i];
  methods[22] = p(init);
  object[0] = p(methods);
  /* The startup code of a program clears m_bDLL. */
  *((BYTE *)call(fn(1168), 0, 0, 0, 0, 0, 0) + 20) = 0;
  exits(((DWORD(WINAPI *)(HMODULE, DWORD, char *, DWORD))fn(1576))(app, 0, cmd,
                                                                   7));
  /* The new application takes the place of the first. */
  deletes();
  unclear(cmd);
  note("WinHelp(HELP_CONTEXT)=%d", WinHelpA(top, "C:\\NONE.HLP", HELP_CONTEXT, 5));
  note("done");
  CloseHandle(file);
  ExitProcess(0);
}
