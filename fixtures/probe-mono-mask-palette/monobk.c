/* Which pixels of an 8-bit bitmap become 1 in a blit to a monochrome one,
   by the source DC's background color and palette. A Win16 program for a
   desktop of 256 colors. Writes C:\MONOBK.TXT. */
#include <windows.h>
#include <stdarg.h>

static HFILE file;
static struct { WORD version, count; PALETTEENTRY e[256]; } lp;
static HBITMAP colors, mono;
static HDC src, dst;

static void line(char *fmt, ...) {
  static char text[900];
  va_list ap;
  va_start(ap, fmt);
  wvsprintf(text, fmt, (LPSTR)ap);
  va_end(ap);
  lstrcat(text, "\r\n");
  _lwrite(file, text, lstrlen(text));
  _lclose(file);
  file = _lopen("C:\\MONOBK.TXT", OF_WRITE);
  _llseek(file, 0, 2);
}
static void set(int i, int r, int g, int b) {
  lp.e[i].peRed = r; lp.e[i].peGreen = g; lp.e[i].peBlue = b;
}
/* The source values, 0 to 255 along one row, whose pixel is `bit`. */
static void list(char *text, BYTE *bits, int bit) {
  int i, n = 0;
  *text = 0;
  for (i = 0; i < 256; i++)
    if (((bits[i / 8] >> (7 - i % 8)) & 1) == bit) {
      if (n++ < 20) wsprintf(text + lstrlen(text), " %d", i);
    }
  if (n > 20) wsprintf(text + lstrlen(text), " and %d more", n - 20);
  if (!n) lstrcpy(text, " none");
}
static void test(char *what, COLORREF bk) {
  static BYTE bits[34], one[2];
  static char on[300], off[300];
  HBITMAP b, old;
  COLORREF now;
  SetBkColor(src, bk);
  now = GetBkColor(src);
  PatBlt(dst, 0, 0, 256, 1, BLACKNESS);
  BitBlt(dst, 0, 0, 256, 1, src, 0, 0, SRCCOPY);
  GetBitmapBits(mono, 32, bits);
  list(on, bits, 1);
  BitBlt(dst, 0, 0, 256, 1, src, 0, 0, NOTSRCCOPY);
  GetBitmapBits(mono, 32, bits);
  list(off, bits, 0);
  /* The value that SetPixel stores for the same color. */
  b = CreateCompatibleBitmap(src, 2, 1);
  old = SelectObject(src, b);
  SetPixel(src, 0, 0, bk);
  GetBitmapBits(b, 2, one);
  SelectObject(src, old);
  DeleteObject(b);
  line("%s %08lx (reads %08lx): SRCCOPY 1 at%s; NOTSRCCOPY 0 at%s; SetPixel stores %d",
       (LPSTR)what, bk, now, (LPSTR)on, (LPSTR)off, one[0]);
}
static void all(char *what) {
  line("== %s", (LPSTR)what);
  test("index 0", PALETTEINDEX(0));
  test("index 20", PALETTEINDEX(20));
  test("index 30", PALETTEINDEX(30));
  test("index 40", PALETTEINDEX(40));
  test("index 41", PALETTEINDEX(41));
  test("index 255", PALETTEINDEX(255));
  test("rgb white", RGB(255, 255, 255));
  test("rgb black", RGB(0, 0, 0));
  test("rgb red", RGB(255, 0, 0));
  test("rgb own", RGB(10, 200, 77));
  test("palettergb white", PALETTERGB(255, 255, 255));
  test("palettergb own", PALETTERGB(10, 200, 77));
}
static void map(HPALETTE pal) {
  static PALETTEENTRY e[256];
  static char text[800];
  int i;
  HDC s = GetDC(0);
  GetSystemPaletteEntries(s, 0, 256, e);
  ReleaseDC(0, s);
  lstrcpy(text, "system palette, white, black or own color at");
  for (i = 0; i < 256; i++) {
    DWORD c = RGB(e[i].peRed, e[i].peGreen, e[i].peBlue);
    if (c == RGB(255, 255, 255) || c == 0 || c == RGB(10, 200, 77))
      wsprintf(text + lstrlen(text), " %d=%06lx", i, c);
  }
  line("%s", (LPSTR)text);
}
/* The value of a bitmap's first pixel, after `draw` into it. */
static int first(HDC dc, HBITMAP b) {
  BYTE one[2];
  GetBitmapBits(b, 2, one);
  return one[0];
}
/* What WHITENESS, BLACKNESS and the ROP2s of white and black store. */
static void solid(void) {
  HBITMAP b = CreateCompatibleBitmap(src, 2, 1), old = SelectObject(src, b);
  int white, black, white2, black2;
  PatBlt(src, 0, 0, 2, 1, WHITENESS);
  white = first(src, b);
  PatBlt(src, 0, 0, 2, 1, BLACKNESS);
  black = first(src, b);
  SetROP2(src, R2_WHITE);
  MoveTo(src, 0, 0);
  LineTo(src, 2, 0);
  white2 = first(src, b);
  SetROP2(src, R2_BLACK);
  MoveTo(src, 0, 0);
  LineTo(src, 2, 0);
  black2 = first(src, b);
  SetROP2(src, R2_COPYPEN);
  line("WHITENESS stores %d, BLACKNESS %d, R2_WHITE %d, R2_BLACK %d", white, black, white2, black2);
  SelectObject(src, old);
  DeleteObject(b);
}
/* A window as the source: pixels 0 to 7 are SetPixel's, 8 to 15 a brush's,
   16 to 23 gray. */
