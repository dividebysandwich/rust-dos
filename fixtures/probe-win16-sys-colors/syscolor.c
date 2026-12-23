/* What the 16-bit SetSysColors changes, sends and returns. Writes
   C:\SYSCOLOR.TXT. */
#include <windows.h>
#include <stdarg.h>

static HFILE file;
static int changes, paints;

static void line(char *fmt, ...) {
  char text[300];
  va_list ap;
  va_start(ap, fmt);
  wvsprintf(text, fmt, (LPSTR)ap);
  va_end(ap);
  lstrcat(text, "\r\n");
  _lwrite(file, text, lstrlen(text));
  _lclose(file);
  file = _lopen("C:\\SYSCOLOR.TXT", OF_WRITE);
  _llseek(file, 0, 2);
}
LRESULT CALLBACK _export proc(HWND w, UINT m, WPARAM wp, LPARAM lp) {
  PAINTSTRUCT p;
  if (m == WM_SYSCOLORCHANGE) changes++;
  if (m == WM_PAINT) { paints++; BeginPaint(w, &p); EndPaint(w, &p); return 0; }
  return DefWindowProc(w, m, wp, lp);
}
static void pump(void) {
  DWORD end = GetTickCount() + 1000;
  MSG m;
  while (GetTickCount() < end)
    if (PeekMessage(&m, 0, 0, 0, PM_REMOVE)) DispatchMessage(&m); else Yield();
}
static void show(char *what) {
  char text[300];
  int i;
  text[0] = 0;
  for (i = 0; i < 29; i++) wsprintf(text + lstrlen(text), " %lx", GetSysColor(i));
  line("%s:%s", (LPSTR)what, (LPSTR)text);
}
/* The value of a function that is declared to give none. */
static void set(char *what, int count, int far *index, COLORREF far *color) {
  int sent;
  DWORD got;
  changes = paints = 0;
  got = ((DWORD(FAR PASCAL *)(int, int far *, COLORREF far *))SetSysColors)(count, index, color);
  sent = changes;
  pump();
  line("== %s: AX %04x, %d WM_SYSCOLORCHANGE at once, %d in all, %d painted", (LPSTR)what,
       LOWORD(got), sent, changes, paints ? 1 : 0);
}
int PASCAL WinMain(HINSTANCE app, HINSTANCE before, LPSTR cmd, int show_) {
  static WNDCLASS c;
  static int index[4], all[29];
  static COLORREF color[4], old[29], same[29];
  static LOGBRUSH b;
  WORD v = (WORD)GetVersion();
  HBRUSH brush;
  HWND w;
  HDC dc;
  int i;
  file = _lcreat("C:\\SYSCOLOR.TXT", 0);
  line("Windows %d.%d", LOBYTE(v), HIBYTE(v));
  c.lpfnWndProc = proc; c.hInstance = app; c.lpszClassName = "SYSC"; c.hbrBackground = COLOR_WINDOW + 1;
  RegisterClass(&c);
  w = CreateWindow("SYSC", "SYSC", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 20, 20, 300, 200, 0, 0, app, 0);
  pump();
  for (i = 0; i < 29; i++) { all[i] = i; old[i] = GetSysColor(i); same[i] = RGB(70, 80, 90); }
  show("before");
  index[0] = COLOR_BTNFACE; color[0] = RGB(128, 0, 0);
  index[1] = COLOR_WINDOW; color[1] = RGB(0, 128, 0);
  set("face 128,0,0 and window 0,128,0", 2, index, color);
  show("after");
  dc = GetDC(w);
  line("the window's middle: %lx", GetPixel(dc, 100, 50));
  ReleaseDC(w, dc);
  set("the same again", 2, index, color);
  index[0] = 60; color[0] = RGB(1, 2, 3); index[1] = -1; index[2] = COLOR_BTNFACE; color[2] = RGB(9, 9, 9);
  set("60, -1 and face 9,9,9", 3, index, color);
  show("after");
  index[0] = COLOR_BTNFACE; color[0] = PALETTEINDEX(3);
  index[1] = COLOR_BTNTEXT; color[1] = PALETTERGB(1, 2, 3);
  set("face PALETTEINDEX(3), text PALETTERGB(1,2,3)", 2, index, color);
  show("after");
  set("none", 0, index, color);
  /* Which ones a desktop of 256 colors keeps as they are. */
  set("all 70,80,90", 29, all, same);
  show("after");
  for (i = 0; i < 29; i++) same[i] = RGB(10, 250, 120);
  set("all 10,250,120", 29, all, same);
  show("after");
  for (i = 0; i < 29; i++) same[i] = PALETTERGB(70, 80, 90);
  set("all PALETTERGB(70,80,90)", 29, all, same);
  show("after");
  set("the first ones", 29, all, old);
  show("after");
  line("done");
  _lclose(file);
  return 0;
}
