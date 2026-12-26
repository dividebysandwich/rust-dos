/* The small icon that a caption shows for a class, or a window, that has
   only an icon of 32 by 32 pixels. Built as a Win16 and as a Win32
   program. The Win32 one sets the colour depths and starts the other,
   which appends to C:\ICON.TXT too. */
#include <windows.h>
#include <string.h>

#ifdef __WINDOWS_386__
#error "not for the 32-bit Windows extender"
#endif
#ifdef __NT__
#define BITS "32"
#else
#define BITS "16"
#endif

static HFILE out;
static char line[400];

static void put(void) {
  _lwrite(out, line, lstrlen(line));
}

/* The n by n pixels at (x0, y0), a line for each row. */
static void rows(HDC d, int x0, int y0, int n) {
  int x, y;
  for (y = 0; y < n; y++) {
    lstrcpy(line, " ");
    for (x = 0; x < n; x++) {
      COLORREF c = GetPixel(d, x0 + x, y0 + y);
      wsprintf(line + lstrlen(line), " %02x%02x%02x", GetRValue(c),
               GetGValue(c), GetBValue(c));
    }
    lstrcat(line, "\r\n");
    put();
  }
}

static void spin(void) {
  MSG msg;
  DWORD start = GetTickCount();
  while (GetTickCount() - start < 200)
    while (PeekMessage(&msg, NULL, 0, 0, PM_REMOVE)) DispatchMessage(&msg);
}

static void caption(HINSTANCE inst, int icon, int way) {
  static char *ways[] = {"class", "WM_SETICON big"};
  WNDCLASS wc;
  HICON h = LoadIcon(inst, MAKEINTRESOURCE(icon));
  HWND w;
  HDC d;
  int on;
  memset(&wc, 0, sizeof wc);
  wc.lpfnWndProc = DefWindowProc;
  wc.hInstance = inst;
  wc.lpszClassName = "IconProbe";
  wc.hCursor = LoadCursor(NULL, IDC_ARROW);
  wc.hIcon = way ? NULL : h;
  RegisterClass(&wc);
  w = CreateWindowEx(WS_EX_TOPMOST, wc.lpszClassName, "", WS_OVERLAPPEDWINDOW,
                     50, 50, 240, 120, NULL, NULL, inst, NULL);
#ifdef __NT__
  if (way) SendMessage(w, WM_SETICON, ICON_BIG, (LPARAM)h);
#endif
  ShowWindow(w, SW_SHOW);
  UpdateWindow(w);
  spin();
  d = GetWindowDC(w);
  for (on = 1; on >= 0; on--) {
    SendMessage(w, WM_NCACTIVATE, on, 0);
    wsprintf(line, "== Win" BITS ", %d bits, icon %d, %s, %s\r\n",
             GetDeviceCaps(d, BITSPIXEL), icon, (LPSTR)ways[way],
             (LPSTR)(on ? "active" : "inactive"));
    put();
    rows(d, 6, 5, 16);
  }
  ReleaseDC(w, d);
#ifdef __NT__
  wsprintf(line, "small: class %d, window %d\r\n",
           GetClassLong(w, GCL_HICONSM) != 0,
           SendMessage(w, WM_GETICON, ICON_SMALL, 0) != 0);
  put();
#endif
  DestroyWindow(w);
  UnregisterClass(wc.lpszClassName, inst);
}

#ifdef __NT__
/* What CopyImage makes of it, on black and on white. */
static void copied(HINSTANCE inst, int icon) {
  HICON h = LoadIcon(inst, MAKEINTRESOURCE(icon));
  HICON s = CopyImage(h, IMAGE_ICON, 16, 16, 0);
  HDC screen = GetDC(NULL), d = CreateCompatibleDC(screen);
  HBITMAP b = CreateCompatibleBitmap(screen, 32, 32);
  HGDIOBJ old = SelectObject(d, b);
  int white;
  PatBlt(d, 0, 0, 32, 32, BLACKNESS);
  DrawIconEx(d, 0, 0, h, 32, 32, 0, NULL, DI_NORMAL);
  wsprintf(line, "== The icon, %d bits, icon %d, on black\r\n",
           GetDeviceCaps(screen, BITSPIXEL), icon);
  put();
  rows(d, 0, 0, 32);
  for (white = 0; white < 2; white++) {
    PatBlt(d, 0, 0, 16, 16, white ? WHITENESS : BLACKNESS);
    DrawIconEx(d, 0, 0, s, 16, 16, 0, NULL, DI_NORMAL);
    wsprintf(line, "== CopyImage, %d bits, icon %d, on %s\r\n",
             GetDeviceCaps(screen, BITSPIXEL), icon, white ? "white" : "black");
    put();
    rows(d, 0, 0, 16);
  }
  SelectObject(d, old);
  DeleteObject(b);
  DeleteDC(d);
  ReleaseDC(NULL, screen);
  DestroyIcon(s);
}

