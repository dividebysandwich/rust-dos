#include <windows.h>
/* What a message map handler of each signature gets and what the sender
   gets back. See README.md. */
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

static HWND target;
static DWORD window[64], vt[48];
static DWORD entries[64][6], map[2];
static DWORD got[4], calls, incoming;

/* CWnd's map, read once: MFC calls this on a miss, where it must leave
   last error alone. */
static DWORD stock_map;
static DWORD WINAPI base_map(void) { return stock_map; }
static DWORD __fastcall get_map(DWORD *self) { return p(map); }

static DWORD __fastcall take0(DWORD *self) {
  incoming = GetLastError();
  calls++;
  return 0x15b;
}
static DWORD __fastcall take1(DWORD *self, DWORD unused, DWORD a) {
  incoming = GetLastError();
  calls++;
  got[0] = a;
  return 0x15b;
}
static DWORD __fastcall take2(DWORD *self, DWORD unused, DWORD a, DWORD b) {
  incoming = GetLastError();
  calls++;
  got[0] = a;
  got[1] = b;
  return 0x15b;
}
static DWORD __fastcall take3(DWORD *self, DWORD unused, DWORD a, DWORD b,
                              DWORD c) {
  incoming = GetLastError();
  calls++;
  got[0] = a;
  got[1] = b;
  got[2] = c;
  return 0x15b;
}
static DWORD __fastcall take4(DWORD *self, DWORD unused, DWORD a, DWORD b,
                              DWORD c, DWORD d) {
  incoming = GetLastError();
  calls++;
  got[0] = a;
  got[1] = b;
  got[2] = c;
  got[3] = d;
  return 0x15b;
}
/* Names an argument after the part of the message it equals. */
static void describe(char *out, DWORD v, WPARAM w, LPARAM l) {
  DWORD *o = (DWORD *)v;
  char *s = "other";
  if (v == w) s = "wp";
  else if (v == (DWORD)l) s = "lp";
  else if (v == LOWORD(w)) s = "lo(wp)";
  else if (v == HIWORD(w)) s = "hi(wp)";
  else if (v == LOWORD(l)) s = "lo(lp)";
  else if (v == HIWORD(l)) s = "hi(lp)";
  else if (v == (DWORD)(short)LOWORD(l)) s = "short lo(lp)";
  else if (v == (DWORD)(short)HIWORD(l)) s = "short hi(lp)";
  else if (v == (DWORD)(short)LOWORD(w)) s = "short lo(wp)";
  else if (v == (DWORD)(short)HIWORD(w)) s = "short hi(wp)";
  else if (v == 0) s = "0";
  else if (v == 1) s = "1";
  else if (v == p(window)) s = "this";
  else if (!IsBadReadPtr(o, 36)) {
    if (o[8] == w) s = "CWnd(wp)";
    else if (o[8] == (DWORD)l) s = "CWnd(lp)";
    else if (o[1] == w) s = "object(wp)";
    else if (o[1] == (DWORD)l) s = "object(lp)";
  }
  lstrcatA(out, " ");
  lstrcatA(out, s);
}
/* Every signature up to MFC42's last, 49, with the number of arguments,
   but for the colors (4 and 5), which ../probe-mfc42-routing measures.
   No handler runs for 38 to 41, which belong to notifications, or for a
   number past the last. */
static BYTE sigs[][2] = {
    {1, 1},  {2, 1},  {3, 3},  {6, 3},  {7, 2},  {8, 3},
    {9, 1},  {10, 2}, {11, 3}, {12, 0}, {13, 1}, {14, 2}, {15, 2}, {16, 3},
    {17, 3}, {18, 2}, {19, 3}, {20, 1}, {21, 1}, {22, 3}, {23, 1}, {24, 3},
    {25, 3}, {26, 2}, {27, 2}, {28, 3}, {29, 3}, {30, 2}, {31, 1}, {32, 2},
    {33, 2}, {34, 2}, {35, 0}, {36, 1}, {37, 2}, {38, 0}, {39, 0}, {40, 0},
    {41, 0}, {42, 1}, {43, 2}, {44, 1}, {45, 2}, {46, 4}, {47, 2}, {48, 3},
    {49, 3}, {50, 0}, {51, 0}, {77, 0}};
#define COUNT (sizeof sigs / sizeof sigs[0])