static void window(HDC dc, char *what, COLORREF c) {
  static BYTE bits[34], values[32];
  HDC m = CreateCompatibleDC(dc);
  HBITMAP copy = CreateCompatibleBitmap(dc, 32, 1), old = SelectObject(m, copy);
  HBRUSH brush = CreateSolidBrush(c), gray = CreateSolidBrush(PALETTEINDEX(200)), was;
  int i;
  for (i = 0; i < 8; i++) SetPixel(dc, i, 0, c);
  was = SelectObject(dc, brush);
  PatBlt(dc, 8, 0, 8, 1, PATCOPY);
  SelectObject(dc, gray);
  PatBlt(dc, 16, 0, 16, 1, PATCOPY);
  SelectObject(dc, was);
  DeleteObject(brush);
  DeleteObject(gray);
  BitBlt(m, 0, 0, 32, 1, dc, 0, 0, SRCCOPY);
  GetBitmapBits(copy, 32, values);
  SetBkColor(dc, c);
  PatBlt(dst, 0, 0, 256, 1, BLACKNESS);
  BitBlt(dst, 0, 0, 32, 1, dc, 0, 0, SRCCOPY);
  GetBitmapBits(mono, 32, bits);
  line("window, %s %08lx: SetPixel %d, brush %d, gray %d; the mask %02x %02x %02x", (LPSTR)what, c,
       values[0], values[8], values[16], bits[0], bits[1], bits[2]);
  SelectObject(m, old);
  DeleteObject(copy);
  DeleteDC(m);
}
/* What else draws with the color in the window: a pen, the text color of a
   monochrome bitmap, and GetNearestColor. */
