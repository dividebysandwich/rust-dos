#include <windows.h>
#ifndef WM_CTLCOLOR
#define WM_CTLCOLOR 0x19 /* the 16-bit message, which maps still name */
#endif
/* Commands, reflected notifications and window destruction in dialogs.
   See README.md for the cases. */
static HMODULE mfc, app;
static HANDLE file;
static DWORD object[256], methods[41];
static DWORD dlg[256], dlgvt[60], outer[256], outervt[60];
static DWORD child[64], childvt[52], combo[64], combovt[60], box[256], boxvt[60];
static DWORD maps[2], base_map[2], child_maps[2], wnd_maps[2], box_maps[2];
static DWORD frame[64], framevt[52];
static DWORD app_hit, outer_hit, notify_hit, brush_out, command_mode;
static DWORD ctl_mode, parent_ctl, modal_on;
static HWND button, target;
static HBRUSH red, blue;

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
/* Calls a thiscall method and checks that it pops its arguments. */
static DWORD call(DWORD target, void *self, int argc, DWORD a, DWORD b,
                  DWORD c, DWORD d) {
  DWORD v[4], i, before, after, result;
  v[0] = a; v[1] = b; v[2] = c; v[3] = d;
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

static char *who(void *self) {
  if (self == dlg) return "dialog";
  if (self == outer) return "owner";
  if (self == object) return "app";
  if (self == child) return "child";
  if (self == combo) return "combo";
  if (self == box) return "modal";
  return "other";
}

/* Message maps. */
static DWORD __fastcall get_map(DWORD *self) { return p(maps); }
static DWORD __fastcall get_child_map(DWORD *self) { return p(child_maps); }
static DWORD __fastcall get_box_map(DWORD *self) { return p(box_maps); }
static DWORD WINAPI base(void) { return p(base_map); }
static DWORD WINAPI dialog_map(void) { return fn(4234); }
static DWORD WINAPI window_map(void) { return fn(4275); }
static void __fastcall click(DWORD *self) { note("  %s click", who(self)); }
static void __fastcall range(DWORD *self, DWORD unused, UINT id) {
  note("  %s range %x", who(self), id);
}
static void __fastcall reflected(DWORD *self) {
  note("  %s reflected", who(self));
}
static BOOL __fastcall reflected_ex(DWORD *self) {
  note("  %s reflected ex", who(self));
  return notify_hit;
}
/* ON_WM_CTLCOLOR_REFLECT: a CDC and the kind of control. */
static HBRUSH __fastcall own_color(DWORD *self, DWORD unused, DWORD *dc,
                                   UINT kind) {
  note("  %s own color dc=%d kind=%d", who(self), dc && dc[1] != 0, kind);
  return ctl_mode == 1 ? red : NULL;
}
/* ON_WM_CTLCOLOR: a CDC, a CWnd and the kind of control. */
static HBRUSH __fastcall parent_color(DWORD *self, DWORD unused, DWORD *dc,
                                      DWORD *wnd, UINT kind) {
  DWORD r;
  if (!parent_ctl) return (HBRUSH)call(fn(4476), self, 3, p(dc), p(wnd), kind, 0);
  note("  %s color dc=%d wnd=%s kind=%d", who(self), dc && dc[1] != 0,
       who(wnd), kind);
  r = call(fn(4476), self, 3, p(dc), p(wnd), kind, 0);
  note("  base brush=%d", r == p(red) ? 1 : r == p(blue) ? 2 : r ? 3 : 0);
  return parent_ctl == 2 ? blue : (HBRUSH)r;
}
static BOOL __fastcall erase(DWORD *self, DWORD unused, DWORD *dc) {
  if (modal_on == 1) {
    note("  modal erase dc=%d", dc && dc[1] != 0);
    modal_on = 2;
  }
  return TRUE;
}
static LRESULT __fastcall private_message(DWORD *self, DWORD unused, WPARAM w,
                                          LPARAM l) {
  note("  %s private %d %d", who(self), w, l);
  return 77;
}
/* One handler for each signature the game's maps use. */
static LRESULT __fastcall sig13(DWORD *self, DWORD unused, DWORD a) {
  note("  sig 13: %x", a);
  return 91;
}
static LRESULT __fastcall sig18(DWORD *self, DWORD unused, DWORD a, DWORD b) {
  note("  sig 18: %x %x", a, b);
  return 91;
}
static LRESULT __fastcall sig32(DWORD *self, DWORD unused, DWORD a, DWORD b) {
  note("  sig 32: %x %x", a, b);
  return 91;
}
static LRESULT __fastcall sig33(DWORD *self, DWORD unused, DWORD a, DWORD b) {
  note("  sig 33: %x %x", a, b);
  return 91;
}
static LRESULT __fastcall sig35(DWORD *self) {
  note("  sig 35");
  return 91;
}
static LRESULT __fastcall sig42(DWORD *self, DWORD unused, DWORD a) {
  note("  sig 42: %x", a);
  return 91;
}
/* ON_MESSAGE for one of the Win32 color messages. */
static LRESULT __fastcall exact(DWORD *self, DWORD unused, WPARAM w, LPARAM l) {
  note("  exact color");
  return (LRESULT)blue;
}
static DWORD own[][6] = {
    {WM_COMMAND, 0, 507, 507, 12, p(click)},
    {WM_COMMAND, 0, 0x7ffe, 0x7ffe, 12, p(click)},
    {WM_CTLCOLOR, 0, 0, 0, 4, p(parent_color)},
    {WM_USER + 13, 0, 0, 0, 13, p(sig13)},
    {WM_USER + 18, 0, 0, 0, 18, p(sig18)},
    {WM_USER + 32, 0, 0, 0, 32, p(sig32)},
    {WM_USER + 33, 0, 0, 0, 33, p(sig33)},
    {WM_USER + 35, 0, 0, 0, 35, p(sig35)},
    {WM_USER + 42, 0, 0, 0, 42, p(sig42)},
    {WM_CTLCOLOREDIT, 0, 0, 0, 10, p(exact)},
    {0}};
static DWORD inherited[][6] = {{WM_COMMAND, 0, 520, 523, 13, p(range)},
                               {WM_CTLCOLORBTN, 0, 0, 0, 10, p(exact)},
                               {0}};
static DWORD child_own[][6] = {
    {0xBC00 + WM_COMMAND, BN_DOUBLECLICKED, 0, 0, 12, p(reflected)},
    {0xBC00 + WM_COMMAND, BN_PAINT, 0, 0, 35, p(reflected_ex)},
    {0xBC00 + WM_CTLCOLOR, 0, 0, 0, 5, p(own_color)},
    {0}};
static DWORD box_own[][6] = {
    {WM_ERASEBKGND, 0, 0, 0, 1, p(erase)},
    {WM_USER + 9, 0, 0, 0, 10, p(private_message)},
    {WM_COMMAND, 0, 507, 507, 12, p(click)},
    {0}};

/* Overrides. */
static DWORD __fastcall forward(DWORD *self, DWORD unused, DWORD id,
                                DWORD code, DWORD extra, DWORD info) {
  note("  %s OnCmdMsg id=%x code=%x extra=%d info=%d", who(self), id, code,
       extra != 0, info != 0);
  if (self == outer) return outer_hit;
  if (self == object) return app_hit;
  if (self == child) return call(fn(4424), self, 4, id, code, extra, info);
  return call(fn(4425), self, 4, id, code, extra, info);
}
static DWORD __fastcall on_command(DWORD *self, DWORD unused, WPARAM w,
                                   LPARAM l) {
  DWORD r;
  note("  %s OnCommand %x from=%d", who(self), w, l != 0);
  if (command_mode == 1) return TRUE;
  r = call(fn(4441), self, 2, w, l, 0, 0);
  note("  base OnCommand=%d", r);
  return r;
}
static DWORD __fastcall on_notify(DWORD *self, DWORD unused, UINT msg,
                                  WPARAM w, LPARAM l, LRESULT *result) {
  DWORD r;
  if (msg != WM_COMMAND && msg != WM_CTLCOLORSTATIC &&
      msg != WM_MEASUREITEM && msg != WM_DRAWITEM && msg != WM_COMPAREITEM &&
      msg != WM_DELETEITEM)
    return call(fn(4407), self, 4, msg, w, l, p(result));
  note("  %s OnChildNotify %x result=%d", who(self), msg, result != NULL);
  if (notify_hit == 2) {
    if (result) *result = p(blue);
    return TRUE;
  }
  r = call(fn(4407), self, 4, msg, w, l, p(result));
  note("  base OnChildNotify=%d", r);
  return r;
}
static void __fastcall post_destroy(DWORD *self) {
  note("  %s PostNcDestroy hwnd=%d", who(self), self[8] != 0);
  call(fn(5241), self, 0, 0, 0, 0, 0);
}
static LRESULT __fastcall window_proc(DWORD *self, DWORD unused, UINT msg,
                                      WPARAM w, LPARAM l) {
  DWORD r;
  if (msg == WM_DESTROY || msg == WM_NCDESTROY)
    note("  %s before %x hwnd=%d", who(self), msg, self[8] != 0);
  r = call(fn(6374), self, 3, msg, w, l, 0);
  if (msg == WM_DESTROY || msg == WM_NCDESTROY)
    note("  %s after %x hwnd=%d", who(self), msg, self[8] != 0);
  return r;
}
/* CComboBox's owner-draw methods, slots 48 to 51. */
#define ITEM(name)                                                      \
  static DWORD __fastcall name(DWORD *self, DWORD unused, DWORD item) { \
    note("  " #name " %x", item);                                       \
    return 55;                                                          \
  }
ITEM(DrawItem)
ITEM(MeasureItem)
ITEM(CompareItem)
ITEM(DeleteItem)
static int __fastcall VKeyToItem(DWORD *self, DWORD unused, UINT key,
                                 UINT index) {
  note("  VKeyToItem %x %x", key, index);
  return 56;
}
static int __fastcall CharToItem(DWORD *self, DWORD unused, UINT key,
                                 UINT index) {
  note("  CharToItem %x %x", key, index);
  return 57;
}

static void clear(void *data, int size) {
  volatile char *at = data;
  while (size--) *at++ = 0;
}
static void copy(DWORD *data, DWORD *vt, int n) {
  int i;
  for (i = 0; i < n; i++) vt[i] = ((DWORD *)data[0])[i];
}
static HWND open_dialog(DWORD *data, DWORD *vt, DWORD *owner) {
  call(fn(324), data, 2, 101, p(owner), 0, 0);
  copy(data, vt, 54);
  vt[5] = p(forward);
  if (data == dlg) {
    vt[12] = p(get_map);
    vt[32] = p(on_command);
    vt[40] = p(window_proc);
    vt[43] = p(post_destroy);
  }
  data[0] = p(vt);
  if (!call(fn(2086), data, 2, 101, p(owner), 0, 0) || !data[8]) {
    note("no dialog");
    ExitProcess(5);
  }
  return (HWND)data[8];
}
static void direct(DWORD id, DWORD code, int query) {
  DWORD info[2] = {0, 0}, r;
  note("direct id=%x code=%x query=%d", id, code, query);
  SetLastError(4242);
  r = call(fn(4425), dlg, 4, id, code, 0, query ? p(info) : 0);
  note("return=%d info=%d last=%d", r, info[0] == p(dlg), GetLastError());
}
static void dispatch(char *name, UINT msg, WPARAM w, LPARAM l) {
  LRESULT r;
  note("%s", name);
  r = SendMessageA(target ? target : (HWND)dlg[8], msg, w, l);
  if (msg == WM_CTLCOLORSTATIC || r == (LRESULT)blue || r == (LRESULT)red)
    r = r == (LRESULT)red ? 1 : r == (LRESULT)blue ? 2 : r ? 3 : 0;
  note("result=%d", r);
}

static BOOL __fastcall box_init(DWORD *self) {
  HWND h = (HWND)self[8];
  note("  modal init permanent=%d", call(fn(2864), self, 1, p(h), 0, 0, 0) == p(self));
  note("  private returns %d", SendMessageA(h, WM_USER + 9, 5, 6));
  SendMessageA(h, WM_COMMAND, 507, 0);
  SendMessageA(h, WM_COMMAND, 600, 0);
  modal_on = 1;
  SendMessageA(h, WM_ERASEBKGND, p(GetDC(h)), 0);
  PostMessageA(h, WM_COMMAND, IDCANCEL, 0);
  return TRUE;
}

static DWORD app_map[2], no_entries[6];
static DWORD WINAPI app_base(void) { return fn(4274); }
static DWORD __fastcall get_app_map(DWORD *self) { return p(app_map); }
static int ordinal(DWORD f) {
  int i;
  if (!f) return 0;
  for (i = 256; i < 6900; i++)
    if ((DWORD)GetProcAddress(mfc, MAKEINTRESOURCEA(i)) == f) return i;
  return -1;
}

static LRESULT __fastcall MainProc(DWORD *self, DWORD unused, UINT msg,
                                   WPARAM w, LPARAM l) {
  if (msg == WM_CLOSE) {
    note("  main window %x %x %x sent=%d", msg, w, l, InSendMessage());
    return 0;
  }
  return call(fn(6374), self, 3, msg, w, l, 0);
}

static BOOL __fastcall init(DWORD *self) {
  static WORD ids[] = {0x7ffe, 0x7fff, 0x8000, 0x8001, 0xdfff, 0xe000,
                       0xefff, 0xf000, 0xffff};
  DWORD i, k, r, result, saved, stock_map, *entry;
  HWND h, other;
  HDC dc;
  MEASUREITEMSTRUCT mis;

  maps[0] = p(base);
  base_map[0] = p(dialog_map);
  base_map[1] = p(inherited);
  maps[1] = p(own);
  child_maps[0] = p(window_map);
  child_maps[1] = p(child_own);
  box_maps[0] = p(dialog_map);
  box_maps[1] = p(box_own);
  stock_map = methods[12];
  methods[5] = p(forward);
  red = CreateSolidBrush(RGB(255, 0, 0));
  blue = CreateSolidBrush(RGB(0, 0, 255));
  open_dialog(outer, outervt, NULL);
  h = open_dialog(dlg, dlgvt, outer);

  note("== routing");
  for (i = 0; i < 9; i++) direct(ids[i], 0, 0);
  direct(0x8001, 0xffffffff, 0);
  direct(0x8001, 1, 0);
  direct(0x8001, WM_COMMAND << 16, 0);
  direct(507, 0xffffffff, 0);
  direct(507, 0, 1);
  outer_hit = 7;
  direct(0x8001, 0, 1);
  outer_hit = 0;
  app_hit = 9;
  direct(0x8001, 0, 0);
  app_hit = 0;

  note("== commands");
  button = CreateWindowA("BUTTON", "Test", WS_CHILD | BS_PUSHBUTTON, 2, 2, 70,
                         20, h, (HMENU)507, app, NULL);
  other = CreateWindowA("STATIC", "Other", WS_CHILD, 2, 30, 70, 20, h,
                        (HMENU)508, app, NULL);
  dispatch("unmapped click", WM_COMMAND, 507, p(button));
  call(fn(567), child, 0, 0, 0, 0, 0);
  copy(child, childvt, 48);
  childvt[5] = p(forward);
  childvt[12] = p(get_child_map);
  childvt[43] = p(post_destroy);
  childvt[44] = p(on_notify);
  childvt[40] = p(window_proc);
  child[0] = p(childvt);
  note("subclass=%d", call(fn(6242), child, 1, p(button), 0, 0, 0));
  dispatch("click", WM_COMMAND, 507, p(button));
  dispatch("reflected", WM_COMMAND, MAKEWPARAM(507, BN_DOUBLECLICKED), p(button));
  notify_hit = 0;
  dispatch("reflected ex no", WM_COMMAND, MAKEWPARAM(507, BN_PAINT), p(button));
  notify_hit = 1;
  dispatch("reflected ex yes", WM_COMMAND, MAKEWPARAM(507, BN_PAINT), p(button));
  notify_hit = 2;
  dispatch("child takes it", WM_COMMAND, 507, p(button));
  notify_hit = 0;
  dispatch("zero id", WM_COMMAND, 0, p(button));
  dispatch("menu", WM_COMMAND, 507, 0);
  dispatch("menu zero id", WM_COMMAND, 0, 0);
  dispatch("missing", WM_COMMAND, 600, p(other));
  command_mode = 1;
  dispatch("override takes it", WM_COMMAND, 507, p(button));
  command_mode = 0;

  note("== colors");
  dc = GetDC(button);
  for (parent_ctl = 0; parent_ctl < 3; parent_ctl++)
    for (ctl_mode = 0; ctl_mode < 2; ctl_mode++)
      dispatch("color", WM_CTLCOLORSTATIC, p(dc), p(button));
  parent_ctl = 1;
  dispatch("color unmapped", WM_CTLCOLORSTATIC, p(dc), p(other));
  notify_hit = 2;
  dispatch("child color", WM_CTLCOLORSTATIC, p(dc), p(button));
  notify_hit = 0;
  parent_ctl = 0;
  own[2][0] = 0x7fff; /* the dialog's own entry no longer matches */
  ctl_mode = 1;
  dispatch("no entry", WM_CTLCOLORSTATIC, p(dc), p(button));
  /* Entries for the message itself beside ON_WM_CTLCOLOR. MFC caches its
     lookups, so these messages are sent once, with the maps unchanged. */
  own[2][0] = WM_CTLCOLOR;
  parent_ctl = 1;
  dispatch("exact in the same map", WM_CTLCOLOREDIT, p(dc), p(button));
  dispatch("exact in the base map", WM_CTLCOLORBTN, p(dc), p(button));
  dispatch("no exact entry", WM_CTLCOLORLISTBOX, p(dc), p(button));
  parent_ctl = 0;
  ReleaseDC(button, dc);

  note("== measure");
  mis.CtlType = ODT_BUTTON;
  mis.CtlID = 507;
  mis.itemID = 0;
  mis.itemWidth = mis.itemHeight = 0;
  mis.itemData = 0;
  dispatch("measure", WM_MEASUREITEM, 507, p(&mis));
  notify_hit = 2;
  dispatch("measure taken", WM_MEASUREITEM, 507, p(&mis));
  notify_hit = 0;
  mis.CtlID = 508;
  dispatch("measure unmapped", WM_MEASUREITEM, 508, p(&mis));

  note("== items");
  for (i = 0; i < 7; i++) {
    static UINT types[] = {ODT_MENU, ODT_LISTBOX, ODT_COMBOBOX, ODT_BUTTON,
                           ODT_STATIC, 100, 102};
    DRAWITEMSTRUCT draw;
    int taken;
    for (taken = 0; taken < 2; taken++) {
      clear(&draw, sizeof draw);
      draw.CtlType = types[i];
      draw.CtlID = 507;
      /* A menu's request has a menu in place of the window. */
      draw.hwndItem = i ? button : (HWND)CreatePopupMenu();
      notify_hit = taken * 2;
      note("type %d", types[i]);
      dispatch("draw", WM_DRAWITEM, 507, p(&draw));
    }
  }
  for (i = 0; i < 6; i++) {
    COMPAREITEMSTRUCT compare;
    DELETEITEMSTRUCT gone;
    clear(&compare, sizeof compare);
    clear(&gone, sizeof gone);
    compare.CtlType = gone.CtlType = i & 1 ? ODT_LISTBOX : ODT_COMBOBOX;
    compare.CtlID = gone.CtlID = 507;
    compare.hwndItem = gone.hwndItem = i < 4 ? button : other;
    notify_hit = i & 2;
    dispatch("compare", WM_COMPAREITEM, 507, p(&compare));
    dispatch("delete", WM_DELETEITEM, 507, p(&gone));
  }
  notify_hit = 0;

  /* The same requests to an ordinary window's CWnd. */
  note("== plain parent");
  target = CreateWindowA("STATIC", "Plain", WS_POPUP, 0, 0, 90, 90, NULL, NULL,
                         app, NULL);
  call(fn(567), frame, 0, 0, 0, 0, 0);
  copy(frame, framevt, 48);
  frame[0] = p(framevt);
  note("subclass=%d", call(fn(6242), frame, 1, p(target), 0, 0, 0));
  for (i = 0; i < 2; i++) {
    DRAWITEMSTRUCT draw;
    COMPAREITEMSTRUCT compare;
    DELETEITEMSTRUCT gone;
    clear(&draw, sizeof draw);
    clear(&compare, sizeof compare);
    clear(&gone, sizeof gone);
    draw.CtlType = compare.CtlType = gone.CtlType = ODT_COMBOBOX;
    draw.CtlID = compare.CtlID = gone.CtlID = 507;
    draw.hwndItem = compare.hwndItem = gone.hwndItem = button;
    notify_hit = i * 2;
    dispatch("draw", WM_DRAWITEM, 507, p(&draw));
    dispatch("compare", WM_COMPAREITEM, 507, p(&compare));
    dispatch("delete", WM_DELETEITEM, 507, p(&gone));
    dc = GetDC(button);
    ctl_mode = 0;
    dispatch("color", WM_CTLCOLORSTATIC, p(dc), p(button));
    ReleaseDC(button, dc);
  }
  notify_hit = 0;
  call(fn(2446), frame, 0, 0, 0, 0, 0);
  target = NULL;

  note("== signatures");
  dispatch("13", WM_USER + 13, 0x12345, 0x67890);
  dispatch("18", WM_USER + 18, 0x12345, 0x67890);
  dispatch("32", WM_USER + 32, 0x12345, 0x67890);
  dispatch("33", WM_USER + 33, 0x12345, 0x67890);
  dispatch("35", WM_USER + 35, 0x12345, 0x67890);
  dispatch("42", WM_USER + 42, 0x12345, 0x67890);

  /* Slots a program calls through a stock object. */
  note("slots create=%d destroy=%d", dlgvt[23] == fn(2124),
       dlgvt[24] == fn(2446));
  /* A control without a map of its own has CWnd's. */
  call(fn(567), combo, 0, 0, 0, 0, 0);
  r = call(fn(3402), combo, 0, 0, 0, 0, 0);
  note("CWnd map slot=%d map=%d", ((DWORD *)combo[0])[12] == fn(3402),
       r == fn(4275));

  note("== combo");
  call(fn(567), combo, 0, 0, 0, 0, 0);
  copy(combo, combovt, 48);
  combovt[12] = p(get_child_map);
  combovt[48] = p(DrawItem);
  combovt[49] = p(MeasureItem);
  combovt[50] = p(CompareItem);
  combovt[51] = p(DeleteItem);
  combo[0] = p(combovt);
  for (i = 0; i < 5; i++) {
    static UINT msgs[] = {WM_DRAWITEM, WM_MEASUREITEM, WM_COMPAREITEM,
                          WM_DELETEITEM, WM_VKEYTOITEM};
    result = 83;
    r = call(fn(4398), combo, 4, msgs[i], 3, 0x1234, p(&result));
    note("notify %x=%d result=%d", msgs[i], r, result);
  }

  /* The other stock classes that a program can build without a call to
     MFC42's constructor. */
  note("== other controls");
  for (i = 0; i < 6; i++) {
    static WORD ords[] = {4401, 4399, 4400, 4402, 4405, 4406};
    static UINT msgs[] = {WM_DRAWITEM,    WM_MEASUREITEM, WM_COMPAREITEM,
                          WM_DELETEITEM,  WM_VKEYTOITEM,  WM_CHARTOITEM,
                          WM_COMMAND,     WM_CTLCOLORLISTBOX, WM_NOTIFY,
                          WM_HSCROLL,     WM_PARENTNOTIFY};
    int m;
    call(fn(567), combo, 0, 0, 0, 0, 0);
    copy(combo, combovt, 48);
    combovt[12] = p(get_child_map);
    combovt[48] = p(DrawItem);
    combovt[49] = p(MeasureItem);
    combovt[50] = p(CompareItem);
    combovt[51] = p(DeleteItem);
    combovt[52] = p(VKeyToItem);
    combovt[53] = p(CharToItem);
    combo[0] = p(combovt);
    note("ordinal %d", ords[i]);
    ctl_mode = 1;
    for (m = 0; m < 11; m++) {
      NMHDR header;
      DWORD wp = 0x340012, lp = 0x1234;
      dc = GetDC(NULL);
      if (msgs[m] == WM_NOTIFY) lp = p(&header);
      if (msgs[m] == WM_CTLCOLORLISTBOX) wp = p(dc);
      header.hwndFrom = button;
      header.idFrom = 507;
      header.code = 5;
      result = 83;
      SetLastError(4242);
      r = call(fn(ords[i]), combo, 4, msgs[m], wp, lp, p(&result));
      note("notify %x=%d result=%d last=%d", msgs[m], r,
           result == p(red) ? 1 : result == p(blue) ? 2 : result,
           GetLastError());
      ReleaseDC(NULL, dc);
    }
  }

  /* The stock methods those slots hold when a program has none. */
  note("== stock items");
  for (i = 0; i < 13; i++) {
    static WORD ords[] = {2578, 4218, 2023, 2411, 2581, 4219, 2024,
                          2413, 2575, 2580, 2582, 2586, 2587};
    DRAWITEMSTRUCT item;
    int n, same = 1;
    for (n = 0; n < sizeof item / 4; n++) ((DWORD *)&item)[n] = 0x1000 + n;
    SetLastError(4242);
    r = call(fn(ords[i]), combo, 1, p(&item), 0, 0, 0);
    result = GetLastError();
    for (n = 0; n < sizeof item / 4; n++)
      if (((DWORD *)&item)[n] != 0x1000 + n) same = 0;
    /* CompareItem alone returns something. */
    if (ords[i] == 2023 || ords[i] == 2024) note("compares %d", r);
    note("stock %d same=%d last=%d", ords[i], same, result);
  }

  /* Commands that reach an application with MFC42's own OnCmdMsg. A query
     finds the handler without a call. */
  note("== application");
  app_map[0] = p(app_base);
  app_map[1] = p(no_entries);
  r = call(stock_map, object, 0, 0, 0, 0, 0);
  note("stock slot=%d map=%d", stock_map == fn(3401), r == fn(4274));
  entry = (DWORD *)((DWORD *)fn(4274))[1];
  for (i = 0; i < 16 && entry[4]; i++, entry += 6)
    note("  entry %x %x %x %x %d #%d", entry[0], entry[1], entry[2], entry[3],
         entry[4], ordinal(entry[5]));
  methods[5] = fn(4424);
  for (k = 0; k < 2; k++) {
    methods[12] = k ? p(get_app_map) : stock_map;
    for (i = 0; i < 7; i++) {
      static DWORD ids[] = {0x8001, 0xe100, 0xe110, 0xe11f, 0xe120, 0xe141,
                            0xefff};
      DWORD info[2], last;
      info[0] = info[1] = 0;
      SetLastError(4242);
      r = call(fn(4425), dlg, 4, ids[i], 0, 0, p(info));
      last = GetLastError();
      note("query %x=%d app=%d #%d last=%d", ids[i], r, info[0] == p(object),
           ordinal(info[1]), last);
    }
    note("plain 8001=%d", call(fn(4425), dlg, 4, 0x8001, 0, 0, 0));
  }
  /* ID_APP_EXIT, with a main window (m_pMainWnd). */
  target = CreateWindowA("STATIC", "Main", WS_POPUP, 0, 0, 90, 90, NULL, NULL,
                         app, NULL);
  call(fn(567), frame, 0, 0, 0, 0, 0);
  copy(frame, framevt, 48);
  framevt[40] = p(MainProc);
  frame[0] = p(framevt);
  call(fn(6242), frame, 1, p(target), 0, 0, 0);
  saved = object[8];
  object[8] = p(frame);
  SetLastError(4242);
  r = call(fn(4425), dlg, 4, 0xe141, 0, 0, 0);
  k = GetLastError();
  note("exit=%d last=%d alive=%d", r, k, IsWindow(target) != 0);
  object[8] = saved;
  call(fn(2446), frame, 0, 0, 0, 0, 0);
  target = NULL;
  methods[5] = p(forward);
  methods[12] = stock_map;

  note("== destroy");
  call(fn(2446), dlg, 0, 0, 0, 0, 0);
  note("fields dialog=%d child=%d", dlg[8] != 0, child[8] != 0);
  call(fn(641), dlg, 0, 0, 0, 0, 0);
  call(fn(2446), outer, 0, 0, 0, 0, 0);
  call(fn(641), outer, 0, 0, 0, 0, 0);

  note("== modal");
  call(fn(324), box, 2, 101, 0, 0, 0);
  copy(box, boxvt, 54);
  boxvt[12] = p(get_box_map);
  boxvt[32] = p(on_command);
  boxvt[43] = p(post_destroy);
  boxvt[49] = p(box_init);
  box[0] = p(boxvt);
  note("modal=%d", call(fn(2514), box, 0, 0, 0, 0, 0));
  note("field=%d", box[8] != 0);
  call(fn(641), box, 0, 0, 0, 0, 0);
  note("done");
  return FALSE;
}
void start(void) {
  DWORD i, n;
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