/* Windows 95 changes the depth by a restart alone. With C:\\DEPTH.TXT
   saying "8", the program sets 8 bits and restarts, and the next start,
   from WIN.INI, measures. */
static int restarted(int bpp) {
  HDC screen = GetDC(NULL);
  int now = GetDeviceCaps(screen, BITSPIXEL);
  DEVMODE mode;
  MSG msg;
  ReleaseDC(NULL, screen);
  if (now == bpp) return 1;
  memset(&mode, 0, sizeof mode);
  mode.dmSize = sizeof mode;
  mode.dmBitsPerPel = bpp;
  mode.dmFields = DM_BITSPERPEL;
  ChangeDisplaySettings(&mode, CDS_UPDATEREGISTRY);
  /* The shell has to finish its start before it can end. */
  SetTimer(NULL, 0, 20000, NULL);
  while (GetMessage(&msg, NULL, 0, 0) && msg.message != WM_TIMER)
    DispatchMessage(&msg);
  ExitWindowsEx(EWX_REBOOT, 0);
  return 0;
}

static int depth(int bpp) {
  DEVMODE mode;
  LONG answer;
  memset(&mode, 0, sizeof mode);
  mode.dmSize = sizeof mode;
  mode.dmBitsPerPel = bpp;
  mode.dmFields = DM_BITSPERPEL;
  answer = ChangeDisplaySettings(&mode, 0);
  wsprintf(line, "== %d bits: %ld\r\n", bpp, answer);
  put();
  Sleep(1000);
  return answer == 0;
}
#endif

static void reopen(void) {
  OFSTRUCT of;
  out = OpenFile("C:\\ICON.TXT", &of, OF_READWRITE | OF_SHARE_DENY_NONE);
  _llseek(out, 0, 2);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR args, int show) {
  int i;
#ifdef __NT__
  static int depths[] = {16, 8, 24, 32};
  int k, one = 0;
  OFSTRUCT of;
  out = _lopen("C:\\DEPTH.TXT", OF_READ);
  if (out != HFILE_ERROR) {
    _lread(out, line, 2);
    _lclose(out);
    for (i = 0; i < 2 && line[i] >= '0'; i++) one = one * 10 + line[i] - '0';
  }
  if (one && !restarted(one)) return 0;
  out = OpenFile("C:\\ICON.TXT", &of, OF_CREATE | OF_WRITE);
  SystemParametersInfo(0x1009, 0, NULL, 0); /* captions of one colour */
  for (k = 0; k < 4; k++) {
    STARTUPINFO si;
    PROCESS_INFORMATION pi;
    if (one ? depths[k] != one : !depth(depths[k])) continue;
    for (i = 1; i <= 8; i++) {
      caption(inst, i, 0);
      if (i < 3 || i == 5) caption(inst, i, 1);
      copied(inst, i);
    }
    _lclose(out);
    memset(&si, 0, sizeof si);
    si.cb = sizeof si;
    if (CreateProcess("C:\\ICON16.EXE", NULL, NULL, NULL, FALSE, 0, NULL,
                      NULL, &si, &pi))
      WaitForSingleObject(pi.hProcess, 60000);
    reopen();
  }
  if (!one) ChangeDisplaySettings(NULL, 0);
  lstrcpy(line, "done\r\n");
  put();
#else
  reopen();
  for (i = 1; i <= 8; i++) caption(inst, i, 0);
#endif
  _lclose(out);
  return 0;
}
