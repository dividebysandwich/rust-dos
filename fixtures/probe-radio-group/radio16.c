/* What BM_SETCHECK, CheckRadioButton and a click do to a group of
 * automatic radio buttons in a 16-bit program, on Windows 98 SE. */
#include <windows.h>
#include <string.h>

static HWND b[4];
static FARPROC old;
static int logging;

static void line(const char *text) {
  HFILE f = _lopen("C:\\RADIO16.TXT", WRITE);
  if (f == HFILE_ERROR) f = _lcreat("C:\\RADIO16.TXT", 0);
  _llseek(f, 0, 2);
  _lwrite(f, text, strlen(text));
  _lclose(f);
}

static void show(const char *what) {
  char s[120];
  int i, n = wsprintf(s, "%s:", (LPSTR)what);
  for (i = 0; i < 4; i++)
    n += wsprintf(s + n, " %d", (int)SendMessage(b[i], BM_GETCHECK, 0, 0L));
  lstrcpy(s + n, "\r\n");
  line(s);
}

LRESULT CALLBACK __export button_proc(HWND h, UINT m, WPARAM w, LPARAM l) {
  char s[60];
  if (logging && (m == BM_SETCHECK || m == BM_SETSTATE || m == WM_GETDLGCODE)) {
    wsprintf(s, "  %d %s %d\r\n", GetDlgCtrlID(h),
             (LPSTR)(m == BM_SETCHECK   ? "BM_SETCHECK"
                     : m == BM_SETSTATE ? "BM_SETSTATE"
                                        : "WM_GETDLGCODE"),
             w);
    line(s);
  }
  return CallWindowProc(old, h, m, w, l);
}

LRESULT CALLBACK __export top_proc(HWND h, UINT m, WPARAM w, LPARAM l) {
  char s[60];
  if (logging && m == WM_COMMAND) {
    wsprintf(s, "  parent WM_COMMAND %d code %d\r\n", w, HIWORD(l));
    line(s);
  }
  return DefWindowProc(h, m, w, l);
}

int PASCAL WinMain(HINSTANCE self, HINSTANCE p, LPSTR c, int s) {
  WNDCLASS k;
  HWND top;
  int i;
  memset(&k, 0, sizeof k);
  k.lpfnWndProc = top_proc;
  k.hInstance = self;
  k.lpszClassName = "RadioProbe";
  RegisterClass(&k);
  top = CreateWindow("RadioProbe", "radio", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 50,
                     50, 300, 200, 0, 0, self, 0);
  for (i = 0; i < 4; i++) {
    b[i] = CreateWindow("BUTTON", "b", WS_CHILD | WS_VISIBLE | BS_AUTORADIOBUTTON,
                        10 + 90 * (i % 2), 10 + 25 * (i / 2), 80, 20, top,
                        (HMENU)(101 + i), self, 0);
    old = (FARPROC)SetWindowLong(b[i], GWL_WNDPROC, (LONG)button_proc);
  }
  CheckRadioButton(top, 101, 102, 102);
  CheckRadioButton(top, 103, 104, 104);
  show("CheckRadioButton 101-102, 102 and 103-104, 104");
  SendMessage(b[0], BM_SETCHECK, 1, 0L);
  show("BM_SETCHECK 1 on 101");
  line("a click on 103:\r\n");
  logging = 1;
  SendMessage(b[2], WM_LBUTTONDOWN, MK_LBUTTON, MAKELONG(5, 5));
  SendMessage(b[2], WM_LBUTTONUP, 0, MAKELONG(5, 5));
  logging = 0;
  show("after it");
  line("done\r\n");
  return 0;
}
