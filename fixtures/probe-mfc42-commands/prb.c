#include <windows.h>
/* What a window does with commands, updates and its controls' messages.
   See README.md. */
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

static DWORD window[64], windowvt[64], child[64], childvt[64], grand[64],
    grandvt[64], dlg[64], dlgvt[64], late[64], latevt[64], thread_vt[64];
static HWND top, control, other, inner, orphan;
static DWORD map[2], child_map[2], dialog_map[2], stock_map,
    stock_dialog_map;
static DWORD no_entries[1][6], returns, disable, tests;
static DWORD *thread;

static char *who(DWORD *o) {
  return o == window   ? "window"
         : o == child  ? "child"
         : o == grand  ? "grandchild"
         : o == dlg    ? "dialog"
         : o == late   ? "late"
         : o == object ? "application"
         : o == thread ? "thread"
                       : "other";
}
static void clear(void *data, int size) {
  volatile char *at = data;
  while (size--) *at++ = 0;
}

/* Handlers. */
static DWORD __fastcall raw(DWORD *self, DWORD unused, WPARAM w, LPARAM l) {
  note("  %s reflected wp=%x lp=%d", who(self), w, l != 0);
  return returns;
}
static BOOL __fastcall command_ex(DWORD *self, DWORD unused, UINT id) {
  note("  %s ON_COMMAND_EX id=%x", who(self), id);
  return returns;
}
static void __fastcall command(DWORD *self) {
  note("  %s ON_COMMAND", who(self));
}
static void __fastcall update(DWORD *self, DWORD unused, DWORD *ui) {
  note("  %s ON_UPDATE id=%x index=%x menu=%x,%x other=%x", who(self), ui[1],
       ui[2], ui[3], ui[4], ui[5]);
  note("    changed=%x routing=%x max=%x parent=%x", ui[6], ui[7], ui[8],
       ui[9]);
  if (disable == 4) ui[7] = 1;
  if (disable < 4) {
    call(((DWORD *)ui[0])[1], ui, 1, 1, 0, 0, 0);
    call(((DWORD *)ui[0])[2], ui, 1, 1, 0, 0, 0);
    call(((DWORD *)ui[0])[3], ui, 1, p("Text"), 0, 0, 0);
    call(((DWORD *)ui[0])[0], ui, 1, disable == 1 ? 0 : disable, 0, 0, 0);
    note("    after changed=%x", ui[6]);
  }
}
static BOOL __fastcall update_range(DWORD *self, DWORD unused, DWORD *ui,
                                    UINT id) {
  note("  %s ON_UPDATE_RANGE id=%x same=%d", who(self), id, ui[1] == id);
  if (disable == 4) ui[7] = 1;
  return 0;
}
static void __fastcall changed(DWORD *self) {
  note("  %s EN_CHANGE", who(self));
}
static DWORD entries[][6] = {
    {WM_COMMAND, 0, 700, 700, 2, p(command_ex)},
    {WM_COMMAND, 0, 701, 701, 12, p(command)},
    {WM_COMMAND, 0xffffffff, 701, 701, 44, p(update)},
    {WM_COMMAND, 0, 702, 702, 12, p(command)},
    {WM_COMMAND, 0xffffffff, 702, 703, 45, p(update_range)},
    {WM_COMMAND, 0, 703, 703, 12, p(command)},
    {WM_COMMAND, 0, 704, 704, 12, p(command)},
    {0}};
#define R 0xbc00
static DWORD child_entries[][6] = {
    {R + WM_DRAWITEM, 0, 0, 0, 10, p(raw)},
    {R + WM_MEASUREITEM, 0, 0, 0, 10, p(raw)},
    {R + WM_DELETEITEM, 0, 0, 0, 10, p(raw)},
    {R + WM_COMPAREITEM, 0, 0, 0, 10, p(raw)},
    {R + WM_CHARTOITEM, 0, 0, 0, 10, p(raw)},
    {R + WM_VKEYTOITEM, 0, 0, 0, 10, p(raw)},
    {R + WM_HSCROLL, 0, 0, 0, 10, p(raw)},
    {R + WM_VSCROLL, 0, 0, 0, 10, p(raw)},
    {R + WM_PARENTNOTIFY, 0, 0, 0, 10, p(raw)},
    {R + WM_USER, 0, 0, 0, 10, p(raw)},
    {R + WM_COMMAND, 7, 0, 0, 2, p(command_ex)},
    {0}};
static DWORD dialog_entries[][6] = {
    {WM_COMMAND, EN_CHANGE, 7, 7, 12, p(changed)}, {0}};
static DWORD WINAPI window_map(void) { return stock_map; }
static DWORD WINAPI base_dialog_map(void) { return stock_dialog_map; }
static DWORD __fastcall get_map(DWORD *self) {
  return self == window ? p(map)
         : self == dlg || self == late ? p(dialog_map) : p(child_map);
}

