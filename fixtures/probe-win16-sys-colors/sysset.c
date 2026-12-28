/* A 16-bit program that sets the button's face and the window's color, and
   ends without putting them back. */
#include <windows.h>
int PASCAL WinMain(HINSTANCE app, HINSTANCE before, LPSTR cmd, int show) {
  static int index[2] = {COLOR_BTNFACE, COLOR_WINDOW};
  static COLORREF color[2] = {RGB(128, 0, 0), RGB(0, 128, 0)};
  SetSysColors(2, index, color);
  return 0;
}
