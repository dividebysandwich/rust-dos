#include <windows.h>
/* CWnd, CComboBox, CPen and CDC methods that a dialog's page calls.
   See README.md for the cases. */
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
                  DWORD c) {
  DWORD v[3], before, after, result;
  v[0] = a; v[1] = b; v[2] = c;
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
static DWORD virt(DWORD *self, int slot) { return ((DWORD *)self[0])[slot]; }

/* 1 or 2: write a letter and return 0 or 1. */
static int own_text;
static LRESULT CALLBACK proc(HWND h, UINT msg, WPARAM w, LPARAM l) {
  if (msg == WM_STYLECHANGING || msg == WM_STYLECHANGED)
    note("  %x index=%d old=%x new=%x", msg, w, ((STYLESTRUCT *)l)->styleOld,
         ((STYLESTRUCT *)l)->styleNew);
  if (msg == WM_GETTEXT) {
    note("  WM_GETTEXT size=%d buffer=%d first=%d", w, l != 0,
         l ? *(char *)l : -1);
    /* The program's own answer, without a NUL. */
    if (own_text) {
      *(char *)l = 'X';
      return own_text - 1;
    }
  }
  if (msg == WM_WINDOWPOSCHANGING)
    note("  position flags=%x", ((WINDOWPOS *)l)->flags);
  return DefWindowProcA(h, msg, w, l);
}
static HWND make(char *name, DWORD style, int id) {
  return CreateWindowA(name, "Caption text", WS_CHILD | style, 5, 5, 120, 90,
                       top, (HMENU)id, app, NULL);
}
static void styles(void) {
  DWORD wnd[64], r;
  HWND h = make("StyleTest", 0, 1);
  note("== styles");
  call(fn(567), wnd, 0, 0, 0, 0);
  wnd[8] = p(h);
#define STYLE(a, b, f)                                                    \
  r = call(fn(4284), wnd, 3, a, b, f);                                    \
  note("modify %x %x %x=%d last=%d style=%x", a, b, f, r, GetLastError(), \
       GetWindowLongA(h, GWL_STYLE));
  STYLE(0, WS_CLIPSIBLINGS, 0)
  STYLE(0, WS_TABSTOP, 0)
  STYLE(0, WS_TABSTOP, 0)
  STYLE(WS_TABSTOP, WS_GROUP, 0)
  STYLE(WS_GROUP, WS_GROUP, 0)
  STYLE(WS_GROUP, 0, SWP_FRAMECHANGED)
  STYLE(WS_GROUP, 0, SWP_FRAMECHANGED)
  result("enabled", call(fn(4123), wnd, 0, 0, 0, 0));
  EnableWindow(h, FALSE);
  result("disabled", call(fn(4123), wnd, 0, 0, 0, 0));
  wnd[8] = 0;
  call(fn(692), wnd, 0, 0, 0, 0);
  DestroyWindow(h);
}
/* GetWindowTextA on a window of another process, this program started
   again with an argument. */
static void other_process(void) {
  static int counts[] = {5, 1, 0, -1, 0x10000, 0x10005};
  static STARTUPINFOA si;
  PROCESS_INFORMATION pi;
  char path[MAX_PATH + 8], buffer[40];
  HWND w = NULL;
  int i, r;
  GetModuleFileNameA(NULL, path, MAX_PATH);
  lstrcatA(path, " child");
  si.cb = sizeof si;
  r = CreateProcessA(NULL, path, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi);
  for (i = 0; r && !w && i < 500; i++) {
    Sleep(10);
    w = FindWindowA("STATIC", "Other process");
  }
  note("other process=%d", w != NULL);
  for (i = 0; w && i < 6; i++) {
    lstrcpyA(buffer, "untouched");
    r = GetWindowTextA(w, buffer, counts[i]);
    note("  %d=%d [%s]", counts[i], r, buffer);
  }
  if (w) PostMessageA(w, WM_QUIT, 0, 0);
}
static void texts(void) {
  DWORD wnd[64], text, r, last;
  char buffer[40];
  int i;
  HWND h = make("STATIC", 0, 2);
  static int sizes[] = {40, 8, 1, 0};
  note("== texts");
  call(fn(567), wnd, 0, 0, 0, 0);
  wnd[8] = p(h);
  for (i = 0; i < 4; i++) {
    lstrcpyA(buffer, "untouched");
    r = call(fn(3873), wnd, 2, p(buffer), sizes[i], 0);
    note("text %d=%d [%s] last=%d", sizes[i], r, buffer, GetLastError());
    lstrcpyA(buffer, "untouched");
    r = GetWindowTextA(h, buffer, sizes[i]);
    note("  USER32 %d=%d [%s]", sizes[i], r, buffer);
  }
  /* USER32's GetWindowTextA alone: a window of another class, one that
     is gone, a negative size, and two above 16 bits. */
  for (i = 0; i < 15; i++) {
    static char *kinds[] = {"STATIC", "own class", "destroyed"};
    static int counts[] = {5, 0, -1, 0x10000, 0x10005};
    HWND w = i / 5 == 0 ? h : make("StyleTest", 0, 4);
    if (i / 5 == 2) DestroyWindow(w);
    lstrcpyA(buffer, "untouched");
    r = GetWindowTextA(w, buffer, counts[i % 5]);
    note("  %s %d=%d [%s]", kinds[i / 5], counts[i % 5], r, buffer);
    if (i / 5 == 1) DestroyWindow(w);
  }
  /* The same sizes sent as WM_GETTEXT, a window with its own answer, and
     InternalGetWindowText. */
  for (i = 0; i < 4; i++) {
    HWND w = i & 1 ? make("StyleTest", 0, 4) : h;
    lstrcpyA(buffer, "untouched");
    r = SendMessageA(w, WM_GETTEXT, i < 2 ? 0 : 5, p(buffer));
    note("  sent %d %d=%d [%s]", i & 1, i < 2 ? 0 : 5, r, buffer);
    if (i & 1) DestroyWindow(w);
  }
  for (i = 0; i < 6; i++) {
    static int counts[] = {5, 1, 0, 5, 1, 0};
    HWND w = make("StyleTest", 0, 4);
    lstrcpyA(buffer, "untouched");
    own_text = i < 3 ? 2 : 1;
    r = GetWindowTextA(w, buffer, counts[i]);
    note("  own answer %d=%d [%s]", counts[i], r, buffer);
    own_text = 0;
    DestroyWindow(w);
  }
  own_text = 0;
  {
    int(WINAPI * internal)(HWND, char *, int) =
        (void *)GetProcAddress(GetModuleHandleA("USER32"), "InternalGetWindowText");
    static int counts[] = {5, 1, 0, -1, 0x10000, 0x10005};
    note("InternalGetWindowText=%d", internal != NULL);
    for (i = 0; internal && i < 6; i++) {
      lstrcpyA(buffer, "untouched");
      SetLastError(4242);
      r = internal(h, buffer, counts[i]);
      last = GetLastError();
      note("  %d=%d [%s] last=%d", counts[i], r, buffer, last);
    }
  }
  other_process();
  DestroyWindow(h);
  h = make("COMBOBOX", CBS_DROPDOWNLIST, 3);
  SendMessageA(h, CB_ADDSTRING, 0, p("first"));
  SendMessageA(h, CB_ADDSTRING, 0, p(""));
  SendMessageA(h, CB_ADDSTRING, 0, p("third entry"));
  wnd[8] = p(h);
  call(fn(540), &text, 0, 0, 0, 0);
  for (i = 0; i < 3; i++) {
    call(fn(860), &text, 1, p("before"), 0, 0);
    r = call(fn(3317), wnd, 2, i, p(&text), 0);
    note("item %d [%s] length=%d last=%d", i, (char *)text, ((int *)text)[-2],
         GetLastError());
  }
  call(fn(800), &text, 0, 0, 0, 0);
  wnd[8] = 0;
  call(fn(692), wnd, 0, 0, 0, 0);
  DestroyWindow(h);
}
static void pens(void) {
  DWORD pen[4], dc[8], brush[4], font[4], old, r, i;
  static DWORD cases[][3] = {{PS_SOLID, 1, 0}, {PS_DOT, 0, 0x112233},
                             {PS_NULL, 3, 0x445566}};
  LOGPEN log;
  HDC draw = CreateCompatibleDC(NULL), attr = CreateCompatibleDC(NULL);
  HGDIOBJ handle, stock;
  note("== pens");
  for (i = 0; i < 3; i++) {
    r = call(fn(472), pen, 3, cases[i][0], cases[i][1], cases[i][2]);
    note("pen this=%d last=%d", r == p(pen), GetLastError());
    GetObjectA((HGDIOBJ)pen[1], sizeof log, &log);
    note("style=%d width=%d color=%x", log.lopnStyle, log.lopnWidth.x,
         log.lopnColor);
    handle = (HGDIOBJ)pen[1];
    r = call(virt(pen, 1), pen, 1, 0, 0, 0);
    note("deleted this=%d gone=%d", r == p(pen), GetObjectType(handle) == 0);
  }
  note("== selections");
  call(fn(323), dc, 0, 0, 0, 0);
  dc[1] = p(draw);
  dc[2] = p(attr);
  note("slots stock=%d font=%d", virt(dc, 11) == fn(5794),
       virt(dc, 12) == fn(5789));
  note("slots back=%d text=%d", virt(dc, 13) == fn(5873),
       virt(dc, 14) == fn(6172));
#define WHICH(kind, stock)                                              \
  note("  draw=%d attr=%d",                                             \
       GetCurrentObject(draw, kind) == GetStockObject(stock),           \
       GetCurrentObject(attr, kind) == GetStockObject(stock));
#define OLD(stock)                                                      \
  note("  old=%d last=%d", old && ((DWORD *)old)[1] == p(GetStockObject(stock)), \
       GetLastError());
  old = call(fn(5794), dc, 1, NULL_BRUSH, 0, 0);
  OLD(WHITE_BRUSH) WHICH(OBJ_BRUSH, NULL_BRUSH)
  old = call(fn(5794), dc, 1, NULL_PEN, 0, 0);
  OLD(BLACK_PEN) WHICH(OBJ_PEN, NULL_PEN)
  old = call(fn(5794), dc, 1, ANSI_VAR_FONT, 0, 0);
  OLD(SYSTEM_FONT) WHICH(OBJ_FONT, ANSI_VAR_FONT)
  result("missing stock", call(fn(5794), dc, 1, 77, 0, 0));
  /* A CBrush, a CFont and a CPen, by their overloads. */
  call(fn(283), brush, 1, 0x123456, 0, 0);
  old = call(fn(5787), dc, 1, p(brush), 0, 0);
  OLD(NULL_BRUSH)
  note("  draw=%d attr=%d", GetCurrentObject(draw, OBJ_BRUSH) == (HGDIOBJ)brush[1],
       GetCurrentObject(attr, OBJ_BRUSH) == (HGDIOBJ)brush[1]);
  result("null brush", call(fn(5787), dc, 1, 0, 0, 0));
  font[1] = p(GetStockObject(ANSI_FIXED_FONT));
  old = call(fn(5789), dc, 1, p(font), 0, 0);
  OLD(ANSI_VAR_FONT) WHICH(OBJ_FONT, ANSI_FIXED_FONT)
  call(fn(472), pen, 3, PS_SOLID, 1, 0x112233);
  old = call(fn(5788), dc, 1, p(pen), 0, 0);
  OLD(NULL_PEN)
  note("  draw=%d attr=%d", GetCurrentObject(draw, OBJ_PEN) == (HGDIOBJ)pen[1],
       GetCurrentObject(attr, OBJ_PEN) == (HGDIOBJ)pen[1]);
  result("null pen", call(fn(5788), dc, 1, 0, 0, 0));
  r = call(fn(5873), dc, 1, 0x010203, 0, 0);
  note("back=%x last=%d draw=%x attr=%x", r, GetLastError(), GetBkColor(draw),
       GetBkColor(attr));
  r = call(fn(6172), dc, 1, 0x040506, 0, 0);
  note("text=%x last=%d draw=%x attr=%x", r, GetLastError(),
       GetTextColor(draw), GetTextColor(attr));
  dc[2] = 0;
  result("no attr stock", call(fn(5794), dc, 1, WHITE_BRUSH, 0, 0) != 0);
  WHICH(OBJ_BRUSH, WHITE_BRUSH)
  dc[1] = dc[2] = 0;
  DeleteDC(draw);
  DeleteDC(attr);
}
static void destructors(void) {
  static WORD ords[] = {616, 656, 793, 795, 609, 692, 602};
  static char *names[] = {"COMBOBOX", "EDIT", "STATIC", "STATIC",
                          "BUTTON", "STATIC", "STATIC"};
  DWORD wnd[64];
  int i;
  note("== destructors");
  for (i = 0; i < 7; i++) {
    HWND h = make(names[i], 0, 10 + i);
    call(fn(567), wnd, 0, 0, 0, 0);
    note("%d subclass=%d", ords[i], call(fn(6242), wnd, 1, p(h), 0, 0));
    call(fn(ords[i]), wnd, 0, 0, 0, 0);
    note("alive=%d field=%d last=%d", IsWindow(h), wnd[8] != 0, GetLastError());
    /* Without a window the destructor has nothing to destroy. */
    call(fn(567), wnd, 0, 0, 0, 0);
    call(fn(ords[i]), wnd, 0, 0, 0, 0);
    note("empty field=%d last=%d", wnd[8] != 0, GetLastError());
  }
}
static BOOL __fastcall init(DWORD *self) {
  WNDCLASSA wc = {0};
  wc.lpfnWndProc = proc;
  wc.hInstance = app;
  wc.lpszClassName = "StyleTest";
  RegisterClassA(&wc);
  top = CreateWindowA("STATIC", "Top", WS_OVERLAPPED, 10, 10, 300, 200, NULL,
                      NULL, app, NULL);
  styles();
  texts();
  pens();
  destructors();
  note("done");
  return FALSE;
}
void start(void) {
  DWORD i;
  char cmd[] = "prb", path[MAX_PATH];
  char *line = GetCommandLineA();
  if (lstrlenA(line) > 6 && !lstrcmpA(line + lstrlenA(line) - 6, " child")) {
    MSG msg;
    CreateWindowA("STATIC", "Other process", WS_POPUP, 0, 0, 9, 9, NULL, NULL,
                  GetModuleHandleA(NULL), NULL);
    while (GetMessageA(&msg, NULL, 0, 0)) DispatchMessageA(&msg);
    ExitProcess(0);
  }
  mfc = LoadLibraryA("MFC42.DLL");
  app = GetModuleHandleA(NULL);
  if (!mfc || !GetModuleFileNameA(mfc, path, MAX_PATH)) ExitProcess(1);
  file = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, 0, NULL, CREATE_NEW, 0, NULL);
  if (file == INVALID_HANDLE_VALUE) ExitProcess(2);
  note("%s", path);
  call(fn(561), object, 1, 0, 0, 0);
  for (i = 0; i < 41; i++) methods[i] = ((DWORD *)object[0])[i];
  methods[22] = p(init);
  object[0] = p(methods);
  ((DWORD(WINAPI *)(HMODULE, DWORD, char *, DWORD))fn(1576))(app, 0, cmd, 7);
  CloseHandle(file);
  ExitProcess(0);
}