/* Overrides that log and call the stock method. */
static BOOL __fastcall OnChildNotify(DWORD *self, DWORD unused, UINT msg,
                                     WPARAM w, LPARAM l, LRESULT *res) {
  BOOL r;
  note("  %s OnChildNotify %x wp=%x res=%d", who(self), msg, w, res != NULL);
  r = call(fn(4407), self, 4, msg, w, l, p(res));
  note("  %s stock=%d", who(self), r);
  return r;
}
static BOOL __fastcall OnCmdMsg(DWORD *self, DWORD unused, UINT id, int code,
                                DWORD *extra, void *info) {
  BOOL r;
  if (id == 1 || id == 2) return call(fn(4425), self, 4, id, code, p(extra), p(info));
  note("  %s OnCmdMsg id=%x code=%x extra=%d", who(self), id, code,
       extra != NULL);
  if (self == window && id == 704 && code == -1) {
    if (disable) call(((DWORD *)extra[0])[0], extra, 1, 0, 0, 0, 0);
    return returns;
  }
  r = call(fn(self == dlg || self == late ? 4425 : 4424), self, 4, id, code,
           p(extra), p(info));
  note("  %s OnCmdMsg=%d", who(self), r);
  return r;
}
static void set_text(DWORD *self) {
  if (self != dlg) return;
  static HWND edit;
  if (!GetDlgItem((HWND)self[8], 7))
    edit = CreateWindowA("EDIT", "", WS_CHILD | WS_VISIBLE, 0, 0, 50, 20,
                         (HWND)self[8], (HMENU)7, app, NULL);
  tests++;
  SetWindowTextA(edit, tests & 1 ? "one" : "two");
}
static LRESULT send_to(char *name, HWND to, UINT msg, WPARAM w, LPARAM l);
static void __fastcall DoDataExchange(DWORD *self, DWORD unused, DWORD *dx) {
  DWORD last = GetLastError();
  note("  %s DoDataExchange save=%d last=%d", who(self), dx[0], last);
  set_text(self);
  /* A notification of this window's, a menu command, and another
     window's notification while the exchange runs. */
  send_to("  own notification", (HWND)self[8], WM_COMMAND, 9, p(control));
  send_to("  own menu", (HWND)self[8], WM_COMMAND, 9, 0);
  send_to("  other window", top, WM_COMMAND, 9, p(control));
  if (self == dlg) {
    /* Another window's exchange inside this one, and after it. */
    call(fn(6334), window, 1, 0, 0, 0, 0);
    send_to("  own after", (HWND)self[8], WM_COMMAND, 9, p(control));
    send_to("  other after", top, WM_COMMAND, 9, p(control));
  } else {
    send_to("  outer", (HWND)dlg[8], WM_COMMAND, 9, p(control));
  }
  note("  %s exchanged", who(self));
}
static int inits;
static BOOL __fastcall OnInitDialog(DWORD *self) {
  /* Default runs the dialog procedure again, which comes back here. */
  if (inits++ == 0) {
    DWORD r = call(fn(2379), self, 0, 0, 0, 0, 0);
    note("  Default in OnInitDialog=%d calls=%d", r, inits);
  }
  note("  %s OnInitDialog", who(self));
  set_text(self);
  call(fn(4710), self, 0, 0, 0, 0, 0);
  note("  set after");
  set_text(self);
  if (self == dlg) PostMessageA((HWND)self[8], WM_COMMAND, 1, 0);
  return TRUE;
}
static void derive(DWORD *obj, DWORD *vt, int count) {
  int i;
  for (i = 0; i < count; i++) vt[i] = ((DWORD *)obj[0])[i];
  vt[5] = p(OnCmdMsg);
  vt[12] = p(get_map);
  vt[44] = p(OnChildNotify);
  obj[0] = p(vt);
}
static LRESULT send_to(char *name, HWND to, UINT msg, WPARAM w, LPARAM l) {
  LRESULT r;
  note("%s", name);
  r = SendMessageA(to, msg, w, l);
  note("result=%d", r);
  return r;
}
/* Every reflected message, with a handler that returns 0 and 77. */
static void reflect(void) {
  static UINT msgs[] = {WM_DRAWITEM,   WM_MEASUREITEM, WM_DELETEITEM,
                        WM_COMPAREITEM, WM_CHARTOITEM, WM_VKEYTOITEM,
                        WM_HSCROLL,    WM_VSCROLL,     WM_PARENTNOTIFY,
                        WM_USER,       WM_COMMAND};
  int i, k;
  note("== reflected");
  for (i = 0; i < sizeof msgs / sizeof msgs[0]; i++)
    for (k = 0; k < 3; k++) {
      LRESULT res = 5;
      DWORD r;
      returns = k ? 77 : 0;
      r = call(fn(4407), child, 4, msgs[i], MAKELONG(507, 7), p(control),
               k == 2 ? 0 : p(&res));
      note("child %x returns %d=%d res=%d", msgs[i], returns, r, res);
    }
}
static void from_parent(void) {
  HMENU menu, popup;
  static UINT msgs[] = {WM_CHARTOITEM, WM_VKEYTOITEM, WM_HSCROLL, WM_VSCROLL};
  DWORD d[12];
  int i, k;
  note("== from the parent");
  for (i = 0; i < 4; i++)
    for (k = 0; k < 2; k++) {
      returns = k ? 77 : 0;
      send_to(i == 0 ? "chartoitem" : i == 1 ? "vkeytoitem" : i == 2 ? "hscroll"
                                                                   : "vscroll",
           top, msgs[i], MAKELONG(65, 3), p(control));
    }
  send_to("no control", top, WM_HSCROLL, MAKELONG(1, 3), 0);
  returns = 0;
  for (i = 0; i < 5; i++) {
    static DWORD words[] = {WM_CREATE, WM_DESTROY, WM_LBUTTONDOWN, WM_CREATE,
                            WM_DESTROY};
    returns = i > 2 ? 77 : 0;
    send_to("parent notify", top, WM_PARENTNOTIFY, MAKELONG(words[i], 507),
         p(control));
  }
  returns = 0;
  note("== measure");
  for (i = 0; i < 5; i++) {
    static UINT ids[][2] = {{507, 508}, {508, 507}, {600, 600}, {507, 600},
                            {999, 507}};
    clear(d, sizeof d);
    d[0] = i == 4 ? ODT_BUTTON : ODT_LISTBOX;
    d[1] = ids[i][1];
    note("wp=%d CtlID=%d", ids[i][0], ids[i][1]);
    send_to("measure", top, WM_MEASUREITEM, ids[i][0], p(d));
  }
  note("== menu type");
  clear(d, sizeof d);
  d[0] = ODT_MENU;
  d[1] = 507;
  d[5] = p(control);
  send_to("draw", top, WM_DRAWITEM, 507, p(d));
  /* MFC looks for the item in the window's menu, and faults in a window
     without one. */
  menu = CreateMenu();
  popup = CreatePopupMenu();
  AppendMenuA(popup, MF_STRING, 507, "Item");
  AppendMenuA(menu, MF_POPUP, p(popup), "Popup");
  SetMenu(top, menu);
  d[2] = 507;
  send_to("measure", top, WM_MEASUREITEM, 507, p(d));
  SetMenu(top, NULL);
  d[3] = p(control);
  send_to("delete", top, WM_DELETEITEM, 507, p(d));
  d[2] = p(control);
  send_to("compare", top, WM_COMPAREITEM, 507, p(d));
}
/* A list box's stock key methods, and a control found by an ID that more
   than one window has. */
