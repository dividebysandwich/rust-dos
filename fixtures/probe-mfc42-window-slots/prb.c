#include <windows.h>
/* The stock methods in the virtual slots of CWnd and CDialog. See
   README.md. */
static HMODULE mfc, app;
static HANDLE file;
static HWND top;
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

static DWORD window[64], windowvt[64], child[64], childvt[64], dlg[64],
    dlgvt[64], plain[64], plaindlg[64];
static DWORD before[64];
static int quiet, trace, refuse;
static HWND top_window, control, other;
#define COUNT(a) (sizeof(a) / sizeof(a)[0])
static DWORD old, no_entries[1][6];
/* TOOLINFO of comctl32 4.0. */
typedef struct {
  UINT cbSize, uFlags;
  HWND hwnd;
  UINT uId;
  RECT rect;
  HINSTANCE hinst;
  char *lpszText;
} TOOLINFOA_;

static DWORD made[64], madevt[64], late[64], latevt[64];
static DWORD inner[64], innervt[64];
static int nested, quits, rewrite, move, toggle, still, ends;
/* Ends the dialog twice, with EndDialog (2645) or EndModalLoop (2648), and
   shows DoModal's flags and result after each. */
static void end_twice(DWORD *self) {
  int first = ends == 2 ? 2648 : 2645, second = ends == 3 ? 2648 : 2645;
  int one = ends == 4 ? -1 : 7;
  note("  flags=%x", self[10]);
  call(fn(first), self, 1, one, 0, 0, 0);
  note("  after %d(%d): flags=%x result=%d", first, one, self[10], self[12]);
  call(fn(second), self, 1, 9, 0, 0, 0);
  note("  after %d(9): flags=%x result=%d", second, self[10], self[12]);
}
static HWND known[4];
static char *names[] = {"the active one", "the main one", "its child",
                        "the main one's popup"};
static DWORD ddx[64], ddxvt[64], *ddx_target;
static char *who(DWORD *o) {
  return o == window ? "window" : o == child ? "child" : o == dlg || o == late ? "dialog" : o == made ? "made" : o == inner ? "inner"
                                                                  : "other";
}
static void clear(void *data, int size) {
  volatile char *at = data;
  while (size--) *at++ = 0;
}
/* Whether a slot holds an exported method. Different methods with the same
   code have one address in the real DLL. */
static void slots(char *name, DWORD *obj, int dialog) {
  static WORD pairs[][2] = {
      {5, 4424},  {12, 3402}, {22, 5277}, {23, 2124}, {24, 2446}, {25, 5261},
      {26, 1727}, {27, 5065}, {28, 3749}, {30, 2055}, {31, 2648}, {32, 4441},
      {33, 4837}, {34, 3798}, {38, 5290}, {40, 6374}, {41, 5163}, {42, 2385},
      {43, 5241}, {44, 4407}, {45, 1776}, {46, 4078}};
  static WORD own[][2] = {{5, 4425},  {12, 3361}, {38, 5280},
                          {45, 1775}, {48, 2514}, {49, 4710},
                          {50, 4998}, {51, 4853}, {52, 4376},
                          {53, 5265}};
  DWORD *table = (DWORD *)obj[0];
  int i;
  for (i = 0; i < sizeof pairs / sizeof pairs[0]; i++)
    note("%s slot %d is %d=%d", name, pairs[i][0], pairs[i][1],
         table[pairs[i][0]] == fn(pairs[i][1]));
  for (i = 0; dialog && i < sizeof own / sizeof own[0]; i++)
    note("%s slot %d is %d=%d", name, own[i][0], own[i][1],
         table[own[i][0]] == fn(own[i][1]));
}
static void snapshot(DWORD *obj) {
  int i;
  for (i = 0; i < 40; i++) before[i] = obj[i];
}
static void changes(DWORD *obj) {
  int i;
  for (i = 0; i < 40; i++)
    if (before[i] != obj[i]) note("  field %d: %x -> %x", i, before[i], obj[i]);
}

