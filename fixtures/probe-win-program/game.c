/* Adds a line to C:\WIN.TXT, with the program's own path and its
   command line. */
#include <windows.h>
int PASCAL WinMain(HINSTANCE app, HINSTANCE before, LPSTR cmd, int show) {
  char self[100], text[200];
  HFILE f = _lopen("C:\\WIN.TXT", OF_WRITE);
  GetModuleFileName(app, self, sizeof self);
  wsprintf(text, "  Windows started %s with '%s'\r\n", (LPSTR)self, cmd);
  _llseek(f, 0, 2);
  _lwrite(f, text, lstrlen(text));
  _lclose(f);
  return 0;
}