static WNDPROC list_former;
static LRESULT CALLBACK list_proc(HWND h, UINT msg, WPARAM w, LPARAM l) {
  note("  list procedure %x %x %x", msg, w, l == p(control) ? 0xc : l);
  return 5;
}
/* Calls the stock methods with arguments that the message doesn't have. */
static int __fastcall other_vkey(DWORD *self, DWORD unused, UINT a, UINT b) {
  int r = call(fn(6366), self, 2, 66, 9, 0, 0);
  note("  VKeyToItem %d %d stock=%d", a, b, r);
  return r;
}
static int __fastcall other_char(DWORD *self, DWORD unused, UINT a, UINT b) {
  int r = call(fn(1771), self, 2, 66, 9, 0, 0);
  note("  CharToItem %d %d stock=%d", a, b, r);
  return r;
}
static void keys(void) {
  DWORD own44 = childvt[44], old52 = childvt[52], old53 = childvt[53];
  int i;
  note("== keys");
  for (i = 0; i < 2; i++) {
    note("stock %d=%d", i,
         call(fn(i ? 1771 : 6366), child, 2, 65, 3, 0, 0));
    childvt[52 + i] = fn(i ? 1771 : 6366);
  }
  childvt[44] = fn(4401);
  child_map[1] = p(no_entries);
  for (i = 0; i < 2; i++) {
    LRESULT res = 5;
    DWORD r = call(fn(4401), child, 4, i ? WM_CHARTOITEM : WM_VKEYTOITEM,
                   MAKELONG(65, 3), p(control), p(&res));
    note("list %d=%d res=%d", i, r, res);
    send_to("from the parent", top, i ? WM_CHARTOITEM : WM_VKEYTOITEM,
            MAKELONG(65, 3), p(control));
  }
  /* The same over a procedure that answers 5. */
  list_former = (WNDPROC)child[11];
  child[11] = p(list_proc);
  note("outside a message");
  for (i = 0; i < 2; i++)
    note("stock %d=%d", i, call(fn(i ? 1771 : 6366), child, 2, 65, 3, 0, 0));
  childvt[52] = p(other_vkey);
  childvt[53] = p(other_char);
  for (i = 0; i < 2; i++)
    send_to("other arguments", top, i ? WM_CHARTOITEM : WM_VKEYTOITEM,
            MAKELONG(65, 3), p(control));
  child[11] = p(list_former);
  childvt[44] = own44;
  childvt[52] = old52;
  childvt[53] = old53;
  child_map[1] = p(child_entries);
}
static DWORD twin[5][64], twinvt[64];
static BOOL __fastcall twin_notify(DWORD *self, DWORD unused, UINT msg,
                                   WPARAM w, LPARAM l, LRESULT *res) {
  int i;
  for (i = 0; i < 5; i++)
    if (self == twin[i]) note("  twin %d gets %x", i, msg);
  return TRUE;
}
static void same_ids(void) {
  /* 0 is in an earlier sibling, 1 a child, 2 in that child, and 3 a later
     sibling. Each bit of a case says which one has an object. */
  HWND outer, h[5];
  DWORD d[12];
  int k, i;
  note("== same IDs");
  outer = CreateWindowA("STATIC", "", WS_CHILD, 0, 0, 9, 9, top, (HMENU)800,
                        app, NULL);
  h[0] = CreateWindowA("STATIC", "", WS_CHILD, 0, 0, 9, 9, outer, (HMENU)700,
                       app, NULL);
  h[1] = CreateWindowA("STATIC", "", WS_CHILD, 0, 0, 9, 9, top, (HMENU)700,
                       app, NULL);
  h[2] = CreateWindowA("STATIC", "", WS_CHILD, 0, 0, 9, 9, h[1], (HMENU)700,
                       app, NULL);
  h[3] = CreateWindowA("STATIC", "", WS_CHILD, 0, 0, 9, 9, top, (HMENU)700,
                       app, NULL);
  for (k = 0; k < 16; k++) {
    note("objects %x", k);
    for (i = 0; i < 4; i++) {
      call(fn(567), twin[i], 0, 0, 0, 0, 0);
      if (!twinvt[0]) {
        int j;
        for (j = 0; j < 48; j++) twinvt[j] = ((DWORD *)twin[i][0])[j];
        twinvt[44] = p(twin_notify);
      }
      twin[i][0] = p(twinvt);
      if (k & 1 << i) call(fn(6242), twin[i], 1, p(h[i]), 0, 0, 0);
    }
    clear(d, sizeof d);
    d[0] = ODT_LISTBOX;
    d[1] = 700;
    send_to("measure", top, WM_MEASUREITEM, 700, p(d));
    for (i = 0; i < 4; i++)
      if (k & 1 << i) call(fn(6320), twin[i], 0, 0, 0, 0, 0);
  }
  /* Only a window in the later sibling has an object. */
  h[4] = CreateWindowA("STATIC", "", WS_CHILD, 0, 0, 9, 9, h[3], (HMENU)700,
                       app, NULL);
  call(fn(567), twin[4], 0, 0, 0, 0, 0);
  twin[4][0] = p(twinvt);
  call(fn(6242), twin[4], 1, p(h[4]), 0, 0, 0);
  send_to("in the later sibling", top, WM_MEASUREITEM, 700, p(d));
  call(fn(6320), twin[4], 0, 0, 0, 0, 0);
  DestroyWindow(outer);
  DestroyWindow(h[1]);
  DestroyWindow(h[3]);
}
/* Keys in a list box of USER32's whose object has the stock methods. */
static void real_list(int attach) {
  static DWORD list[64], listvt[64];
  static char *items[] = {"alpha", "beta", "gamma"};
  HWND h = CreateWindowA("LISTBOX", "",
                         WS_CHILD | WS_VISIBLE | LBS_WANTKEYBOARDINPUT |
                             LBS_NOTIFY, 0, 0, 90, 90, top, (HMENU)710, app,
                         NULL);
  int i;
  note("== list box, %s", attach ? "attached" : "subclassed");
  for (i = 0; i < 3; i++) SendMessageA(h, LB_ADDSTRING, 0, p(items[i]));
  SendMessageA(h, LB_SETCURSEL, 0, 0);
  call(fn(567), list, 0, 0, 0, 0, 0);
  for (i = 0; i < 48; i++) listvt[i] = ((DWORD *)list[0])[i];
  listvt[44] = fn(4401);
  listvt[52] = fn(6366);
  listvt[53] = fn(1771);
  list[0] = p(listvt);
  call(fn(attach ? 1651 : 6242), list, 1, p(h), 0, 0, 0);
  for (i = 0; i < 2; i++) {
    note("stock %d=%d", i, call(fn(i ? 1771 : 6366), list, 2, 65, 3, 0, 0));
    send_to("from the parent", top, i ? WM_CHARTOITEM : WM_VKEYTOITEM,
            MAKELONG(65, 3), p(h));
  }
  SendMessageA(h, LB_SETCURSEL, 1, 0);
  SendMessageA(h, WM_KEYDOWN, VK_DOWN, 1);
  note("after Down=%d", SendMessageA(h, LB_GETCURSEL, 0, 0));
  SendMessageA(h, WM_CHAR, 'a', 1);
  note("after a=%d", SendMessageA(h, LB_GETCURSEL, 0, 0));
  if (attach) call(fn(2463), list, 0, 0, 0, 0, 0);
  DestroyWindow(h);
}
/* Direct calls of the stock WindowProc, outside a message and inside one
   of another object. */