static void others(HDC dc, char *what, COLORREF c) {
  static BYTE values[32];
  HDC m = CreateCompatibleDC(dc);
  HBITMAP copy = CreateCompatibleBitmap(dc, 32, 1), old = SelectObject(m, copy);
  HPEN pen = CreatePen(PS_SOLID, 1, c), was = SelectObject(dc, pen);
  MoveTo(dc, 0, 0);
  LineTo(dc, 8, 0);
  SelectObject(dc, was);
  DeleteObject(pen);
  SetTextColor(dc, c);
  PatBlt(dst, 0, 0, 256, 1, BLACKNESS);
  BitBlt(dc, 8, 0, 8, 1, dst, 0, 0, SRCCOPY);
  SetTextColor(dc, 0);
  PatBlt(dc, 16, 0, 8, 1, WHITENESS);
  PatBlt(dc, 24, 0, 8, 1, BLACKNESS);
  BitBlt(m, 0, 0, 32, 1, dc, 0, 0, SRCCOPY);
  GetBitmapBits(copy, 32, values);
  line("window, %s: pen %d, text color %d, WHITENESS %d, BLACKNESS %d; GetNearestColor %08lx", (LPSTR)what,
       values[0], values[8], values[16], values[24], GetNearestColor(dc, c));
  SelectObject(m, old);
  DeleteObject(copy);
  DeleteDC(m);
}
static void windows(HDC dc, char *what) {
  line("== %s", (LPSTR)what);
  window(dc, "index 20", PALETTEINDEX(20));
  window(dc, "index 41", PALETTEINDEX(41));
  window(dc, "index 100", PALETTEINDEX(100));
  window(dc, "rgb white", RGB(255, 255, 255));
  window(dc, "rgb own", RGB(10, 200, 77));
  window(dc, "palettergb own", PALETTERGB(10, 200, 77));
  others(dc, "index 100", PALETTEINDEX(100));
  others(dc, "rgb white", RGB(255, 255, 255));
  others(dc, "rgb magenta", RGB(255, 0, 255));
  others(dc, "rgb gray", RGB(192, 192, 192));
  others(dc, "rgb own", RGB(10, 200, 77));
  others(dc, "palettergb own", PALETTERGB(10, 200, 77));
}
static void more(HWND w) {
  HPALETTE pal, front;
  HDC dc = GetDC(w), s;
  int i, n;
  static struct { WORD version, count; PALETTEENTRY e[256]; } other;
  for (i = 0; i < 256; i++) lp.e[i].peFlags = i > 9 && i < 246 ? PC_NOCOLLAPSE : 0;
  pal = CreatePalette((LOGPALETTE *)&lp);
  SelectPalette(dc, pal, FALSE);
  n = RealizePalette(dc);
  line("== more, PC_NOCOLLAPSE: realized %d", n);
  SelectPalette(src, pal, FALSE);
  RealizePalette(src);
  solid();
  test("dibindex 5", 0x10FF0005L);
  test("dibindex 40", 0x10FF0028L);
  windows(dc, "a window with the palette in front");
  /* Another palette in front, this one in the background. */
  other = lp;
  for (i = 10; i < 246; i++) {
    other.e[i].peRed = 255 - i; other.e[i].peGreen = i; other.e[i].peBlue = i / 3;
    other.e[i].peFlags = PC_NOCOLLAPSE;
  }
  front = CreatePalette((LOGPALETTE *)&other);
  s = GetDC(w);
  SelectPalette(s, front, FALSE);
  UnrealizeObject(front);
  n = RealizePalette(s);
  line("another palette in front: realized %d", n);
  SelectPalette(dc, pal, TRUE);
  UnrealizeObject(pal);
  n = RealizePalette(dc);
  line("this one in the background: realized %d", n);
  map(pal);
  windows(dc, "a window with the palette in the background");
  SelectPalette(src, pal, TRUE);
  RealizePalette(src);
  solid();
  all("a bitmap with the palette in the background");
  SelectPalette(s, GetStockObject(DEFAULT_PALETTE), FALSE);
  ReleaseDC(w, s);
  /* Only black and white kept by the system. */
  SetSystemPaletteUse(dc, SYSPAL_NOSTATIC);
  for (i = 1; i < 255; i++) {
    lp.e[i].peFlags = PC_NOCOLLAPSE;
    if (i < 10 || i > 245) { lp.e[i].peRed = i; lp.e[i].peGreen = 255 - i; lp.e[i].peBlue = 99; }
  }
  set(60, 255, 0, 255);
  lp.e[0].peFlags = lp.e[255].peFlags = 0;
  DeleteObject(front);
  front = CreatePalette((LOGPALETTE *)&lp);
  UnrealizeObject(front);
  SelectPalette(dc, front, FALSE);
  n = RealizePalette(dc);
  line("SYSPAL_NOSTATIC: use %d, realized %d", GetSystemPaletteUse(dc), n);
  map(front);
  SelectPalette(src, front, FALSE);
  RealizePalette(src);
  solid();
  all("SYSPAL_NOSTATIC");
  test("rgb magenta", RGB(255, 0, 255));
  test("rgb gray", RGB(192, 192, 192));
  test("palettergb magenta", PALETTERGB(255, 0, 255));
  windows(dc, "a window, SYSPAL_NOSTATIC");
  SelectPalette(src, GetStockObject(DEFAULT_PALETTE), FALSE);
  all("SYSPAL_NOSTATIC, the default palette in the source DC");
  SetSystemPaletteUse(dc, SYSPAL_STATIC);
  SelectPalette(dc, GetStockObject(DEFAULT_PALETTE), FALSE);
  DeleteObject(front);
  DeleteObject(pal);
  ReleaseDC(w, dc);
}
/* A palette of 16 entries whose first is a color of its own, for indices
   past its end. */
