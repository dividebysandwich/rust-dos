/* Leaves Windows after 15 seconds. */
#include <windows.h>
int PASCAL WinMain(HINSTANCE app, HINSTANCE before, LPSTR cmd, int show) {
  MSG m;
  SetTimer(0, 1, 15000, 0);
  while (GetMessage(&m, 0, 0, 0)) {
    if (m.message == WM_TIMER) ExitWindows(5, 0);
    DispatchMessage(&m);
  }
  return 0;
}
