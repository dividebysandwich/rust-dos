/* What happens as bitmaps fill GDI's data segment: how many a program can
   make, whether each one's object is in the segment, and the free system
   resources and memory on the way. Writes C:\GDIFULL.TXT. */
#include <windows.h>
#include <stdarg.h>

#define MOST 8000

static HFILE file;
static HBITMAP far *made;
static WORD gdi;

static void line(char *fmt, ...) {
  char text[300];
  va_list ap;
  va_start(ap, fmt);
  wvsprintf(text, fmt, (LPSTR)ap);
  va_end(ap);
  lstrcat(text, "\r\n");
  _lwrite(file, text, lstrlen(text));
  _lclose(file);
  file = _lopen("C:\\GDIFULL.TXT", OF_WRITE);
  _llseek(file, 0, 2);
}
/* Whether `b`'s entry leads to an object of GDI's in the segment. */
static BOOL there(HBITMAP b) {
  WORD object = *(WORD far *)MAKELP(gdi, (WORD)b);
  return object < 0xFFF0 && *(WORD far *)MAKELP(gdi, object + 2) == 0x4F4B;
}
static void state(int n, int inside) {
  line("%d bitmaps, %d with an object in the segment, free GDI %u%% USER %u%% system %u%%, GetFreeSpace %lu KB", n,
       inside, GetFreeSystemResources(GFSR_GDIRESOURCES), GetFreeSystemResources(GFSR_USERRESOURCES),
       GetFreeSystemResources(GFSR_SYSTEMRESOURCES), GetFreeSpace(0) / 1024);
}
int PASCAL WinMain(HINSTANCE app, HINSTANCE before, LPSTR cmd, int show) {
  WORD v = (WORD)GetVersion();
  HINSTANCE lib;
  HDC screen;
  int round, n, i, inside;
  SetErrorMode(SEM_NOOPENFILEERRORBOX | SEM_FAILCRITICALERRORS);
  file = _lcreat("C:\\GDIFULL.TXT", 0);
  line("Windows %d.%d", LOBYTE(v), HIBYTE(v));
  made = (HBITMAP far *)GlobalLock(GlobalAlloc(GHND, MOST * 2L));
  state(0, 0);
  lib = LoadLibrary("GDI.EXE");
  gdi = HIWORD((DWORD)GlobalLock((HGLOBAL)lib));
  line("after LoadLibrary and GlobalLock of GDI:");
  state(0, 0);
  screen = GetDC(NULL);
  for (round = 0; round < 2; round++) {
    line("== %s", (LPSTR)(round ? "compatible 32 x 32" : "mono 8 x 8"));
    for (n = inside = 0; n < MOST; n++) {
      made[n] = round ? CreateCompatibleBitmap(screen, 32, 32) : CreateBitmap(8, 8, 1, 1, NULL);
      if (!made[n]) break;
      if (there(made[n])) inside++;
      if (n % 250 == 249) state(n + 1, inside);
    }
    line("%s", (LPSTR)(n < MOST ? "the next one fails" : "the program stops here"));
    state(n, inside);
    i = 0;
    while (n-- > 0) if (DeleteObject(made[n])) i++;
    line("%d deleted", i);
    state(0, 0);
  }
  ReleaseDC(NULL, screen);
  line("done");
  _lclose(file);
  return 0;
}