static void small(HWND w) {
  HPALETTE pal;
  HDC dc = GetDC(w);
  int i, n;
  lp.count = 16;
  for (i = 0; i < 16; i++) { set(i, 40 + 9 * i, 200 - 7 * i, 77); lp.e[i].peFlags = PC_NOCOLLAPSE; }
  pal = CreatePalette((LOGPALETTE *)&lp);
  SelectPalette(dc, pal, FALSE);
  n = RealizePalette(dc);
  line("== a palette of 16 entries: realized %d", n);
  SelectPalette(src, pal, FALSE);
  RealizePalette(src);
  test("index 0", PALETTEINDEX(0));
  test("index 3", PALETTEINDEX(3));
  test("index 15", PALETTEINDEX(15));
  test("index 16", PALETTEINDEX(16));
  test("index 19", PALETTEINDEX(19));
  test("index 200", PALETTEINDEX(200));
  window(dc, "index 3", PALETTEINDEX(3));
  window(dc, "index 19", PALETTEINDEX(19));
  others(dc, "index 3", PALETTEINDEX(3));
  others(dc, "index 19", PALETTEINDEX(19));
  SelectPalette(src, GetStockObject(DEFAULT_PALETTE), FALSE);
  SelectPalette(dc, GetStockObject(DEFAULT_PALETTE), FALSE);
  DeleteObject(pal);
  ReleaseDC(w, dc);
}
static void palette(HWND w, char *what, int flags) {
  HPALETTE pal;
  HDC dc = GetDC(w);
  int i, n;
  for (i = 0; i < 256; i++) lp.e[i].peFlags = i > 9 && i < 246 ? flags : 0;
  pal = CreatePalette((LOGPALETTE *)&lp);
  SelectPalette(dc, pal, FALSE);
  n = RealizePalette(dc);
  line("== %s: realized %d", (LPSTR)what, n);
  map(pal);
  SelectPalette(src, pal, FALSE);
  n = RealizePalette(src);
  line("source DC realized %d", n);
  all(what);
  SelectPalette(src, GetStockObject(DEFAULT_PALETTE), FALSE);
  all("the same colors shown, the default palette in the source DC");
  SelectPalette(dst, pal, FALSE);
  all("the palette in the target DC only");
  SelectPalette(dst, GetStockObject(DEFAULT_PALETTE), FALSE);
  SelectPalette(dc, GetStockObject(DEFAULT_PALETTE), FALSE);
  DeleteObject(pal);
  ReleaseDC(w, dc);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show) {
  static BYTE row[256];
  HWND w;
  HDC s;
  MSG m;
  int i;
  file = _lcreat("C:\\MONOBK.TXT", 0);
  w = CreateWindow("STATIC", "MONOBK", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0, 0, 300, 200,
                   0, 0, inst, 0);
  SetActiveWindow(w);
  SetFocus(w);
  UpdateWindow(w);
  while (PeekMessage(&m, 0, 0, 0, PM_REMOVE)) DispatchMessage(&m);
  s = GetDC(0);
  line("Windows %04x, %d bits, %d planes, palette %d, active %d", LOWORD(GetVersion()),
       GetDeviceCaps(s, BITSPIXEL), GetDeviceCaps(s, PLANES),
       GetDeviceCaps(s, RASTERCAPS) & RC_PALETTE, GetActiveWindow() == w);
  src = CreateCompatibleDC(s);
  dst = CreateCompatibleDC(s);
  colors = CreateCompatibleBitmap(s, 256, 1);
  ReleaseDC(0, s);
  for (i = 0; i < 256; i++) row[i] = (BYTE)i;
  SetBitmapBits(colors, 256, row);
  mono = CreateBitmap(256, 1, 1, 1, 0);
  SelectObject(src, colors);
  SelectObject(dst, mono);
  map(0);
  all("default palettes");
  lp.version = 0x300;
  lp.count = 256;
  /* The system's static colors at the ends, as a program's identity
     palette has them, then grays with some colors twice. */
  s = GetDC(0);
  GetSystemPaletteEntries(s, 0, 256, lp.e);
  ReleaseDC(0, s);
  for (i = 10; i < 246; i++) set(i, i, i / 2 + 60, 255 - i);
  set(20, 255, 255, 255);
  set(30, 0, 0, 0);
  set(40, 10, 200, 77);
  set(41, 10, 200, 77);
  palette(w, "identity palette, PC_NOCOLLAPSE", PC_NOCOLLAPSE);
  palette(w, "identity palette, no flags", 0);
  palette(w, "identity palette, PC_RESERVED", PC_RESERVED);
  more(w);
  small(w);
  line("done");
  _lclose(file);
  return 0;
}
