/* What a 32-bit program sees when a 16-bit one (sysset.c) changes the
   system's colors and ends, and what the 32-bit SetSysColors does. Writes
   C:\SYS32.TXT, to which the 16-bit sysget.c adds what it reads after
   this program has ended. */
#include <windows.h>
#include <stdio.h>
static int changes, other;
static void line(const char *f, ...) {
  FILE *out = fopen("C:\\SYS32.TXT", "a");
  va_list a;
  va_start(a, f);
  vfprintf(out, f, a);
  fputs("\n", out);
  fclose(out);
}
static LRESULT CALLBACK proc(HWND w, UINT m, WPARAM wp, LPARAM lp) {
  if (m == WM_SYSCOLORCHANGE) {
    if (GetWindowLong(w, GWL_USERDATA)) other++; else changes++;
  }
  return DefWindowProcA(w, m, wp, lp);
}
static void pump(int ms) {
  DWORD end = GetTickCount() + ms;
  MSG m;
  while (GetTickCount() < end) {
    while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE)) DispatchMessageA(&m);
    Sleep(10);
  }
}
static void show(const char *what) {
  LOGBRUSH f = {0}, w = {0};
  GetObjectA(GetSysColorBrush(COLOR_BTNFACE), sizeof f, &f);
  GetObjectA(GetSysColorBrush(COLOR_WINDOW), sizeof w, &w);
  line("%s: face %06lx brush %06lx, window %06lx brush %06lx, button text %06lx; "
       "WM_SYSCOLORCHANGE: %d top-level, %d child", what, GetSysColor(COLOR_BTNFACE), f.lbColor,
       GetSysColor(COLOR_WINDOW), w.lbColor, GetSysColor(COLOR_BTNTEXT), changes, other);
  changes = other = 0;
}
static void set(const char *what, int n, INT a, COLORREF ca, INT b, COLORREF cb) {
  INT i[2] = {a, b};
  COLORREF c[2] = {ca, cb};
  BOOL r;
  char text[200];
  SetLastError(4660);
  r = SetSysColors(n, i, c);
  sprintf(text, "%s: returns %d, last error %lu, at once", what, r, GetLastError());
  show(text);
  pump(500);
  show("  later");
}
int WINAPI WinMain(HINSTANCE app, HINSTANCE before, LPSTR cmd, int show_) {
  WNDCLASSA c = {0};
  HWND w, k;
  DeleteFileA("C:\\SYS32.TXT");
  line("Windows %lx", GetVersion());
  c.lpfnWndProc = proc; c.hInstance = app; c.lpszClassName = "S32";
  RegisterClassA(&c);
  w = CreateWindowA("S32", "S32", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 20, 20, 300, 200, 0, 0, app, 0);
  k = CreateWindowA("S32", "K", WS_CHILD | WS_VISIBLE, 5, 5, 100, 50, w, 0, app, 0);
  SetWindowLongA(k, GWL_USERDATA, 1);
  pump(1000);
  show("before");
  line("the 16-bit program: WinExec gives %s", WinExec("C:\\SYSSET.EXE", SW_SHOWNORMAL) > 31 ? "a handle" : "an error");
  pump(4000);
  show("it has ended");
  set("face 1,2,3", 1, COLOR_BTNFACE, RGB(1, 2, 3), 0, 0);
  set("the same again", 1, COLOR_BTNFACE, RGB(1, 2, 3), 0, 0);
  set("60 and face 4,5,6", 2, 60, RGB(1, 1, 1), COLOR_BTNFACE, RGB(4, 5, 6));
  set("face PALETTEINDEX(3), text PALETTERGB(1,2,3)", 2, COLOR_BTNFACE, PALETTEINDEX(3), COLOR_BTNTEXT, PALETTERGB(1, 2, 3));
  set("face PALETTEINDEX(200), text PALETTERGB(250,10,10)", 2, COLOR_BTNFACE, PALETTEINDEX(200), COLOR_BTNTEXT, PALETTERGB(250, 10, 10));
  set("none", 0, 0, 0, 0, 0);
  line("colors 24 to 28: %06lx %06lx %06lx %06lx %06lx", GetSysColor(24), GetSysColor(25), GetSysColor(26),
       GetSysColor(27), GetSysColor(28));
  set("25 and 27", 2, 25, RGB(1, 2, 3), 27, RGB(4, 5, 6));
  line("colors 24 to 28: %06lx %06lx %06lx %06lx %06lx", GetSysColor(24), GetSysColor(25), GetSysColor(26),
       GetSysColor(27), GetSysColor(28));
  set("face 7,8,9 and window 70,80,90", 2, COLOR_BTNFACE, RGB(7, 8, 9), COLOR_WINDOW, RGB(70, 80, 90));
  /* It reads the colors once this program has ended. */
  WinExec("C:\\SYSGET.EXE", SW_SHOWNORMAL);
  return 0;
}