/* Overrides that log and call the stock method. */
#define LOG0(name, slot, ord)                                    \
  static DWORD __fastcall name(DWORD *self) {                    \
    DWORD r;                                                     \
    if (!quiet) note("  %s " #name " hwnd=%d", who(self), self[8] != 0); \
    r = call(fn(ord), self, 0, 0, 0, 0, 0);                      \
    return r;                                                    \
  }
LOG0(PreSubclassWindow, 22, 5277)
LOG0(PostNcDestroy, 43, 5241)
LOG0(PreInitDialog, 53, 5265)
static DWORD __fastcall CheckAutoCenter(DWORD *self) {
  DWORD r = call(fn(self == dlg || self == late ? 1775 : 1776), self, 0, 0, 0, 0, 0);
  if (!quiet) note("  %s CheckAutoCenter=%d", who(self), r);
  return r;
}
static DWORD __fastcall ContinueModal(DWORD *self) {
  static int times;
  DWORD r = call(fn(2055), self, 0, 0, 0, 0, 0);
  if (times++ < 2) note("  %s ContinueModal=%d", who(self), r);
  return r;
}
static DWORD __fastcall EndModalLoop(DWORD *self, DWORD unused, int r) {
  note("  %s EndModalLoop %d", who(self), r);
  return call(fn(2648), self, 1, r, 0, 0, 0);
}
static DWORD __fastcall PreCreateWindow(DWORD *self, DWORD unused,
                                        CREATESTRUCTA *cs) {
  DWORD r = call(fn(5261), self, 1, p(cs), 0, 0, 0);
  note("  %s PreCreateWindow class=%s=%d style=%x hwnd=%d", who(self),
       cs->lpszClass ? cs->lpszClass : "null", r, cs->style, self[8] != 0);
  if (rewrite) {
    cs->lpszClass = "BUTTON";
    cs->cx = 44;
    cs->hMenu = (HMENU)77;
  }
  return refuse ? 0 : r;
}
static DWORD __fastcall OnSetFont(DWORD *self, DWORD unused, DWORD *font) {
  note("  %s OnSetFont font=%d hwnd=%d", who(self), font && font[1] != 0,
       self[8] != 0);
  return call(fn(4998), self, 1, p(font), 0, 0, 0);
}
static DWORD __fastcall OnNotify(DWORD *self, DWORD unused, WPARAM w, LPARAM l,
                                 LRESULT *res) {
  DWORD r = call(fn(4837), self, 3, w, l, p(res), 0);
  note("  %s OnNotify id=%d code=%d stock=%d res=%d", who(self), w,
       ((NMHDR *)l)->code, r, *res);
  return r;
}
/* The messages whose order shows when the object gets its window. */
static BOOL traced(UINT msg) {
  static UINT msgs[] = {WM_NCCREATE, WM_NCCALCSIZE, WM_CREATE, WM_SETFONT,
                        WM_INITDIALOG, WM_CLOSE, WM_DESTROY, WM_NCDESTROY};
  int i;
  /* F7h is what Windows 98 makes of WM_USER+7 for a button. */
  if (msg >= WM_USER || msg == 0xf7 || msg == WM_NOTIFY || msg == WM_COMMAND) return TRUE;
  for (i = 0; trace && i < sizeof msgs / sizeof msgs[0]; i++)
    if (msgs[i] == msg) return TRUE;
  return FALSE;
}
static DWORD __fastcall OnWndMsg(DWORD *self, DWORD unused, UINT msg, WPARAM w,
                                 LPARAM l, LRESULT *res) {
  DWORD r;
  if (msg == WM_USER + 11) end_twice(self);
  if (msg == WM_TIMER && w == 8) {
    KillTimer((HWND)self[8], 8);
    note("  quit");
    PostQuitMessage(4);
  }
  if (msg == WM_TIMER && w == 7) {
    note("  still there after a second");
    KillTimer((HWND)self[8], 7);
    call(fn(2648), self, 1, 9, 0, 0, 0);
  }
  if (trace && traced(msg))
    note("  %s -> %x hwnd=%d", who(self), msg, self[8] != 0);
  r = call(fn(5163), self, 4, msg, w, l, p(res));
  if (traced(msg))
    note("  %s OnWndMsg %x %x=%d res=%x", who(self), msg,
         msg == WM_SETFONT || msg == WM_INITDIALOG || msg == WM_NCCALCSIZE
             ? w != 0
             : w,
         r, res ? *res : 0);
  return r;
}
static DWORD __fastcall DefWindowProc_(DWORD *self, DWORD unused, UINT msg,
                                       WPARAM w, LPARAM l) {
  if (traced(msg)) note("  %s DefWindowProc %x", who(self), msg);
  return call(fn(2385), self, 3, msg, w, l, 0);
}
static BOOL __fastcall OnChildNotify(DWORD *self, DWORD unused, UINT msg,
                                     WPARAM w, LPARAM l, LRESULT *res) {
  BOOL r = call(fn(4407), self, 4, msg, w, l, p(res));
  note("  %s OnChildNotify %x res=%d stock=%d", who(self), msg, res != NULL, r);
  return r;
}
static BOOL __fastcall OnCmdMsg(DWORD *self, DWORD unused, UINT id, int code,
                                void *extra, void *info) {
  note("  %s OnCmdMsg id=%d code=%x extra=%d", who(self), id, code,
       extra != NULL);
  if (HIWORD(code) == WM_NOTIFY && extra)
    note("    result=%d header=%d", ((DWORD *)extra)[0] != 0,
         ((DWORD *)extra)[1] != 0);
  return call(fn(self == dlg || self == late ? 4425 : 4424), self, 4, id, code, p(extra),
              p(info));
}
static void send_notify(char *name, HWND to, HWND from, int id, int code);
static void __fastcall DoDataExchange(DWORD *self, DWORD unused, DWORD *dx) {
  note("  %s DoDataExchange save=%d self=%d last=%x", who(self), dx[0],
       dx[1] == p(self), dx[2]);
  if (self == ddx_target) {
    DWORD target = fn(2302), r;
    ((void(WINAPI *)(DWORD *, int, DWORD *))target)(dx, 1, ddx);
    r = ddx[8] != 0;
    note("  DDX_Control hwnd=%d last=%x", r, dx[2] != 0);
  }
  if (self == window) send_notify("during", top_window, control, 507, 11);
}
static void __fastcall on_notify(DWORD *self, DWORD unused, NMHDR *h,
                                 LRESULT *res) {
  note("  %s ON_NOTIFY code=%d res=%d", who(self), h->code, *res);
  *res = 71;
}
static BOOL __fastcall on_notify_ex(DWORD *self, DWORD unused, UINT id,
                                    NMHDR *h, LRESULT *res) {
  note("  %s ON_NOTIFY_EX id=%d code=%d", who(self), id, h->code);
  *res = 72;
  return h->idFrom == 508;
}
static void __fastcall on_notify_range(DWORD *self, DWORD unused, UINT id,
                                       NMHDR *h, LRESULT *res) {
  note("  %s ON_NOTIFY_RANGE id=%d code=%d", who(self), id, h->code);
  *res = 73;
}
static BOOL __fastcall reflect_ex(DWORD *self, DWORD unused, NMHDR *h,
                                  LRESULT *res) {
  note("  %s REFLECT_EX code=%d", who(self), h->code);
  *res = 74;
  return h->code == 15;
}
/* An ON_WM_NCDESTROY handler that calls the stock method. */
static void __fastcall on_nc_destroy(DWORD *self) {
  note("  %s handler hwnd=%d", who(self), self[8] != 0);
  call(fn(4809), self, 0, 0, 0, 0, 0);
  note("  %s handler ends hwnd=%d", who(self), self[8] != 0);
}
/* Ends the dialog's loop without EndDialog. */
static LRESULT __fastcall on_end_loop(DWORD *self, DWORD unused, WPARAM w,
                                      LPARAM l) {
  HWND owner = GetWindow((HWND)self[8], GW_OWNER);
  note("  before: visible=%d owner enabled=%d", IsWindowVisible((HWND)self[8]) != 0,
       IsWindowEnabled(owner) != 0);
  call(fn(2648), self, 1, 6, 0, 0, 0);
  note("  after: visible=%d owner enabled=%d flags=%x",
       IsWindowVisible((HWND)self[8]) != 0, IsWindowEnabled(owner) != 0, self[10]);
  return 0;
}
static void __fastcall reflect(DWORD *self, DWORD unused, NMHDR *h,
                               LRESULT *res) {
  note("  %s REFLECT code=%d", who(self), h->code);
  *res = 75;
}
static LRESULT __fastcall on_private(DWORD *self, DWORD unused, WPARAM w,
                                     LPARAM l) {
  return 76;
}
static DWORD entries[][6] = {
    {WM_NOTIFY, 11, 507, 507, 38, p(on_notify)},
    {WM_NOTIFY, 12, 507, 508, 41, p(on_notify_ex)},
    {WM_NOTIFY, 13, 500, 520, 40, p(on_notify_range)},
    {WM_NOTIFY, 0xfffe, 507, 507, 38, p(on_notify)},
    {WM_USER + 5, 0, 0, 0, 10, p(on_private)},
    {0}};
static DWORD child_entries[][6] = {
    {WM_NOTIFY + 0xbc00, 14, 0, 0, 38, p(reflect)},
    {WM_NOTIFY + 0xbc00, 15, 0, 0, 39, p(reflect_ex)},
    {WM_NOTIFY + 0xbc00, 16, 0, 0, 39, p(reflect_ex)},
    {0}};
static DWORD made_entries[][6] = {
    {WM_NCDESTROY, 0, 0, 0, 12, p(on_nc_destroy)}, {0}};
static DWORD loop_entries[][6] = {
    {WM_USER + 9, 0, 0, 0, 10, p(on_end_loop)}, {0}};
static DWORD map[2], child_map[2], dialog_map[2], made_map[2];
static DWORD WINAPI window_map(void) { return call(fn(3402), window, 0, 0, 0, 0, 0); }
static DWORD WINAPI base_dialog_map(void) {
  return call(fn(3361), plaindlg, 0, 0, 0, 0, 0);
}
static DWORD __fastcall get_map(DWORD *self) {
  if (self == made && made_map[0]) return p(made_map);
  return self == child ? p(child_map) : self == dlg || self == late ? p(dialog_map) : p(map);
}
static void derive(DWORD *obj, DWORD *vt, int count) {
  int i;
  for (i = 0; i < count; i++) vt[i] = ((DWORD *)obj[0])[i];
  vt[5] = p(OnCmdMsg);
  vt[12] = p(get_map);
  vt[22] = p(PreSubclassWindow);
  vt[25] = p(PreCreateWindow);
  vt[30] = p(ContinueModal);
  vt[31] = p(EndModalLoop);
  vt[33] = p(OnNotify);
  vt[35] = p(DoDataExchange);
  vt[41] = p(OnWndMsg);
  vt[42] = p(DefWindowProc_);
  vt[43] = p(PostNcDestroy);
  vt[44] = p(OnChildNotify);
  vt[45] = p(CheckAutoCenter);
  obj[0] = p(vt);
}
/* CWnd::CreateEx, which takes more arguments than call() passes. */
static BOOL create(DWORD *self, DWORD *v) {
  DWORD target = fn(2152);
  BOOL ok;
  __asm {
    mov eax, v
    mov ecx, 11
  next:
    dec ecx
    push dword ptr [eax + ecx * 4]
    test ecx, ecx
    jnz next
    mov ecx, self
    call target
    mov ok, eax
  }
  return ok;
}
static void send_notify(char *name, HWND to, HWND from, int id, int code) {
  NMHDR h;
  LRESULT r;
  DWORD last;
  h.hwndFrom = from;
  h.idFrom = id;
  h.code = code;
  note("notify %s id=%d code=%d", name, id, code);
  SetLastError(4242);
  r = SendMessageA(to, WM_NOTIFY, id, (LPARAM)&h);
  last = GetLastError();
  note("result=%d last=%d", r, last);
}
static void placed(DWORD *self) {
  RECT rc;
  HWND h = (HWND)self[8], owner = GetWindow(h, GW_OWNER);
  if (!h) return;
  GetWindowRect(h, &rc);
  note("  at origin=%d visible=%d owner=%d minimized=%d hidden=%d",
       !rc.left && !rc.top, IsWindowVisible(h) != 0,
       !owner ? 0 : owner == top_window ? 1 : 2, IsIconic(owner) != 0,
       owner && !IsWindowVisible(owner));
}
/* The owner, and which of the known windows are enabled. */
static void owned(DWORD *self) {
  HWND owner = GetWindow((HWND)self[8], GW_OWNER);
  int i;
  for (i = 0; i < 4 && known[i] != owner; i++);
  note("  owner is %s, enabled %d %d %d %d",
       !owner ? "none" : i < 4 ? names[i] : "another",
       IsWindowEnabled(known[0]) != 0, IsWindowEnabled(known[1]) != 0,
       IsWindowEnabled(known[2]) != 0, IsWindowEnabled(known[3]) != 0);
}
static BOOL __fastcall OnInitDialog(DWORD *self) {
  if (known[0]) {
    if (ends) {
      if (ends < 5) end_twice(self);
      else PostMessageA((HWND)self[8], WM_USER + 11, 0, 0);
      return TRUE;
    }
    owned(self);
    if (still == 3) {
      call(fn(2648), self, 1, 6, 0, 0, 0);
      owned(self);
    } else if (still) {
      SetTimer((HWND)self[8], 7, 1000, NULL);
      if (still == 2) SetTimer((HWND)self[8], 8, 300, NULL);
    } else
      PostMessageA((HWND)self[8], quits ? WM_USER + 9 : WM_COMMAND, 2, 0);
    return TRUE;
  }
  placed(self);
  if (move)
    SetWindowPos((HWND)self[8], NULL, move == 1 ? 30 : 0, move == 1 ? 30 : 0, 0,
                 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
  if (toggle) {
    HWND w = GetWindow((HWND)self[8], GW_OWNER);
    EnableWindow(w, !IsWindowEnabled(w));
  }
  note("  dialog OnInitDialog flags=%x", self[10]);
  note("  stock ContinueModal=%x", call(fn(2055), self, 0, 0, 0, 0, 0));
  call(fn(4710), self, 0, 0, 0, 0, 0);
  if (self == dlg)
    PostMessageA((HWND)self[8], quits ? WM_USER + 9 : WM_COMMAND, 2, 0);
  return TRUE;
}
static int asked;
static BOOL __fastcall PreTranslate(DWORD *self, DWORD unused, MSG *m) {
  if (m->message == WM_USER + 9) asked++;
  return call(fn(5280), self, 1, p(m), 0, 0, 0);
}
static BOOL make(DWORD *self, char *class_name, DWORD style, HWND parent) {
  DWORD v[11];
  clear(v, sizeof v);
  v[1] = p(class_name);
  v[2] = p("Made");
  v[3] = style;
  v[4] = v[5] = 1;
  v[6] = v[7] = 30;
  v[8] = p(parent);
  return create(self, v);
}
/* An override that creates another object's window. */
static void __fastcall Nested(DWORD *self) {
  BOOL r;
  note("  %s PreSubclassWindow hwnd=%d", who(self), self[8] != 0);
  if (!nested) return;
  nested = 0;
  r = make(inner, "BUTTON", WS_CHILD, top_window);
  note("  inner create=%d hwnd=%d", r, inner[8] != 0);
}
static LRESULT CALLBACK refuse_hook(int code, WPARAM w, LPARAM l) {
  if (code == HCBT_CREATEWND) return 1;
  return CallNextHookEx(NULL, code, w, l);
}
/* Whether the object's former procedure is the one of a class. */
static void super_is(DWORD *self, char *class_name) {
  WNDCLASSA wc;
  GetClassInfoA(NULL, class_name, &wc);
  note("  former procedure is %s's=%d", class_name,
       *(DWORD *)call(fn(3798), self, 0, 0, 0, 0, 0) == p(wc.lpfnWndProc));
}
static int quit_code;
static BOOL quit_posted(void) {
  MSG m;
  quit_code = 0;
  if (!PeekMessageA(&m, NULL, WM_QUIT, WM_QUIT, PM_REMOVE)) return FALSE;
  quit_code = m.wParam;
  return TRUE;
}
/* Creations after the first ones, and the ends of windows. */
static void again(DWORD *thread) {
  static char *classes[] = {"STATIC", "EDIT", "BUTTON"};
  DWORD old = thread[8], active = thread[9];
  HWND h;
  HHOOK hook;
  BYTE *dll, was;
  int i;
  note("== one object, several classes");
  trace = 0;
  for (i = 0; i < 3; i++) {
    note("create=%d", make(made, classes[i], WS_CHILD, top_window));
    super_is(made, classes[i]);
    DestroyWindow((HWND)made[8]);
  }
  h = CreateWindowA("EDIT", "", WS_CHILD, 0, 0, 9, 9, top_window, NULL, app,
                    NULL);
  note("subclass=%d", call(fn(6242), made, 1, p(h), 0, 0, 0));
  super_is(made, "BUTTON");
  super_is(made, "EDIT");
  DestroyWindow(h);
  note("== a window made in PreSubclassWindow");
  call(fn(567), inner, 0, 0, 0, 0, 0);
  for (i = 0; i < 48; i++) innervt[i] = ((DWORD *)inner[0])[i];
  innervt[22] = p(Nested);
  inner[0] = p(innervt);
  madevt[22] = p(Nested);
  nested = 1;
  i = make(made, "STATIC", WS_CHILD, top_window);
  note("create=%d hwnd=%d", i, made[8] != 0);
  if (made[8]) super_is(made, "STATIC");
  if (inner[8]) super_is(inner, "BUTTON");
  if (inner[8]) DestroyWindow((HWND)inner[8]);
  if (made[8]) DestroyWindow((HWND)made[8]);
  madevt[22] = p(PreSubclassWindow);
  note("== a handler for WM_NCDESTROY");
  made_map[0] = p(window_map);
  made_map[1] = p(made_entries);
  trace = 1;
  /* m_bDLL. The startup code of a program clears it. */
  dll = (BYTE *)call(fn(1168), 0, 0, 0, 0, 0, 0) + 20;
  note("DLL flag=%d", *dll);
  was = *dll;
  for (i = 0; i < 6; i++) {
    note("main window %d", i);
    trace = i == 0;
    if (i == 4) made_map[0] = p(window_map);
    *dll = i > 3 ? 0 : was;
    make(made, "STATIC", WS_CHILD, top_window);
    if (i == 1 || i > 3) thread[8] = p(made);
    if (i == 5) made_map[0] = 0;
    if (i == 2) thread[9] = p(made);
    if (i == 3) made_map[0] = 0, thread[8] = p(made);
    DestroyWindow((HWND)made[8]);
    note("quit=%d main=%d active=%d", quit_posted(), thread[8] == p(made),
         thread[9] == p(made));
    thread[8] = old;
    thread[9] = active;
  }
  *dll = was;
  trace = 0;
  make(made, "STATIC", WS_CHILD, top_window);
  h = (HWND)made[8];
  SetLastError(4242);
  call(fn(4809), made, 0, 0, 0, 0, 0);
  result("OnNcDestroy alone", 0);
  note("hwnd=%d window=%d quit=%d", made[8] != 0, IsWindow(h) != 0, quit_posted());
  note("procedure given back=%d",
       GetWindowLongA(h, GWL_WNDPROC) ==
           *(LONG *)call(fn(3798), made, 0, 0, 0, 0, 0));
  DestroyWindow(h);
  trace = 1;
  note("== dialogs that don't come");
  note("a dialog class that isn't there");
  result("create", call(fn(2086), late, 2, 108, 0, 0, 0));
  note("hwnd=%d flags=%x", late[8] != 0, late[10]);
  placed(late);
  dlg[16] = dlg[17] = 108;
  result("DoModal", call(fn(2514), dlg, 0, 0, 0, 0, 0));
  note("hwnd=%d flags=%x", dlg[8] != 0, dlg[10]);
  note("refused by a hook");
  hook = SetWindowsHookExA(WH_CBT, refuse_hook, NULL, GetCurrentThreadId());
  result("create", call(fn(2086), late, 2, 101, 0, 0, 0));
  note("hwnd=%d flags=%x", late[8] != 0, late[10]);
  placed(late);
  dlg[16] = dlg[17] = 101;
  result("DoModal", call(fn(2514), dlg, 0, 0, 0, 0, 0));
  note("hwnd=%d flags=%x", dlg[8] != 0, dlg[10]);
  UnhookWindowsHookEx(hook);
  note("and then not refused");
  result("create", call(fn(2086), late, 2, 101, 0, 0, 0));
  note("hwnd=%d flags=%x", late[8] != 0, late[10]);
  placed(late);
  call(fn(2446), late, 0, 0, 0, 0, 0);
  note("== EndModalLoop alone");
  quits = 1;
  dialog_map[1] = p(loop_entries);
  dlgvt[38] = p(PreTranslate);
  result("DoModal", call(fn(2514), dlg, 0, 0, 0, 0, 0));
  note("PreTranslateMessage asked=%d", asked);
  note("hwnd=%d flags=%x", dlg[8] != 0, dlg[10]);
}
/* Where dialogs come, and what programs do with them. */
static void more(DWORD *thread) {
  static int places[][4] = {{0, 0, 0, 101},  {0, 0, 1, 101}, {50, 50, 0, 101},
                            {50, 50, 1, 101}, {0, 0, 0, 102}, {-1, 0, 0, 102},
                            {-1, 0, 0, 101}, {-1, 0, 0, 103}};
  static DWORD owner[64];
  DWORD old = thread[8];
  BYTE *dll = (BYTE *)call(fn(1168), 0, 0, 0, 0, 0, 0) + 20, was = *dll;
  char name[20];
  RECT rc;
  NMHDR h;
  HWND w;
  int i, k;
  trace = 0;
  quits = 0;
  dialog_map[1] = p(no_entries);
  note("== places");
  call(fn(567), owner, 0, 0, 0, 0, 0);
  for (i = 0; i < COUNT(places); i++)
    for (move = 0; move < 3; move++) {
      int *at = places[i];
      w = at[0] < 0 ? NULL
                    : CreateWindowA("STATIC", "Owner",
                                    WS_POPUP | (at[2] ? WS_VISIBLE : 0), at[0],
                                    at[1], 300, 200, NULL, NULL, app, NULL);
      if (w) call(fn(6242), owner, 1, p(w), 0, 0, 0);
      note("owner at %d, visible %d, template %d, move %d", at[0], at[2], at[3],
           move);
      call(fn(2086), late, 2, at[3], w ? p(owner) : 0, 0, 0);
      if (late[8]) {
        GetWindowRect((HWND)late[8], &rc);
        note("  ends at origin=%d at 30=%d", !rc.left && !rc.top,
             rc.left == 30 && rc.top == 30);
      }
      call(fn(2446), late, 0, 0, 0, 0, 0);
      if (w) DestroyWindow(w);
    }
  move = 0;
  /* A modeless one whose owner is disabled, before (1) or after (2). */
  for (i = 0; i < 8; i++) {
    int before = i & 1, after = i >> 1 & 1;
    w = CreateWindowA("STATIC", "Owner", WS_POPUP | WS_VISIBLE, i & 4 ? 50 : 0,
                      0, 300, 200, NULL, NULL, app, NULL);
    call(fn(6242), owner, 1, p(w), 0, 0, 0);
    EnableWindow(w, !before);
    toggle = before != after;
    note("owner at %d, disabled before %d, after %d", i & 4 ? 50 : 0, before,
         after);
    call(fn(2086), late, 2, 101, p(owner), 0, 0);
    toggle = 0;
    if (late[8]) {
      GetWindowRect((HWND)late[8], &rc);
      note("  ends at %d, %d", rc.left, rc.top);
    }
    call(fn(2446), late, 0, 0, 0, 0, 0);
    DestroyWindow(w);
  }
  /* Where a disabled owner puts it: hidden, minimized, too far right. */
  for (i = 0; i < 4; i++) {
    w = CreateWindowA("STATIC", "Owner", WS_POPUP | (i == 1 ? 0 : WS_VISIBLE),
                      i == 3 ? 500 : 50, 0, 300, 200, NULL, NULL, app, NULL);
    call(fn(6242), owner, 1, p(w), 0, 0, 0);
    if (i == 2) ShowWindow(w, SW_MINIMIZE);
    EnableWindow(w, FALSE);
    note("owner hidden %d, minimized %d, right %d", i == 1, i == 2, i == 3);
    call(fn(2086), late, 2, 101, p(owner), 0, 0);
    if (late[8])
      for (k = 0; k < 4; k++) {
        /* What the dialog got, then CenterWindow without and with the owner,
           and without it while the owner is enabled. */
        if (k) SetWindowPos((HWND)late[8], NULL, 5, 5, 0, 0, SWP_NOSIZE);
        EnableWindow(w, k == 3);
        if (k) call(fn(1768), late, 1, k == 2 ? p(owner) : 0, 0, 0, 0);
        GetWindowRect((HWND)late[8], &rc);
        note("  %d: %d, %d", k, rc.left, rc.top);
      }
    call(fn(2446), late, 0, 0, 0, 0, 0);
    DestroyWindow(w);
  }
  /* m_pParentWnd of a modal one. */
  for (i = 0; i < 4; i++) {
    w = CreateWindowA("STATIC", "Owner", WS_POPUP | WS_VISIBLE, i & 1 ? 50 : 0,
                      0, 300, 200, NULL, NULL, app, NULL);
    call(fn(6242), owner, 1, p(w), 0, 0, 0);
    dlg[16] = dlg[17] = i & 2 ? 102 : 101;
    dlg[21] = p(owner);
    note("modal, owner at %d, template %d", i & 1 ? 50 : 0, dlg[16]);
    result("DoModal", call(fn(2514), dlg, 0, 0, 0, 0, 0));
    DestroyWindow(w);
  }
  dlg[16] = dlg[17] = 101;
  dlg[21] = 0;
  for (i = 109; i < 112; i++) {
    clear(plaindlg, sizeof plaindlg);
    call(fn(324), plaindlg, 2, i, 0, 0, 0);
    note("template %d: %d", i, call(fn(1775), plaindlg, 0, 0, 0, 0, 0));
  }
  note("== PreCreateWindow's changes");
  rewrite = 1;
  i = make(made, "STATIC", WS_CHILD, top_window);
  rewrite = 0;
  GetClassNameA((HWND)made[8], name, sizeof name);
  GetWindowRect((HWND)made[8], &rc);
  note("create=%d class=%s width=%d id=%d", i, name, rc.right - rc.left,
       GetDlgCtrlID((HWND)made[8]));
  DestroyWindow((HWND)made[8]);
  note("== a control and a notification in a dialog");
  call(fn(567), ddx, 0, 0, 0, 0, 0);
  for (i = 0; i < 48; i++) ddxvt[i] = ((DWORD *)ddx[0])[i];
  ddxvt[22] = p(PreSubclassWindow);
  ddx[0] = p(ddxvt);
  ddx_target = late;
  dialog_map[1] = p(entries);
  call(fn(2086), late, 2, 101, 0, 0, 0);
  ddx_target = 0;
  h.hwndFrom = (HWND)late[8];
  w = GetDlgItem((HWND)late[8], 1);
  SetWindowLongA(w, GWL_ID, 507);
  for (i = 11; i < 15; i++) send_notify("dialog", (HWND)late[8], w, 507, i);
  note("EndDialog of a modeless dialog");
  call(fn(2645), late, 1, 5, 0, 0, 0);
  note("hwnd=%d flags=%x", late[8] != 0, late[10]);
  call(fn(2446), late, 0, 0, 0, 0, 0);
  dialog_map[1] = p(no_entries);
  note("== a dialog as the main window");
  *dll = 0;
  for (i = 0; i < 2; i++) {
    thread[8] = p(dlg);
    result("DoModal", call(fn(2514), dlg, 0, 0, 0, 0, 0));
    k = quit_posted();
    note("main=%d quit=%d", thread[8] == p(dlg), k);
  }
  /* The next one meets the WM_QUIT of the first. */
  thread[8] = p(dlg);
  result("DoModal", call(fn(2514), dlg, 0, 0, 0, 0, 0));
  result("DoModal", call(fn(2514), dlg, 0, 0, 0, 0, 0));
  k = quit_posted();
  note("quit=%d", k);
  thread[8] = old;
  *dll = was;
}
/* A dialog of USER32's own, with the same timers. */
static BOOL CALLBACK plain_dialog(HWND h, UINT msg, WPARAM w, LPARAM l) {
  if (msg == WM_INITDIALOG) {
    SetTimer(h, 7, 1000, NULL);
    if (still == 2) SetTimer(h, 8, 300, NULL);
    return TRUE;
  }
  if (msg != WM_TIMER) return FALSE;
  KillTimer(h, w);
  note(w == 8 ? "  quit" : "  still there after a second");
  if (w == 8) PostQuitMessage(4);
  else EndDialog(h, 9);
  return TRUE;
}
/* The same for a message box. */
static void CALLBACK box_timer(HWND h, UINT msg, UINT id, DWORD time) {
  HWND box = FindWindowA("#32770", "Box");
  KillTimer(NULL, id);
  if (still == 2) {
    still = 1;
    SetTimer(NULL, 0, 700, box_timer);
    note("  quit");
    PostQuitMessage(4);
  } else if (box) {
    note("  still there after a second");
    PostMessageA(box, WM_COMMAND, IDYES, 0);
  }
}
/* The owner of a dialog whose parent is null or isn't a top-level window. */
static void owners(DWORD *thread) {
  static DWORD main_[64], kid[64];
  DWORD old = thread[8];
  HWND w, k, popup;
  int i, left;
  note("== owners");
  dialog_map[1] = p(no_entries);
  dlg[16] = dlg[17] = 101;
  quits = 0;
  w = CreateWindowA("STATIC", "Main", WS_POPUP | WS_VISIBLE, 50, 0, 300, 200,
                    NULL, NULL, app, NULL);
  k = CreateWindowA("STATIC", "Child", WS_CHILD | WS_VISIBLE, 0, 0, 50, 50, w,
                    NULL, app, NULL);
  call(fn(567), main_, 0, 0, 0, 0, 0);
  call(fn(567), kid, 0, 0, 0, 0, 0);
  call(fn(6242), main_, 1, p(w), 0, 0, 0);
  call(fn(6242), kid, 1, p(k), 0, 0, 0);
  known[0] = top_window;
  known[1] = w;
  known[2] = k;
  for (i = 0; i < 7; i++) {
    static char *cases[] = {"no main window", "a main window",
                            "a child as main window", "the child as parent",
                            "a popup of the main window was active",
                            "the main window active, none set",
                            "a popup, and the main window as parent"};
    DWORD parent = i == 3 ? p(kid) : i == 6 ? p(main_) : 0;
    note("%s", cases[i]);
    popup = i != 4 && i != 6 ? NULL
                           : CreateWindowA("STATIC", "Popup", WS_POPUP | WS_VISIBLE, 0, 0,
                                   20, 20, w, NULL, app, NULL);
    known[3] = popup;
    if (popup) SetActiveWindow(popup);
    SetActiveWindow(i == 5 ? w : top_window);
    thread[8] = i == 0 || i == 3 || i == 5 ? 0 : i == 2 ? p(kid) : p(main_);
    note("active=%d", GetActiveWindow() == top_window);
    dlg[21] = parent;
    result("DoModal", call(fn(2514), dlg, 0, 0, 0, 0, 0));
    note("enabled %d %d %d active=%d", IsWindowEnabled(top_window) != 0,
         IsWindowEnabled(w) != 0, IsWindowEnabled(k) != 0,
         GetActiveWindow() == top_window ? 0 : GetActiveWindow() == w ? 1 : 2);
    SetActiveWindow(i == 5 ? w : top_window);
    result("Create", call(fn(2086), late, 2, 101, parent, 0, 0));
    call(fn(2446), late, 0, 0, 0, 0, 0);
    if (popup) DestroyWindow(popup);
  }
  note("== EndModalLoop with an owner");
  quits = 1;
  dialog_map[1] = p(loop_entries);
  thread[8] = p(main_);
  result("DoModal", call(fn(2514), dlg, 0, 0, 0, 0, 0));
  quits = 0;
  dialog_map[1] = p(no_entries);
  note("EndModalLoop in OnInitDialog");
  still = 3;
  result("DoModal", call(fn(2514), dlg, 0, 0, 0, 0, 0));
  note("enabled=%d active=%d", IsWindowEnabled(w) != 0, GetActiveWindow() == w);
  EnableWindow(w, TRUE);
  SetActiveWindow(w);
  note("== a modal dialog ended twice");
  for (ends = 1; ends < 6; ends++) {
    static char *ways[] = {"EndDialog twice", "EndModalLoop, EndDialog",
                           "EndDialog, EndModalLoop", "EndDialog(-1), EndDialog",
                           "EndDialog twice in the loop"};
    note(ways[ends - 1]);
    result("DoModal", call(fn(2514), dlg, 0, 0, 0, 0, 0));
    note("result=%d enabled=%d", dlg[12], IsWindowEnabled(w) != 0);
    EnableWindow(w, TRUE);
  }
  ends = 0;
  note("== WM_QUIT and a modal dialog");
  still = 1;
  for (i = 0; i < 9; i++) {
    note("%s, WM_QUIT %s", i < 3 ? "DoModal" : i < 6 ? "DialogBox" : "MessageBox",
         i % 3 == 0 ? "never" : i % 3 == 1 ? "before" : "during");
    still = i % 3 == 2 ? 2 : 1;
    if (i % 3 == 1) PostQuitMessage(3);
    if (i < 3)
      result("DoModal", call(fn(2514), dlg, 0, 0, 0, 0, 0));
    else if (i >= 6) {
      SetTimer(NULL, 0, still == 2 ? 300 : 1000, box_timer);
      result("MessageBox", MessageBoxA(w, "Text", "Box",
                                       MB_YESNOCANCEL | MB_DEFBUTTON2));
    } else
      result("DialogBox", DialogBoxParamA(app, MAKEINTRESOURCE(101), w, plain_dialog, 0));
    left = quit_posted();
    note("quit=%d code=%d enabled=%d active=%d", left, quit_code, IsWindowEnabled(w) != 0,
         GetActiveWindow() == w);
    EnableWindow(w, TRUE);
    SetActiveWindow(w);
  }
  still = 0;
  known[0] = NULL;
  thread[8] = old;
  call(fn(6320), main_, 0, 0, 0, 0, 0);
  call(fn(6320), kid, 0, 0, 0, 0, 0);
  DestroyWindow(w);
}
static BOOL __fastcall init(DWORD *self) {
  RECT rc, want;
  DWORD r, res;
  int i;
  MSG msg;
  CREATESTRUCTA cs;
  call(fn(567), plain, 0, 0, 0, 0, 0);
  call(fn(324), plaindlg, 2, 101, 0, 0, 0);
  slots("CWnd", plain, 0);
  slots("CDialog", plaindlg, 1);

  note("== subclass");
  top_window = CreateWindowA("STATIC", "Top", WS_POPUP | WS_CAPTION, 0, 0, 200,
                             200, NULL, NULL, app, NULL);
  control = CreateWindowA("BUTTON", "Child", WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                          5, 5, 50, 20, top_window, (HMENU)507, app, NULL);
  other = CreateWindowA("BUTTON", "Other", WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                        5, 50, 50, 20, top_window, (HMENU)508, app, NULL);
  call(fn(567), window, 0, 0, 0, 0, 0);
  call(fn(567), child, 0, 0, 0, 0, 0);
  derive(window, windowvt, 48);
  derive(child, childvt, 48);
  map[0] = p(window_map);
  map[1] = p(entries);
  child_map[0] = p(window_map);
  child_map[1] = p(child_entries);
  r = *(DWORD *)call(fn(3798), window, 0, 0, 0, 0, 0);
  note("super before=%d", r != 0);
  old = GetWindowLongA(top_window, GWL_WNDPROC);
  note("subclass=%d", call(fn(6242), window, 1, p(top_window), 0, 0, 0));
  r = *(DWORD *)call(fn(3798), window, 0, 0, 0, 0, 0);
  note("super after=%d", r == old);
  note("subclass=%d", call(fn(6242), child, 1, p(control), 0, 0, 0));

  note("== direct");
  result("IsFrameWnd", call(fn(4078), window, 0, 0, 0, 0, 0));
  result("ScrollBar", call(fn(3749), window, 1, SB_HORZ, 0, 0, 0));
  result("CWnd CheckAutoCenter", call(fn(1776), window, 0, 0, 0, 0, 0));
  result("ContinueModal", call(fn(2055), window, 0, 0, 0, 0, 0));
  for (i = 0; i < 2; i++) {
    SetWindowLongA(top_window, GWL_EXSTYLE, WS_EX_CLIENTEDGE);
    SetRect(&rc, 10, 10, 110, 110);
    call(fn(1727), window, 2, p(&rc), i, 0, 0);
    note("client edge, kind %d: size %d %d", i, rc.right - rc.left,
         rc.bottom - rc.top);
    SetWindowLongA(top_window, GWL_EXSTYLE, 0);
    SetRect(&rc, 10, 10, 110, 110);
    r = call(fn(1727), window, 2, p(&rc), i, 0, 0);
    result("CalcWindowRect", 0);
    want = rc;
    SetRect(&rc, 10, 10, 110, 110);
    AdjustWindowRectEx(&rc, GetWindowLongA(top_window, GWL_STYLE), FALSE,
                       GetWindowLongA(top_window, GWL_EXSTYLE));
    note("  kind %d as AdjustWindowRectEx=%d size %d %d", i,
         want.left == rc.left && want.top == rc.top &&
             want.right == rc.right && want.bottom == rc.bottom,
         want.right - want.left, want.bottom - want.top);
  }
  for (i = 0; i < 5; i++) {
    static DWORD styles[] = {WS_CHILD, WS_CHILD, WS_POPUP, WS_POPUP,
                             WS_CHILD | WS_BORDER};
    clear(&cs, sizeof cs);
    cs.style = styles[i];
    cs.lpszClass = i % 3 ? "BUTTON" : NULL;
    cs.hInstance = app;
    r = call(fn(5261), plain, 1, p(&cs), 0, 0, 0);
    result("PreCreateWindow", r);
    note("  class null=%d style=%x ex=%x", cs.lpszClass == NULL, cs.style,
         cs.dwExStyle);
    if (i % 3 == 0 && cs.lpszClass) {
      WNDCLASSA wc;
      note("  class [%s] found=%d", cs.lpszClass,
           GetClassInfoA(app, cs.lpszClass, &wc));
    }
  }
  for (i = 0; i < 3; i++) {
    static DWORD values[] = {5, 0, 0xffffffff};
    snapshot(window);
    call(fn(2648), window, 1, values[i], 0, 0, 0);
    result("EndModalLoop", 0);
    changes(window);
  }
  /* DefWindowProc runs the window's former procedure. */
  result("Default length", call(fn(2385), window, 3, WM_GETTEXTLENGTH, 0, 0, 0));
  result("detached Default", call(fn(2385), plain, 3, WM_GETTEXTLENGTH, 0, 0, 0));
  for (i = 0; i < 4; i++) {
    static UINT msgs[] = {WM_USER + 5, WM_USER + 6, WM_GETTEXTLENGTH, WM_NULL};
    res = 83;
    r = call(fn(5163), window, 4, msgs[i], 1, 2, i == 3 ? 0 : p(&res));
    result("OnWndMsg", r);
    note("  %x res=%d", msgs[i], res);
  }

  note("== tool hit test");
  for (i = 0; i < 4; i++) {
    static int points[][2] = {{10, 10}, {10, 60}, {150, 150}, {500, 500}};
    TOOLINFOA_ ti;
    clear(&ti, sizeof ti);
    ti.cbSize = sizeof ti;
    r = call(fn(5065), window, 3, points[i][0], points[i][1],
             i == 1 ? 0 : p(&ti), 0);
    result("hit", r);
    note("  hwnd=%d id=%d idIsHwnd=%d flags=%x text=%d rect=%d %d %d %d",
         ti.hwnd == top_window, ti.uId == 507, ti.uId == p(control), ti.uFlags,
         ti.lpszText == (char *)-1, ti.rect.left, ti.rect.top, ti.rect.right,
         ti.rect.bottom);
  }

  for (i = 0; i < 4; i++) {
    static char *classes[] = {"STATIC", "BUTTON", "BUTTON", "BUTTON"};
    static DWORD styles[] = {WS_VISIBLE, 0, WS_VISIBLE | WS_DISABLED, WS_VISIBLE};
    static int ids[] = {520, 521, 522, 0xffff};
    TOOLINFOA_ ti;
    HWND h = CreateWindowA(classes[i], "", WS_CHILD | styles[i], 100, 100, 20,
                           20, top_window, (HMENU)ids[i], app, NULL);
    clear(&ti, sizeof ti);
    ti.cbSize = sizeof ti;
    ti.uFlags = 0x100;
    r = call(fn(5065), window, 3, 105, 105, p(&ti), 0);
    note("hit kind %d=%d flags=%x hwnd=%d", i, r, ti.uFlags, ti.uId == p(h));
    ti.cbSize = 4;
    ti.uFlags = 0;
    r = call(fn(5065), window, 3, 105, 105, p(&ti), 0);
    note("  size 4: %d flags=%x", r, ti.uFlags);
    DestroyWindow(h);
  }

  note("== notifications");
  for (i = 11; i < 18; i++) send_notify("child", top_window, control, 507, i);
  for (i = 11; i < 15; i++) send_notify("other", top_window, other, 508, i);
  send_notify("child", top_window, control, 507, -2);
  send_notify("mismatch", top_window, control, 508, 12);
  send_notify("null", top_window, NULL, 507, 11);
  note("== parent notify");
  SendMessageA(top_window, WM_PARENTNOTIFY, MAKELONG(WM_CREATE, 507),
               p(control));
  SetLastError(4242);
  call(fn(4881), window, 2, MAKELONG(WM_CREATE, 507), p(control), 0, 0);
  result("OnParentNotify", 0);

  note("== exchange");
  for (i = 0; i < 2; i++)
    result("UpdateData", call(fn(6334), window, 1, i, 0, 0, 0));

  note("== dialog keys");
  clear(&msg, sizeof msg);
  msg.hwnd = control;
  for (i = 0; i < 15; i++) {
    static UINT messages[] = {WM_KEYDOWN,  WM_KEYDOWN,    WM_CHAR,
                              WM_MOUSEMOVE, WM_USER + 7,  WM_NCMOUSEMOVE,
                              WM_PAINT,    0x20a,         WM_SYSKEYDOWN,
                              0x107,       0x108,         0x109,
                              0x1ff,       0x209,         0x210};
    static WPARAM keys[] = {VK_TAB, VK_F1, 'x', 0, 0, 0, 0, 0, 'q',
                            0, 0, 0, 0, 0, 0};
    note("message %x", messages[i]);
    msg.message = messages[i];
    msg.wParam = keys[i];
    result("IsDialogMessage", call(fn(4047), window, 1, p(&msg), 0, 0, 0));
    result("dialog PreTranslate", call(fn(5280), window, 1, p(&msg), 0, 0, 0));
  }

  note("== create");
  trace = 1;
  call(fn(567), made, 0, 0, 0, 0, 0);
  derive(made, madevt, 48);
  for (i = 0; i < 3; i++) {
    DWORD v[11];
    clear(v, sizeof v);
    v[1] = i ? p("STATIC") : 0;
    v[2] = p("Made");
    v[3] = i == 2 ? WS_POPUP : WS_CHILD;
    v[4] = v[5] = 1;
    v[6] = v[7] = 30;
    v[8] = i == 2 ? 0 : p(top_window);
    note("create %d=%d", i, create(made, v));
    if (i == 1) note("destroy=%d", DestroyWindow((HWND)made[8]) != 0);
    else note("destroy=%d", call(fn(2446), made, 0, 0, 0, 0, 0));
    note("hwnd=%d", made[8] != 0);
  }
  for (i = 0; i < 2; i++) {
    /* PreCreateWindow refuses, then the class isn't there. */
    DWORD v[11];
    clear(v, sizeof v);
    v[1] = p("NoSuchClass");
    v[3] = WS_CHILD;
    v[8] = p(top_window);
    refuse = !i;
    r = create(made, v);
    note("refused %d: create=%d hwnd=%d", i, r, made[8] != 0);
  }
  refuse = 0;
  note("== centering");
  for (i = 101; i < 107; i++) {
    clear(plaindlg, sizeof plaindlg);
    call(fn(324), plaindlg, 2, i, 0, 0, 0);
    note("template %d: %d", i, call(fn(1775), plaindlg, 0, 0, 0, 0, 0));
  }
  note("== modeless");
  call(fn(324), late, 2, 101, 0, 0, 0);
  derive(late, latevt, 54);
  dialog_map[0] = p(base_dialog_map);
  dialog_map[1] = p(no_entries);
  latevt[49] = p(OnInitDialog);
  latevt[50] = p(OnSetFont);
  latevt[53] = p(PreInitDialog);
  result("create", call(fn(2086), late, 2, 101, 0, 0, 0));
  note("hwnd=%d flags=%x", late[8] != 0, late[10]);
  placed(late);
  call(fn(2446), late, 0, 0, 0, 0, 0);
  note("hwnd=%d", late[8] != 0);
  note("a control without a class");
  result("create", call(fn(2086), late, 2, 107, 0, 0, 0));
  note("hwnd=%d flags=%x", late[8] != 0, late[10]);
  placed(late);
  note("== modal");
  call(fn(324), dlg, 2, 101, 0, 0, 0);
  derive(dlg, dlgvt, 54);
  dialog_map[0] = p(base_dialog_map);
  dialog_map[1] = p(no_entries);
  dlgvt[49] = p(OnInitDialog);
  dlgvt[50] = p(OnSetFont);
  dlgvt[53] = p(PreInitDialog);
  dlg[0] = p(dlgvt);
  result("DoModal", call(fn(2514), dlg, 0, 0, 0, 0, 0));
  note("flags=%x", dlg[10]);
  note("a control without a class");
  dlg[16] = dlg[17] = 107;
  result("DoModal", call(fn(2514), dlg, 0, 0, 0, 0, 0));
  note("hwnd=%d flags=%x", dlg[8] != 0, dlg[10]);
  again(self);
  more(self);
  owners(self);
  note("done");
  return FALSE;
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
  ((DWORD(WINAPI *)(HMODULE, DWORD, char *, DWORD))fn(1576))(app, 0, cmd, 7);
  CloseHandle(file);
  ExitProcess(0);
}