static DWORD outer_obj[64], outervt[64], inner_obj[64];
static LRESULT CALLBACK direct_proc(HWND h, UINT msg, WPARAM w, LPARAM l) {
  /* Handles and pointers differ from run to run. */
  if (l > 0xff) l = 0xff;
  note("  %s procedure %x %x %x", h == (HWND)inner_obj[8] ? "inner" : "outer",
       msg, w, l);
  return 5;
}
static void direct_calls(void) {
  static UINT msgs[] = {WM_VSCROLL, WM_CHARTOITEM, WM_PARENTNOTIFY,
                        WM_USER + 60, WM_HSCROLL};
  int i, k;
  for (k = 0; k < 2; k++)
    for (i = 0; i < 5; i++) {
      DWORD r;
      note("%s %x", k ? "own" : "other", msgs[i]);
      r = call(fn(6374), k ? outer_obj : inner_obj, 3, msgs[i], 7, 0, 0);
      note("=%d", r);
    }
}
/* A control of the inner window that says what it is offered, and the
   direct calls that offer something. */
static DWORD offered[64], offeredvt[64];
static int accepts;
static HWND offered_window;
static BOOL __fastcall offered_notify(DWORD *self, DWORD unused, UINT msg,
                                      WPARAM w, LPARAM l, LRESULT *res) {
  note("  control offered %x %x l=%d res=%d", msg, w, l != 0, res != NULL);
  if (accepts && res) *res = 77;
  return accepts;
}
static DWORD direct_dialog[64];
static void offer_calls(void) {
  static UINT msgs[] = {WM_VSCROLL,     WM_CHARTOITEM, WM_CTLCOLORSTATIC,
                        WM_MEASUREITEM, WM_DELETEITEM, WM_COMPAREITEM,
                        WM_DRAWITEM,    WM_COMMAND,    WM_SETFOCUS,
                        WM_SYSCOMMAND};
  static WORD defaults[] = {2379, 6453, 6366, 1771};
  DWORD d[12];
  int i;
  for (accepts = 0; accepts < 2; accepts++)
    for (i = 0; i < sizeof msgs / sizeof msgs[0]; i++) {
      UINT msg = msgs[i];
      HDC dc = msg == WM_CTLCOLORSTATIC ? GetDC(top) : NULL;
      LPARAM l = p(offered_window);
      DWORD r;
      clear(d, sizeof d);
      d[0] = ODT_LISTBOX;
      d[1] = 713;
      if (msg == WM_COMPAREITEM) d[2] = p(offered_window);
      if (msg == WM_DELETEITEM) d[3] = p(offered_window);
      if (msg == WM_DRAWITEM) d[5] = p(offered_window);
      if (msg == WM_MEASUREITEM || msg == WM_DELETEITEM ||
          msg == WM_COMPAREITEM || msg == WM_DRAWITEM)
        l = p(d);
      if (msg == WM_SETFOCUS || msg == WM_SYSCOMMAND) l = 0;
      note("accepts=%d call %x", accepts, msg);
      r = call(fn(6374), inner_obj, 3, msg, dc ? p(dc) : 7, l, 0);
      note("=%d", r);
      if (dc) ReleaseDC(top, dc);
    }
  accepts = 0;
  for (i = 0; i < 4; i++) {
    note("method %d", defaults[i]);
    note("=%d", call(fn(defaults[i]), inner_obj, i < 2 ? 0 : 2, 7, 8, 0, 0));
  }
  for (accepts = 0; accepts < 2; accepts++) {
    NMHDR h;
    LRESULT res = 0;
    h.hwndFrom = offered_window;
    h.idFrom = 713;
    h.code = 14;
    note("accepts=%d call WM_NOTIFY", accepts);
    note("=%d", call(fn(6374), inner_obj, 3, WM_NOTIFY, 713, p(&h), 0));
    note("accepts=%d OnNotify", accepts);
    note("=%d", call(fn(4837), inner_obj, 3, 713, p(&h), p(&res), 0));
  }
  accepts = 0;
  for (i = 0; i < 3; i++) {
    static UINT own[] = {WM_DESTROY, WM_SETFONT, WM_INITDIALOG};
    note("call %x", own[i]);
    note("=%d", call(fn(6374), inner_obj, 3, own[i], 7, 8, 0));
    if (!i) continue;
    note("a dialog's %x", own[i]);
    note("=%d", call(fn(6374), direct_dialog, 3, own[i], 0, 8, 0));
  }
}
/* An object that only has the handle, over a class procedure that
   returns 5. */