static void run(char *title, WPARAM w, LPARAM l) {
  int i, k;
  note("== %s", title);
  for (i = 0; i < COUNT; i++) {
    char text[200];
    DWORD r, last;
    got[0] = got[1] = got[2] = got[3] = calls = incoming = 0;
    text[0] = 0;
    SetLastError(4242);
    r = SendMessageA(target, WM_USER + 0x100 + sigs[i][0], w, l);
    last = GetLastError();
    for (k = 0; k < sigs[i][1]; k++) describe(text, got[k], w, l);
    note("%d: calls=%d%s -> %x last=%d,%d", sigs[i][0], calls, text, r,
         incoming, last);
  }
}
static WNDPROC former;
static LRESULT CALLBACK nine(HWND h, UINT msg, WPARAM w, LPARAM l) {
  if (msg >= WM_USER) {
    note("  procedure %d", msg - WM_USER - 0x100);
    return 9;
  }
  return CallWindowProcA(former, h, msg, w, l);
}
static BOOL __fastcall init(DWORD *self) {
  int i, k;
  void *take[5];
  take[0] = take0; take[1] = take1; take[2] = take2; take[3] = take3; take[4] = take4;
  target = CreateWindowA("STATIC", "Target", WS_POPUP, 0, 0, 90, 90, NULL, NULL,
                         app, NULL);
  call(fn(567), window, 0, 0, 0, 0);
  for (i = 0; i < 48; i++) vt[i] = ((DWORD *)window[0])[i];
  vt[12] = p(get_map);
  window[0] = p(vt);
  for (i = 0; i < COUNT; i++) {
    entries[i][0] = WM_USER + 0x100 + sigs[i][0];
    entries[i][4] = sigs[i][0];
    entries[i][5] = p(take[sigs[i][1]]);
  }
  stock_map = call(fn(3402), window, 0, 0, 0, 0);
  map[0] = p(base_map);
  map[1] = p(entries);
  note("subclass=%d", call(fn(6242), window, 1, p(target), 0, 0));
  run("numbers", 0x8123c567, 0x89abcdef);
  run("small", 0x00340012, 0x00560078);
  run("zero", 0, 0);
  run("own window", p(target), p(target));
  note("== scroll");
  /* A scroll message's bar is a control or null. */
  for (i = 0; i < 2; i++) {
    HWND bar = i ? CreateWindowA("SCROLLBAR", "", WS_CHILD, 0, 0, 9, 9, target,
                                 NULL, app, NULL) : NULL;
    char text[200];
    got[0] = got[1] = got[2] = calls = 0;
    text[0] = 0;
    k = SendMessageA(target, WM_USER + 0x100 + 29, 0x00340012, p(bar));
    for (k = 0; k < 3; k++) describe(text, got[k], 0x00340012, p(bar));
    note("bar=%d calls=%d%s", i, calls, text);
  }
  for (i = 0; i < 2; i++) {
    /* No map has these two: the window's own procedure gets them. */
    UINT msg = i ? WM_GETTEXTLENGTH : WM_USER + 0x300;
    DWORD r, last;
    SetLastError(4242);
    r = SendMessageA(target, msg, 0, 0);
    last = GetLastError();
    note("unmapped %x=%d last=%d", msg, r, last);
  }
  /* The ones that call no handler, over a procedure that returns 9. */
  former = (WNDPROC)window[11];
  window[11] = p(nine);
  for (i = 0; i < COUNT; i++) {
    static BYTE none[] = {38, 39, 40, 41, 50, 51, 77};
    for (k = 0; k < sizeof none; k++)
      if (sigs[i][0] == none[k])
        note("%d over the procedure: %d", none[k],
             SendMessageA(target, WM_USER + 0x100 + none[k], 1, 1));
  }
  note("no entry over the procedure: %d",
       SendMessageA(target, WM_USER + 0x300, 1, 1));
  window[11] = p(former);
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
  call(fn(561), object, 1, 0, 0, 0);
  for (i = 0; i < 41; i++) methods[i] = ((DWORD *)object[0])[i];
  methods[22] = p(init);
  object[0] = p(methods);
  ((DWORD(WINAPI *)(HMODULE, DWORD, char *, DWORD))fn(1576))(app, 0, cmd, 7);
  CloseHandle(file);
  ExitProcess(0);
}
