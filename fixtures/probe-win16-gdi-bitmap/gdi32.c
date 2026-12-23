/* A 32-bit program's bitmaps in GDI's data segment: makes them, starts
   gdibits.exe with their handles and keeps them until that has ended. */
#include <windows.h>
#include <stdio.h>
#include <string.h>
static HBITMAP drawn(HDC dc, HBITMAP bitmap) {
  HGDIOBJ old = SelectObject(dc, bitmap);
  PatBlt(dc, 0, 0, 24, 3, WHITENESS);
  SelectObject(dc, old);
  GdiFlush();
  return bitmap;
}
int WINAPI WinMain(HINSTANCE app, HINSTANCE before, LPSTR cmd, int show) {
  STARTUPINFOA start = {sizeof start};
  PROCESS_INFORMATION process;
  char line[100];
  BITMAPINFO info = {{sizeof(BITMAPINFOHEADER), 16, 4, 1, 8}};
  void *bits;
  HDC screen = GetDC(NULL), dc = CreateCompatibleDC(screen);
  HBITMAP b[5];
  int i;
  info.bmiHeader.biClrUsed = 1;
  b[0] = CreateBitmap(24, 3, 1, 1, NULL);
  b[1] = drawn(dc, CreateBitmap(24, 3, 1, 1, NULL));
  b[2] = CreateCompatibleBitmap(screen, 24, 3);
  b[3] = drawn(dc, CreateCompatibleBitmap(screen, 24, 3));
  b[4] = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &bits, NULL, 0);
  strcpy(line, "C:\\GDIBITS.EXE");
  for (i = 0; i < 5; i++) sprintf(line + strlen(line), " %lx", (unsigned long)b[i]);
  if (CreateProcessA(NULL, line, 0, 0, FALSE, 0, 0, 0, &start, &process))
    WaitForSingleObject(process.hProcess, INFINITE);
  for (i = 0; i < 5; i++) DeleteObject(b[i]);
  DeleteDC(dc);
  ReleaseDC(NULL, screen);
  return 0;
}