static HWND dialog_window;
static void attached(void) {
  static DWORD bare[64];
  WNDCLASSA wc;
  HWND w;
  note("== attached WindowProc");
  clear(&wc, sizeof wc);
  wc.lpfnWndProc = direct_proc;
  wc.hInstance = app;
  wc.lpszClassName = "Bare";
  RegisterClassA(&wc);
  w = CreateWindowA("Bare", "", WS_POPUP, 0, 0, 9, 9, NULL, NULL, app, NULL);
  /* The class procedure doesn't keep a text. */
  DefWindowProcA(w, WM_SETTEXT, 0, (LPARAM)"abc");
  call(fn(567), bare, 0, 0, 0, 0, 0);
  call(fn(1651), bare, 1, p(w), 0, 0, 0);
  note("window=%d", w != 0);
  note("WM_USER+60=%d", call(fn(6374), bare, 3, WM_USER + 60, 7, 0, 0));
  note("WM_CHARTOITEM=%d", call(fn(6374), bare, 3, WM_CHARTOITEM, 7, 0, 0));
  note("WM_GETTEXTLENGTH=%d",
       call(fn(6374), bare, 3, WM_GETTEXTLENGTH, 0, 0, 0));
  note("Default=%d", call(fn(2379), bare, 0, 0, 0, 0, 0));
  call(fn(2463), bare, 0, 0, 0, 0, 0);
  if (w) DestroyWindow(w);
}
static LRESULT __fastcall OuterProc(DWORD *self, DWORD unused, UINT msg,
                                    WPARAM w, LPARAM l) {
  note("outer WindowProc %x", msg);
  direct_calls();
  offer_calls();
  return 0;
}
static void direct(void) {
  HWND h[2];
  int i;
  note("== direct WindowProc");
  for (i = 0; i < 2; i++) {
    DWORD *obj = i ? inner_obj : outer_obj;
    h[i] = CreateWindowA("STATIC", "", WS_CHILD, 0, 0, 9, 9, top, (HMENU)712,
                         app, NULL);
    call(fn(567), obj, 0, 0, 0, 0, 0);
    call(fn(6242), obj, 1, p(h[i]), 0, 0, 0);
    obj[11] = p(direct_proc);
  }
  offered_window = CreateWindowA("STATIC", "", WS_CHILD, 0, 0, 9, 9, h[1],
                                 (HMENU)713, app, NULL);
  call(fn(567), offered, 0, 0, 0, 0, 0);
  for (i = 0; i < 48; i++) offeredvt[i] = ((DWORD *)offered[0])[i];
  offeredvt[44] = p(offered_notify);
  offered[0] = p(offeredvt);
  call(fn(6242), offered, 1, p(offered_window), 0, 0, 0);
  call(fn(324), direct_dialog, 2, 101, 0, 0, 0);
  dialog_window = CreateWindowA("STATIC", "", WS_POPUP, 0, 0, 9, 9, NULL, NULL,
                                app, NULL);
  call(fn(6242), direct_dialog, 1, p(dialog_window), 0, 0, 0);
  direct_dialog[11] = p(direct_proc);
  direct_calls();
  offer_calls();
  for (i = 0; i < 48; i++) outervt[i] = ((DWORD *)outer_obj[0])[i];
  outervt[40] = p(OuterProc);
  outer_obj[0] = p(outervt);
  SendMessageA(h[0], WM_VSCROLL, 3, 0);
  SendMessageA(h[0], WM_USER + 61, 4, 9);
  outer_obj[0] = inner_obj[0];
  call(fn(6320), offered, 0, 0, 0, 0, 0);
  attached();
  call(fn(6320), direct_dialog, 0, 0, 0, 0, 0);
  DestroyWindow(dialog_window);
  call(fn(6320), outer_obj, 0, 0, 0, 0, 0);
  call(fn(6320), inner_obj, 0, 0, 0, 0, 0);
  DestroyWindow(h[0]);
  DestroyWindow(h[1]);
}
/* UpdateData's result and last error. */
static int failing;
static void __fastcall maybe_fail(DWORD *self, DWORD unused, DWORD *dx) {
  DWORD last = GetLastError();
  note("  exchange save=%d window=%d last=%d", dx[0], dx[1] == p(self), last);
  if (failing) call(fn(2737), dx, 0, 0, 0, 0, 0);
  SetLastError(99);
}
static void updates(void) {
  static DWORD plain[64], plainvt[64];
  HWND h = CreateWindowA("STATIC", "", WS_CHILD, 0, 0, 9, 9, top, (HMENU)711,
                         app, NULL);
  int i, k;
  note("== UpdateData");
  call(fn(567), plain, 0, 0, 0, 0, 0);
  call(fn(6242), plain, 1, p(h), 0, 0, 0);
  note("slot 35 is stock=%d", ((DWORD *)plain[0])[35] == fn(2502));
  result("DoDataExchange", call(fn(2502), plain, 1, 0, 0, 0, 0) & 0);
  for (i = 0; i < 2; i++)
    result("stock exchange", call(fn(6334), plain, 1, i, 0, 0, 0));
  for (i = 0; i < 48; i++) plainvt[i] = ((DWORD *)plain[0])[i];
  plainvt[35] = p(maybe_fail);
  plain[0] = p(plainvt);
  for (k = 0; k < 2; k++) {
    failing = k;
    for (i = 0; i < 2; i++)
      result(k ? "failed exchange" : "own exchange",
             call(fn(6334), plain, 1, i, 0, 0, 0));
  }
  note("window is there=%d", IsWindow(h) != 0);
  DestroyWindow(h);
}
/* Messages that nothing takes, over a procedure that returns 5. */
static LRESULT CALLBACK five_proc(HWND h, UINT msg, WPARAM w, LPARAM l) {
  if (msg == WM_HSCROLL || msg == WM_VSCROLL || msg == WM_PARENTNOTIFY ||
      msg == WM_CHARTOITEM || msg == WM_VKEYTOITEM) {
    note("  procedure %x", msg);
    return 5;
  }
  return DefWindowProcA(h, msg, w, l);
}
static void declined(void) {
  static UINT msgs[] = {WM_HSCROLL, WM_VSCROLL, WM_PARENTNOTIFY, WM_CHARTOITEM,
                        WM_VKEYTOITEM};
  static DWORD five[64];
  WNDCLASSA wc;
  HWND h, c;
  int i, k;
  note("== declined");
  clear(&wc, sizeof wc);
  wc.lpfnWndProc = five_proc;
  wc.hInstance = app;
  wc.lpszClassName = "Five";
  RegisterClassA(&wc);
  h = CreateWindowA("Five", "", WS_POPUP, 0, 0, 90, 90, NULL, NULL, app, NULL);
  c = CreateWindowA("STATIC", "", WS_CHILD | WS_VISIBLE, 0, 0, 9, 9, h,
                    (HMENU)9, app, NULL);
  call(fn(567), five, 0, 0, 0, 0, 0);
  call(fn(6242), five, 1, p(h), 0, 0, 0);
  call(fn(567), twin[0], 0, 0, 0, 0, 0);
  for (k = 0; k < 3; k++) {
    if (k == 2) call(fn(6242), twin[0], 1, p(c), 0, 0, 0);
    note("control kind %d", k);
    for (i = 0; i < 5; i++)
      send_to("message", h, msgs[i], MAKELONG(WM_CREATE, 9), k ? p(c) : 0);
  }
  send_to("other word", h, WM_PARENTNOTIFY, MAKELONG(WM_LBUTTONDOWN, 9), 0);
  DestroyWindow(h);
}
/* The update's m_bContinueRouting after the handlers. */
static void continued(void) {
  DWORD ui[16], k;
  note("== continued");
  for (k = 0; k < 3; k++) {
    int id = k == 2 ? 703 : 701;
    clear(ui, sizeof ui);
    ui[0] = p(ui + 12);
    ui[1] = id;
    disable = k ? 4 : 5;
    ui[7] = k == 1;
    note("kind %d: OnCmdMsg=%d", k,
         call(fn(4424), window, 4, id, -1, p(ui), 0));
    note("  routing=%d", ui[7]);
  }
  disable = 0;
}
static void commands(void) {
  int i;
  note("== extended commands");
  for (i = 0; i < 2; i++) {
    returns = i ? 5 : 0;
    note("OnCmdMsg=%d", call(fn(4424), window, 4, 700, 0, 0, 0));
    send_to("menu", top, WM_COMMAND, 700, 0);
    send_to("control", top, WM_COMMAND, 700, p(other));
  }
  note("== updates");
  for (i = 0; i < 6; i++) {
    disable = i;
    note("update kind %d", i);
    send_to("menu", top, WM_COMMAND, 701, 0);
  }
  disable = 0;
  send_to("control", top, WM_COMMAND, 701, p(other));
  send_to("range", top, WM_COMMAND, 702, 0);
  send_to("range", top, WM_COMMAND, 703, 0);
  for (i = 0; i < 4; i++) {
    disable = i & 1;
    returns = i >> 1;
    send_to("override", top, WM_COMMAND, 704, 0);
  }
  send_to("unknown", top, WM_COMMAND, 705, 0);
  returns = 0;
}
static DWORD *make_late(HWND owner, int parent) {
  static DWORD fake[64];
  clear(late, sizeof late);
  call(fn(567), fake, 0, 0, 0, 0, 0);
  fake[8] = p(owner);
  call(fn(324), late, 2, 101, 0, 0, 0);
  derive(late, latevt, 54);
  dialog_map[1] = p(no_entries);
  note("create=%d", call(fn(2086), late, 2, 101, parent ? p(fake) : 0, 0, 0));
  return late;
}
/* A command of a dialog without a window goes to the application or the
   thread at once. */
