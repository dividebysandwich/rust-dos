/* How a Windows 3.1 program finds the bits of a device-dependent bitmap in
   GDI's data segment, and what is on that way. Writes C:\GDIBITS.TXT. */
#include <windows.h>
#include <stdarg.h>
#include <stdlib.h>
#include <toolhelp.h>

static HFILE file;
static HDC screen, dc;
static WORD gdi; /* the selector of GDI's data segment */

static void line(char *fmt, ...) {
  char text[400];
  va_list ap;
  va_start(ap, fmt);
  wvsprintf(text, fmt, (LPSTR)ap);
  va_end(ap);
  lstrcat(text, "\r\n");
  _lwrite(file, text, lstrlen(text));
  _lclose(file);
  file = _lopen("C:\\GDIBITS.TXT", OF_WRITE);
  _llseek(file, 0, 2);
}
/* The whole limit: a 16-bit LSL gives its low half alone, 021Fh of Windows
   98 SE's GDI segment's 1021Fh. */
DWORD limit(WORD);
#pragma aux limit = ".386p" "movzx edx,dx" "xor eax,eax" "lsl eax,edx" "jz ok" "xor eax,eax" "ok:" "mov edx,eax" "shr edx,16" parm[dx] value[dx ax];
WORD rights(WORD);
#pragma aux rights = ".286p" "xor ax,ax" "lar ax,dx" parm[dx] value[ax];
static void dump(char *what, WORD sel, WORD off, WORD bytes) {
  char text[200];
  WORD i;
  DWORD top = limit(sel);
  BYTE far *p = (BYTE far *)MAKELP(sel, off);
  if (!top || off > top) {
    line("%s: %04x:%04x can't be read (limit %05lx)", (LPSTR)what, sel, off, top);
    return;
  }
  for (i = 0; i < bytes && off + i <= top; i++) {
    if (i % 16 == 0) wsprintf(text, "%s +%02x:", (LPSTR)what, i);
    wsprintf(text + lstrlen(text), " %02x", p[i]);
    if (i % 16 == 15) line("%s", (LPSTR)text);
  }
  if (i % 16) line("%s", (LPSTR)text);
}
static void load(char *name) {
  struct { WORD env; LPSTR cmd; LPVOID show; LPVOID reserved; } p;
  HINSTANCE h;
  DWORD at;
  HMODULE m = GetModuleHandle(name);
  int uses = m ? GetModuleUsage(m) : 0;
  p.env = 0; p.cmd = ""; p.show = 0; p.reserved = 0;
  h = LoadModule(name, &p);
  at = h > (HINSTANCE)32 ? (DWORD)GlobalLock((HGLOBAL)h) : 0;
  line("LoadModule %s: %s %04x, locked %04x:%04x, module %s, usage grew by %d", (LPSTR)name,
       (LPSTR)(h > (HINSTANCE)32 ? "handle" : "error"), h, HIWORD(at), LOWORD(at),
       (LPSTR)(m ? "there" : "not there"), m ? GetModuleUsage(m) - uses : 0);
  if (at) line("  its limit is %05lx", limit(HIWORD(at)));
  if (at && !gdi) gdi = HIWORD(at);
}
/* What gives GDI's segment, or its selector, besides LoadModule. */
static void ways_to_it(void) {
  SYSHEAPINFO heaps;
  HINSTANCE h = LoadLibrary("GDI");
  DWORD both;
  heaps.dwSize = sizeof heaps;
  if (!SystemHeapInfo(&heaps)) line("SystemHeapInfo fails");
  else line("SystemHeapInfo: hGDISegment %04x, locked %04x, hUserSegment %04x, locked %04x", heaps.hGDISegment,
            HIWORD((DWORD)GlobalLock(heaps.hGDISegment)), heaps.hUserSegment,
            HIWORD((DWORD)GlobalLock(heaps.hUserSegment)));
  both = GlobalHandle((WORD)h);
  line("GDI's instance %04x: GlobalHandle %04x:%04x, GlobalWire %04x, GlobalHandleToSel %04x", h, HIWORD(both),
       LOWORD(both), HIWORD((DWORD)GlobalWire((HGLOBAL)h)), GlobalHandleToSel((HGLOBAL)h));
}
/* The entry, the object and the device BITMAP of a bitmap. */
static void entry(WORD b) {
  WORD di, h;
  BYTE far *head;
  if (!gdi || b > limit(gdi)) { line("the handle is outside the segment"); return; }
  di = *(WORD far *)MAKELP(gdi, b);
  dump("table", gdi, b, 4);
  dump("object", gdi, di, 28);
  if ((DWORD)di + 11 > limit(gdi)) return;
  h = *(WORD far *)MAKELP(gdi, di + 10);
  head = h ? (BYTE far *)GlobalLock((HGLOBAL)h) : 0;
  if (!head) { line("no header"); return; }
  dump("header", SELECTOROF(head), OFFSETOF(head), 32);
  GlobalUnlock((HGLOBAL)h);
}
/* A DIB section's bits, by its own address and by its device BITMAP's. */
static void section(int bits) {
  typedef HBITMAP(FAR PASCAL * MAKE)(HDC, BITMAPINFO FAR *, UINT, void FAR *FAR *, DWORD, DWORD);
  MAKE make = (MAKE)GetProcAddress(GetModuleHandle("GDI"), "CREATEDIBSECTION");
  static struct { BITMAPINFOHEADER h; DWORD colors[256]; } info;
  void FAR *given = 0;
  BYTE far *p;
  HBITMAP b, old;
  WORD di, h;
  BYTE far *head, far *q;
  line("== a DIB section, 16 x 4, %d bits", bits);
  if (!make) { line("no CreateDIBSection"); return; }
  info.h.biSize = sizeof info.h; info.h.biWidth = 16; info.h.biHeight = 4; info.h.biPlanes = 1;
  info.h.biBitCount = bits; info.colors[1] = 0xFFFFFFL; info.colors[255] = 0xFFFFFFL;
  b = make(dc, (BITMAPINFO FAR *)&info, DIB_RGB_COLORS, &given, 0, 0);
  p = given;
  line("its handle %s, its bits %s", (LPSTR)(b ? "given" : "0"), (LPSTR)(p ? "given" : "NULL"));
  if (!b) return;
  entry((WORD)b);
  old = SelectObject(dc, b);
  line("-- selected");
  entry((WORD)b);
  if (p) p[0] = 0x5A;
  di = *(WORD far *)MAKELP(gdi, (WORD)b);
  h = *(WORD far *)MAKELP(gdi, di + 10);
  head = h ? (BYTE far *)GlobalLock((HGLOBAL)h) : 0;
  q = head ? *(BYTE far *far *)(head + 10) : 0;
  if (p && q && limit(SELECTOROF(q)))
    line("5A in the section's first byte: bmBits' first is %02x, its selector %s the section's, offsets %04x and %04x",
         q[0], (LPSTR)(SELECTOROF(q) == SELECTOROF(p) ? "is" : "isn't"), OFFSETOF(q), OFFSETOF(p));
  SelectObject(dc, old);
  DeleteObject(b);
}
static void way(char *what, HBITMAP b, int width, int height) {
  BITMAP info;
  HBITMAP old;
  WORD di, h, sel, top;
  BYTE far *head, far *bits;
  DWORD far *where;
  int selected;
  line("== %s", (LPSTR)what);
  if (!b) { line("no bitmap"); return; }
  GetObject(b, sizeof info, &info);
  line("GetObject: type %d %d x %d, %d bytes a line, %d planes %d bits, bits %s", info.bmType,
       info.bmWidth, info.bmHeight, info.bmWidthBytes, info.bmPlanes, info.bmBitsPixel,
       (LPSTR)(info.bmBits ? "given" : "NULL"));
  for (selected = 0; selected < 2; selected++) {
    if (selected) old = SelectObject(dc, b);
    line("-- %s", (LPSTR)(selected ? "selected" : "not selected"));
    if (!gdi || (WORD)b > limit(gdi)) { line("the handle is outside the segment"); continue; }
    di = *(WORD far *)MAKELP(gdi, (WORD)b);
    dump("table", gdi, (WORD)b, 4);
    dump("object", gdi, di, 28);
    if ((DWORD)di + 11 > limit(gdi)) continue;
    h = *(WORD far *)MAKELP(gdi, di + 10);
    if (!h) { line("no header"); continue; }
    line("header: handle %s, size %ld, flags %04x", (LPSTR)((h & 1) ? "odd" : "even"),
         GlobalSize((HGLOBAL)h), GlobalFlags((HGLOBAL)h));
    head = (BYTE far *)GlobalLock((HGLOBAL)h);
    line("header locked: selector %s, offset %04x", (LPSTR)(SELECTOROF(head) ? "yes" : "no"), OFFSETOF(head));
    if (!head) continue;
    dump("header", SELECTOROF(head), OFFSETOF(head), 32);
    where = (DWORD far *)(head + 10);
    bits = (BYTE far *)*where;
    line("bits: selector %s the header's, offset %04x, limit %05lx, rights %04x",
         (LPSTR)(SELECTOROF(bits) == SELECTOROF(head) ? "is" : "isn't"), OFFSETOF(bits),
         limit(SELECTOROF(bits)), rights(SELECTOROF(bits)));
    if (selected && limit(SELECTOROF(bits))) {
      PatBlt(dc, 0, 0, width, height, WHITENESS);
      dump("bits, white", SELECTOROF(bits), OFFSETOF(bits), info.bmWidthBytes < 16 ? info.bmWidthBytes : 16);
      PatBlt(dc, 0, 0, width, height, BLACKNESS);
      dump("bits, black", SELECTOROF(bits), OFFSETOF(bits), info.bmWidthBytes < 16 ? info.bmWidthBytes : 16);
      SetPixel(dc, 1, 0, RGB(255, 255, 255));
      dump("bits, one white pixel at 1,0", SELECTOROF(bits), OFFSETOF(bits), info.bmWidthBytes < 16 ? info.bmWidthBytes : 16);
      SetPixel(dc, 0, 1, RGB(255, 255, 255));
      dump("bits, and one at 0,1", SELECTOROF(bits), OFFSETOF(bits) + info.bmWidthBytes, info.bmWidthBytes < 8 ? info.bmWidthBytes : 8);
      bits[0] = 0xff; bits[info.bmWidthBytes] = 0; 
      line("after bits[0] = FF and the second line cleared: pixels %lx %lx %lx", GetPixel(dc, 0, 0),
           GetPixel(dc, 1, 0), GetPixel(dc, 0, 1));
      {
        BYTE got[16]; int i; char t[80]; t[0] = 0;
        for (i = 0; i < 16; i++) got[i] = 0xcc;
        i = (int)GetBitmapBits(b, 16, got);
        wsprintf(t, "GetBitmapBits: %d,", i);
        for (i = 0; i < 16; i++) wsprintf(t + lstrlen(t), " %02x", got[i]);
        line("%s", (LPSTR)t);
      }
      if (height > 300) {
        /* Where a line in the second 64 KB is. */
        WORD per = *(WORD far *)(head + 0x12);
        int y = height - 1;
        SetPixel(dc, 0, y, RGB(255, 255, 255));
        line("the last line is white at 0: %lx", GetPixel(dc, 0, y));
        for (top = 0; top < 8; top++) {
          DWORD n = limit(SELECTOROF(bits) + top * 8);
          if (!n) { line("tile %d can't be read", top); break; }
          line("tile %d limit %05lx", top, n);
        }
        {
          DWORD lin = (DWORD)y * info.bmWidthBytes; DWORD k;
          for (k = lin; k < lin + 70000; k++) {
            WORD s = SELECTOROF(bits) + (WORD)(k >> 16) * 8;
            if ((WORD)k > limit(s) || !limit(s)) { line("the search ends at %lx", k - lin); break; }
            if (*(BYTE far *)MAKELP(s, (WORD)k)) { line("the last line is %ld bytes after height x width bytes", k - lin); break; }
          }
        }
      }
    }
    GlobalUnlock((HGLOBAL)h);
  }
  SelectObject(dc, old);
  line("-- deselected");
  entry((WORD)b);
  DeleteObject(b);
}
int PASCAL WinMain(HINSTANCE app, HINSTANCE before, LPSTR cmd, int show) {
  WORD v = (WORD)GetVersion();
  HPALETTE pal;
  SetErrorMode(SEM_NOOPENFILEERRORBOX | SEM_FAILCRITICALERRORS);
  file = _lcreat("C:\\GDIBITS.TXT", 0);
  line("Windows %d.%d", LOBYTE(v), HIBYTE(v));
  screen = GetDC(NULL);
  dc = CreateCompatibleDC(screen);
  line("screen %d x %d, %d planes %d bits", GetDeviceCaps(screen, HORZRES), GetDeviceCaps(screen, VERTRES),
       GetDeviceCaps(screen, PLANES), GetDeviceCaps(screen, BITSPIXEL));
  load("GDI");
  load("GDI.EXE");
  load("USER");
  load("KERNEL");
  load("MMSYSTEM");
  load("NOSUCH");
  ways_to_it();
  if (*cmd) {
    static char *what[] = {"mono 24 x 3", "mono 24 x 3, drawn into", "compatible 24 x 3",
                           "compatible 24 x 3, drawn into", "a DIB section, 16 x 4, 8 bits"};
    char *next = cmd;
    int i;
    for (i = 0; i < 5; i++) {
      line("== a 32-bit program's bitmap, %s", (LPSTR)what[i]);
      entry((WORD)strtoul(next, &next, 16));
    }
  }
  way("compatible 2 x 2", CreateCompatibleBitmap(screen, 2, 2), 2, 2);
  way("compatible 13 x 5", CreateCompatibleBitmap(screen, 13, 5), 13, 5);
  way("mono 13 x 5", CreateBitmap(13, 5, 1, 1, NULL), 13, 5);
  way("compatible 512 x 384", CreateCompatibleBitmap(screen, 512, 384), 512, 384);
  way("compatible 640 x 480", CreateCompatibleBitmap(screen, 640, 480), 640, 480);
  way("discardable 8 x 8", CreateDiscardableBitmap(screen, 8, 8), 8, 8);
  section(8);
  section(1);
  DeleteDC(dc);
  ReleaseDC(NULL, screen);
  line("done");
  _lclose(file);
  return 0;
}
