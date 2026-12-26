/* Which pixels ImageList_AddMasked takes for the background on a desktop
   of 256 colors: the mask of an image whose left half has one value of a
   realized palette and whose right half another, by the key color. Writes
   C:\ILMASK.TXT. */
#include <windows.h>

#include <commctrl.h>
#include <stdarg.h>

static HANDLE file;
static struct { WORD version, count; PALETTEENTRY e[256]; } lp;

static void line(char *fmt, ...) {
  char text[600];
  DWORD n;
  va_list ap;
  va_start(ap, fmt);
  wvsprintf(text, fmt, ap);
  va_end(ap);
  lstrcat(text, "\r\n");
  WriteFile(file, text, lstrlen(text), &n, 0);
  FlushFileBuffers(file);
}
static void image(char *what, int v, COLORREF key) {
  BYTE row[256], bits[32], left[256];
  HDC s = GetDC(0), dc = CreateCompatibleDC(s);
  HBITMAP b = CreateCompatibleBitmap(s, 16, 16), mono = CreateBitmap(16, 16, 1, 1, 0), old;
  HIMAGELIST list = ImageList_Create(16, 16, ILC_COLOR8 | ILC_MASK, 1, 1);
  int i, at;
  ReleaseDC(0, s);
  for (i = 0; i < 256; i++) row[i] = (BYTE)(i % 16 < 8 ? v : 200);
  SetBitmapBits(b, 256, row);
  at = ImageList_AddMasked(list, b, key);
  GetBitmapBits(b, 256, left);
  old = SelectObject(dc, mono);
  PatBlt(dc, 0, 0, 16, 16, BLACKNESS);
  ImageList_Draw(list, 0, dc, 0, 0, ILD_MASK);
  GetBitmapBits(mono, 32, bits);
  line("%s: added at %d, first pixel %d, key %08lx: the mask %02x %02x, the program's bitmap then has %d and %d",
       what, at, v, key, bits[0], bits[1], left[0], left[8]);
  SelectObject(dc, old);
  DeleteObject(mono);
  DeleteObject(b);
  DeleteDC(dc);
  ImageList_Destroy(list);
}
static void set(int i, int r, int g, int b) {
  lp.e[i].peRed = r; lp.e[i].peGreen = g; lp.e[i].peBlue = b;
}
static void all(void) {
  image("CLR_DEFAULT", 40, CLR_DEFAULT);
  image("CLR_DEFAULT", 41, CLR_DEFAULT);
  image("CLR_DEFAULT", 100, CLR_DEFAULT);
  image("CLR_DEFAULT", 20, CLR_DEFAULT);
  image("CLR_DEFAULT", 249, CLR_DEFAULT);
  image("rgb own", 40, RGB(10, 200, 77));
  image("rgb own", 41, RGB(10, 200, 77));
  image("rgb own", 6, RGB(10, 200, 77));
  image("palettergb own", 40, PALETTERGB(10, 200, 77));
  image("white", 255, RGB(255, 255, 255));
  image("white", 20, RGB(255, 255, 255));
  image("red", 249, RGB(255, 0, 0));
}
int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show) {
  HWND w;
  HDC dc;
  HPALETTE pal;
  MSG m;
  int i;
  file = CreateFile("C:\\ILMASK.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
  InitCommonControls();
  w = CreateWindow("STATIC", "ILMASK", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0, 0, 300, 200, 0, 0, inst, 0);
  SetForegroundWindow(w);
  UpdateWindow(w);
  while (PeekMessage(&m, 0, 0, 0, PM_REMOVE)) DispatchMessage(&m);
  dc = GetDC(w);
  line("Windows %04x, %d bits, active %d", LOWORD(GetVersion()), GetDeviceCaps(dc, BITSPIXEL),
       GetForegroundWindow() == w);
  line("== nothing realized");
  all();
  lp.version = 0x300;
  lp.count = 256;
  GetSystemPaletteEntries(dc, 0, 256, lp.e);
  for (i = 10; i < 246; i++) set(i, i, i / 2 + 60, 255 - i);
  set(20, 255, 255, 255);
  set(30, 0, 0, 0);
  set(40, 10, 200, 77);
  set(41, 10, 200, 77);
  for (i = 0; i < 256; i++) lp.e[i].peFlags = i > 9 && i < 246 ? PC_NOCOLLAPSE : 0;
  pal = CreatePalette((LOGPALETTE *)&lp);
  SelectPalette(dc, pal, FALSE);
  i = RealizePalette(dc);
  line("== the palette in front: realized %d", i);
  all();
  line("done");
  CloseHandle(file);
  return 0;
}