static void windowless(void) {
  call(fn(324), late, 2, 101, 0, 0, 0);
  derive(late, latevt, 54);
  note("OnCmdMsg=%d", call(fn(4425), late, 4, 0x8001, 0, 0, 0));
}
static DWORD WINAPI raw_worker(void *unused) {
  note("CreateThread");
  windowless();
  tests = 2000;
  return 0;
}
static UINT __cdecl worker(void *unused) {
  int i;
  for (i = 0; thread_vt[5] == 0 && i < 200; i++) Sleep(10);
  note("worker");
  windowless();
  tests = 1000;
  return 0;
}
/* AfxBeginThread takes six arguments and is cdecl to its caller's eye:
   it pops them itself. */
static DWORD *begin(void) {
  DWORD target = fn(1105), result;
  __asm {
    push 0
    push CREATE_SUSPENDED
    push 0
    push 0
    push 0
    push offset worker
    call target
    mov result, eax
  }
  return (DWORD *)result;
}
static BOOL __fastcall init(DWORD *self) {
  MSG msg;
  int i;
  DWORD v;
  top = CreateWindowA("STATIC", "Top", WS_POPUP, 0, 0, 200, 200, NULL, NULL,
                      app, NULL);
  control = CreateWindowA("STATIC", "Child", WS_CHILD, 5, 5, 50, 20, top,
                          (HMENU)507, app, NULL);
  other = CreateWindowA("STATIC", "Other", WS_CHILD, 5, 50, 50, 20, top,
                        (HMENU)508, app, NULL);
  inner = CreateWindowA("STATIC", "Inner", WS_CHILD, 0, 0, 5, 5, control,
                        (HMENU)600, app, NULL);
  orphan = CreateWindowA("STATIC", "Owner", WS_POPUP, 0, 0, 5, 5, NULL, NULL,
                         app, NULL);
  call(fn(567), window, 0, 0, 0, 0, 0);
  call(fn(567), child, 0, 0, 0, 0, 0);
  call(fn(567), grand, 0, 0, 0, 0, 0);
  stock_map = call(fn(3402), window, 0, 0, 0, 0, 0);
  derive(window, windowvt, 48);
  windowvt[35] = p(DoDataExchange);
  derive(child, childvt, 48);
  derive(grand, grandvt, 48);
  map[0] = child_map[0] = p(window_map);
  map[1] = p(entries);
  child_map[1] = p(child_entries);
  call(fn(6242), window, 1, p(top), 0, 0, 0);
  call(fn(6242), child, 1, p(control), 0, 0, 0);
  call(fn(6242), grand, 1, p(inner), 0, 0, 0);
  reflect();
  from_parent();
  keys();
  real_list(0);
  real_list(1);
  direct();
  updates();
  same_ids();
  declined();
  continued();
  commands();
  note("== exchange");
  call(fn(324), dlg, 2, 101, 0, 0, 0);
  note("CDialog's slot 35 is stock=%d", ((DWORD *)dlg[0])[35] == fn(2502));
  derive(dlg, dlgvt, 54);
  dialog_map[0] = p(base_dialog_map);
  stock_dialog_map = fn(4234);
  dialog_map[1] = p(dialog_entries);
  dlgvt[35] = p(DoDataExchange);
  dlgvt[49] = p(OnInitDialog);
  v = call(fn(2514), dlg, 0, 0, 0, 0, 0);
  note("DoModal=%d", v);
  note("== owners");
  make_late(NULL, 0);
  send_to("no owner", (HWND)late[8], WM_COMMAND, 0x8001, 0);
  DestroyWindow((HWND)late[8]);
  make_late(orphan, 1);
  send_to("plain owner", (HWND)late[8], WM_COMMAND, 0x8001, 0);
  DestroyWindow((HWND)late[8]);
  make_late(top, 1);
  send_to("object owner", (HWND)late[8], WM_COMMAND, 0x8001, 0);
  DestroyWindow((HWND)late[8]);
  note("== thread");
  windowless();
  thread = begin();
  /* The built-in Windows' object has no methods: it gets CWinApp's. */
  for (i = 0; i < 30; i++)
    thread_vt[i] = ((DWORD *)(thread[0] ? thread[0] : object[0]))[i];
  thread_vt[5] = p(OnCmdMsg);
  thread[0] = p(thread_vt);
  tests = 500;
  note("resume=%d", ResumeThread((HANDLE)thread[11]));
  for (i = 0; i < 500 && tests != 1000; i++) {
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) DispatchMessageA(&msg);
    Sleep(10);
  }
  CreateThread(NULL, 0, raw_worker, NULL, 0, &v);
  for (i = 0; i < 500 && tests != 2000; i++) Sleep(10);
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
  methods[5] = p(OnCmdMsg);
  methods[22] = p(init);
  object[0] = p(methods);
  ((DWORD(WINAPI *)(HMODULE, DWORD, char *, DWORD))fn(1576))(app, 0, cmd, 7);
  CloseHandle(file);
  ExitProcess(0);
}
