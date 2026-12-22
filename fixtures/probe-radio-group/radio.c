/* What BM_SETCHECK and CheckRadioButton do to the other automatic radio
 * buttons of a group, on Windows 98 SE. Six buttons stand in one run
 * without WS_GROUP, as in LEGO Island's CONFIG.EXE. */
#include <windows.h>
#include <stdio.h>

static HWND b[6];

static void line(const char *text) {
  HANDLE f = CreateFileA("C:\\RADIO.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                         OPEN_ALWAYS, 0, 0);
  DWORD n;
  SetFilePointer(f, 0, 0, FILE_END);
  WriteFile(f, text, lstrlenA(text), &n, 0);
  FlushFileBuffers(f);
  CloseHandle(f);
}

/* Each button's check, and + where it has WS_TABSTOP. */
static void show(const char *what) {
  char s[160];
  int i, n = wsprintfA(s, "%s:", what);
  for (i = 0; i < 6; i++)
    n += wsprintfA(s + n, " %d%s", (int)SendMessageA(b[i], BM_GETCHECK, 0, 0),
                   GetWindowLongA(b[i], GWL_STYLE) & WS_TABSTOP ? "+" : "");
  lstrcpyA(s + n, "\r\n");
  line(s);
}

static void clear(void) {
  int i;
  for (i = 0; i < 6; i++) SendMessageA(b[i], BM_SETCHECK, 0, 0);
}

static void make(HWND top, DWORD kind, DWORD first) {
  int i;
  for (i = 0; i < 6; i++)
    b[i] = CreateWindowA("BUTTON", "b",
                         WS_CHILD | WS_VISIBLE | kind | (i ? 0 : first),
                         10 + 90 * (i % 2), 10 + 25 * (i / 2), 80, 20, top,
                         (HMENU)(101 + i), GetModuleHandleA(0), 0);
}

static WNDPROC old;
static int logging;

/* Messages until a click counts as endless. The clicked button is then
 * enabled and shown, which lets the click end. */
static int left;
/* A button that says it isn't a radio button, and one that says it is. */
static HWND denies, claims;

/* The messages of a click, in the order the windows get them. */
static LRESULT CALLBACK button_proc(HWND h, UINT m, WPARAM w, LPARAM l) {
  char s[80];
  if (logging &&
      (m == BM_SETCHECK || m == BM_SETSTATE || m == WM_GETDLGCODE)) {
    wsprintfA(s, "  %d %s %d\r\n", GetDlgCtrlID(h),
              m == BM_SETCHECK   ? "BM_SETCHECK"
              : m == BM_SETSTATE ? "BM_SETSTATE"
                                 : "WM_GETDLGCODE",
              (int)w);
    line(s);
    if (left && --left == 0) {
      line("  still going round, 103 is enabled and shown again\r\n");
      EnableWindow(b[2], TRUE);
      ShowWindow(b[2], SW_SHOW);
    }
  }
  if (h == denies && m == WM_GETDLGCODE) return DLGC_WANTARROWS;
  if (h == claims && m == WM_GETDLGCODE) return DLGC_RADIOBUTTON;
  return CallWindowProcA(old, h, m, w, l);
}

static LRESULT CALLBACK top_proc(HWND h, UINT m, WPARAM w, LPARAM l) {
  char s[80];
  if (logging && m == WM_COMMAND) {
    wsprintfA(s, "  parent WM_COMMAND %d code %d\r\n", LOWORD(w), HIWORD(w));
    line(s);
  }
  return DefWindowProcA(h, m, w, l);
}

static void order(HWND top) {
  int i;
  for (i = 0; i < 6; i++)
    old = (WNDPROC)SetWindowLongA(b[i], GWL_WNDPROC, (LONG)button_proc);
  SendMessageA(b[0], BM_SETCHECK, 1, 0);
  line("BM_CLICK on 103:\r\n");
  logging = 1;
  SendMessageA(b[2], BM_CLICK, 0, 0);
  logging = 0;
  show("after it");
  line("BM_CLICK on 103, checked already:\r\n");
  logging = 1;
  SendMessageA(b[2], BM_CLICK, 0, 0);
  logging = 0;
  for (i = 0; i < 6; i++) SendMessageA(b[i], BM_SETCHECK, 1, 0);
  ShowWindow(b[1], SW_HIDE);
  SetWindowLongA(b[3], GWL_STYLE,
                 (GetWindowLongA(b[3], GWL_STYLE) & ~0xF) | BS_RADIOBUTTON);
  SetWindowLongA(b[5], GWL_STYLE, GetWindowLongA(b[5], GWL_STYLE) | WS_GROUP);
  show("all, 102 hidden, 104 plain, 106 WS_GROUP");
  SendMessageA(b[2], BM_CLICK, 0, 0);
  show("BM_CLICK on 103");
}

/* A group with a check box (102), a push button (104) and a WS_GROUP on
 * 105, then a click in the second group. */
static void mixed(HWND top) {
  int i;
  static const DWORD kinds[6] = {BS_AUTORADIOBUTTON, BS_AUTOCHECKBOX,
                                 BS_AUTORADIOBUTTON, BS_PUSHBUTTON,
                                 BS_AUTORADIOBUTTON, BS_AUTORADIOBUTTON};
  for (i = 0; i < 6; i++) {
    DestroyWindow(b[i]);
    b[i] = CreateWindowA("BUTTON", "b",
                         WS_CHILD | WS_VISIBLE | kinds[i] |
                             (i == 0 || i == 4 ? WS_GROUP : 0),
                         10 + 90 * (i % 2), 10 + 25 * (i / 2), 80, 20, top,
                         (HMENU)(101 + i), GetModuleHandleA(0), 0);
    old = (WNDPROC)SetWindowLongA(b[i], GWL_WNDPROC, (LONG)button_proc);
    SendMessageA(b[i], BM_SETCHECK, 1, 0);
  }
  show("radio+group, check box, radio, push, radio+group, radio");
  line("BM_CLICK on 103:\r\n");
  logging = 1;
  SendMessageA(b[2], BM_CLICK, 0, 0);
  logging = 0;
  show("after it");
  SendMessageA(b[4], BM_CLICK, 0, 0);
  show("BM_CLICK on 105");
}

/* What the parts above leave open, each with the messages of a click on
 * 103 while 101 is checked. */
static void odd(HWND top, const char *what, int kind) {
  int i;
  make(top, BS_AUTORADIOBUTTON, 0);
  if (kind == 1) {
    /* 105 is a push button that answers as a radio button. */
    DestroyWindow(b[5]);
    DestroyWindow(b[4]);
    b[4] = CreateWindowA("BUTTON", "b", WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON,
                         10, 60, 80, 20, top, (HMENU)105, GetModuleHandleA(0), 0);
    b[5] = CreateWindowA("BUTTON", "b", WS_CHILD | WS_VISIBLE | BS_AUTORADIOBUTTON,
                         100, 60, 80, 20, top, (HMENU)106, GetModuleHandleA(0), 0);
    claims = b[4];
  }
  for (i = 0; i < 6; i++)
    old = (WNDPROC)SetWindowLongA(b[i], GWL_WNDPROC, (LONG)button_proc);
  SendMessageA(b[0], BM_SETCHECK, 1, 0);
  if (kind == 0) denies = b[2];
  if (kind == 2) SetFocus(b[2]);
  if (kind == 3) EnableWindow(b[2], FALSE);
  if (kind == 4) ShowWindow(b[2], SW_HIDE);
  line(what);
  logging = 1;
  left = 40;
  if (kind == 2) {
    SendMessageA(b[2], WM_KEYDOWN, VK_SPACE, 0x00390001);
    SendMessageA(b[2], WM_KEYUP, VK_SPACE, 0xC0390001);
  } else {
    SendMessageA(b[2], BM_CLICK, 0, 0);
  }
  logging = left = 0;
  show("after it");
  denies = claims = 0;
  for (i = 0; i < 6; i++) DestroyWindow(b[i]);
}

static void steps(HWND top) {
  show("new");
  CheckRadioButton(top, 101, 102, 102);
  show("CheckRadioButton 101-102, 102");
  CheckRadioButton(top, 103, 104, 104);
  show("CheckRadioButton 103-104, 104");
  CheckRadioButton(top, 105, 106, 106);
  show("CheckRadioButton 105-106, 106");
  CheckRadioButton(top, 101, 102, 101);
  show("CheckRadioButton 101-102, 101");
  clear();
  show("each BM_SETCHECK 0");
  SendMessageA(b[0], BM_SETCHECK, 1, 0);
  show("BM_SETCHECK 1 on 101");
  SendMessageA(b[2], BM_SETCHECK, 1, 0);
  show("BM_SETCHECK 1 on 103");
  CheckDlgButton(top, 105, 1);
  show("CheckDlgButton 105");
  SendMessageA(b[2], BM_SETCHECK, 1, 0);
  show("BM_SETCHECK 1 on 103 again");
  SendMessageA(b[3], BM_CLICK, 0, 0);
  show("BM_CLICK on 104");
  SendMessageA(b[0], BM_SETCHECK, 1, 0);
  EnableWindow(b[0], FALSE);
  SendMessageA(b[4], BM_CLICK, 0, 0);
  show("BM_CLICK on 105, 101 disabled");
  EnableWindow(b[0], TRUE);
  clear();
}

static BOOL CALLBACK dialog(HWND d, UINT m, WPARAM w, LPARAM l) {
  int i;
  if (m == WM_COMMAND && logging) top_proc(d, m, w, l);
  if (m == WM_INITDIALOG) {
    make(d, BS_AUTORADIOBUTTON, 0);
    line("== WM_INITDIALOG, automatic\r\n");
    steps(d);
    PostMessageA(d, WM_APP, 0, 0);
    return FALSE;
  }
  if (m == WM_APP) {
    line("== dialog on the screen, automatic\r\n");
    steps(d);
    order(d);
    for (i = 0; i < 6; i++) DestroyWindow(b[i]);
    odd(d, "BM_CLICK on 103, whose WM_GETDLGCODE gives 1:\r\n", 0);
    odd(d, "BM_CLICK on 103, 105 a push button that gives 40:\r\n", 1);
    odd(d, "the space bar on 103:\r\n", 2);
    odd(d, "BM_CLICK on 103, disabled:\r\n", 3);
    odd(d, "BM_CLICK on 103, hidden:\r\n", 4);
    EndDialog(d, 0);
    return TRUE;
  }
  return FALSE;
}

int WINAPI WinMain(HINSTANCE self, HINSTANCE p, LPSTR c, int s) {
  static WORD t[32];
  WNDCLASSA k = {0};
  HWND top;
  DLGTEMPLATE *d = (DLGTEMPLATE *)t;
  int i;
  char v[40];
  DeleteFileA("C:\\RADIO.TXT");
  wsprintfA(v, "GetVersion %08X\r\n", GetVersion());
  line(v);
  k.lpfnWndProc = top_proc;
  k.hInstance = self;
  k.lpszClassName = "RadioProbe";
  RegisterClassA(&k);
  for (i = 0; i < 3; i++) {
    static const char *const names[] = {
        "== window, automatic\r\n", "== window, automatic, first WS_GROUP\r\n",
        "== window, plain radio buttons\r\n"};
    top = CreateWindowA("RadioProbe", "radio", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                        50, 50, 300, 200, 0, 0, self, 0);
    make(top, i == 2 ? BS_RADIOBUTTON : BS_AUTORADIOBUTTON, i == 1 ? WS_GROUP : 0);
    line(names[i]);
    steps(top);
    if (i == 0) {
      order(top);
      mixed(top);
    }
    DestroyWindow(top);
  }
  d->style = WS_POPUP | WS_CAPTION | WS_VISIBLE;
  d->cx = 150;
  d->cy = 100;
  DialogBoxIndirectParamA(self, d, 0, dialog, 0);
  line("done\r\n");
  return 0;
}
