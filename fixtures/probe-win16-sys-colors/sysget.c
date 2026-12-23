/* What a 16-bit program reads after the 32-bit sys32.c, which started it,
   set the button's face and the window's color and ended. Adds to
   C:\SYS32.TXT. */
#include <windows.h>
int PASCAL WinMain(HINSTANCE app, HINSTANCE before, LPSTR cmd, int show) {
  typedef HBRUSH(FAR PASCAL * GET)(int);
  GET get = (GET)GetProcAddress(GetModuleHandle("USER"), "GETSYSCOLORBRUSH");
  DWORD end = GetTickCount() + 3000;
  LOGBRUSH face, window;
  char text[200];
  HFILE file;
  MSG m;
  while (GetTickCount() < end)
    if (PeekMessage(&m, 0, 0, 0, PM_REMOVE)) DispatchMessage(&m); else Yield();
  wsprintf(text, "a 16-bit program after it: face %06lx, window %06lx, ", GetSysColor(COLOR_BTNFACE),
           GetSysColor(COLOR_WINDOW));
  if (get) {
    GetObject(get(COLOR_BTNFACE), sizeof face, &face);
    GetObject(get(COLOR_WINDOW), sizeof window, &window);
    wsprintf(text + lstrlen(text), "brushes %06lx and %06lx\r\n", face.lbColor, window.lbColor);
  } else {
    lstrcat(text, "no GetSysColorBrush\r\n");
  }
  lstrcat(text, "done\r\n");
  file = _lopen("C:\\SYS32.TXT", OF_WRITE);
  _llseek(file, 0, 2);
  _lwrite(file, text, lstrlen(text));
  _lclose(file);
  return 0;
}
