/* Owner-draw list boxes: how a sorted one without strings finds an item's
   place, which deleted items the owner hears of, and the space bar in lists
   of several selected items. Writes C:\LIST.TXT.
   See README.md. */
#include <windows.h>

#if defined(__NT__)
#define EXPORT
#define CODE(w, l) HIWORD(w)
#else
#define EXPORT _export
#define CODE(w, l) HIWORD(l)
#endif

#if defined(__NT__)
#define FORMER former
#else
#define FORMER (FARPROC)former
#endif
static HFILE out;
static WNDPROC former;
static int quiet, answer;

static void put(LPSTR s) { _lwrite(out, s, lstrlen(s)); }

LRESULT CALLBACK EXPORT list(HWND h, UINT msg, WPARAM w, LPARAM l) {
  char line[80];
  /* LB_ADDSTRING and the messages after it, by their distance. */
  if (!quiet && msg >= LB_ADDSTRING && msg < LB_ADDSTRING + 48) {
    wsprintf(line, "  list gets %d %d %ld\r\n", (int)(msg - LB_ADDSTRING), (int)w, l);
    put(line);
  }
  return CallWindowProc(FORMER, h, msg, w, l);
}
LRESULT CALLBACK EXPORT owner(HWND h, UINT msg, WPARAM w, LPARAM l) {
  char line[80];
  if (msg == WM_COMPAREITEM) {
    COMPAREITEMSTRUCT FAR *c = (COMPAREITEMSTRUCT FAR *)l;
    long a = c->itemData1, b = c->itemData2;
    if (!quiet) {
      wsprintf(line, "  compare %d (%ld) with %d (%ld)\r\n", (int)c->itemID1, a,
               (int)c->itemID2, b);
      put(line);
    }
    if (answer != 2) return answer;
    return a < b ? -1 : a > b;
  }
  if (!quiet && msg == WM_DELETEITEM) {
    DELETEITEMSTRUCT FAR *d = (DELETEITEMSTRUCT FAR *)l;
    long data = d->itemData;
    wsprintf(line, "  delete %d (%ld)\r\n", (int)d->itemID, data);
    put(line);
  }
  if (!quiet && msg == WM_COMMAND) {
    wsprintf(line, "  command %d\r\n", (int)CODE(w, l));
    put(line);
  }
  return DefWindowProc(h, msg, w, l);
}
static void items(HWND h) {
  char line[80];
  int i, n;
  quiet = 1;
  n = (int)SendMessage(h, LB_GETCOUNT, 0, 0);
  put(" items");
  for (i = 0; i < n; i++) {
    wsprintf(line, " %ld", SendMessage(h, LB_GETITEMDATA, i, 0));
    put(line);
  }
  put("\r\n");
  quiet = 0;
}
static HWND make(HWND top, HINSTANCE inst, DWORD style) {
  return CreateWindow("LISTBOX", "", WS_CHILD | LBS_NOTIFY | style, 0, 0, 100,
                      100, top, (HMENU)7, inst, NULL);
}
/* Items with data 0 and others, deleted alone, all at once, and with the
   window. */
static void deletes(HWND top, HINSTANCE inst) {
  static DWORD styles[] = {LBS_HASSTRINGS, LBS_OWNERDRAWFIXED | LBS_HASSTRINGS,
                           LBS_OWNERDRAWFIXED,
                           LBS_OWNERDRAWVARIABLE | LBS_HASSTRINGS,
                           LBS_OWNERDRAWVARIABLE};
  static char *ways[] = {"one by one", "reset", "destroy"};
  char line[80];
  int i, k, n;
  HWND h;
  for (k = 0; k < 5; k++)
    for (n = 0; n < 3; n++) {
      wsprintf(line, "== delete, style %lx, %s\r\n", styles[k], (LPSTR)ways[n]);
      put(line);
      h = make(top, inst, styles[k]);
      for (i = 0; i < 3; i++) {
        if (!(styles[k] & LBS_HASSTRINGS))
          SendMessage(h, LB_ADDSTRING, 0, (LPARAM)(i & 1 ? 5 : 0));
        else {
          SendMessage(h, LB_ADDSTRING, 0, (LPARAM)(LPSTR) "item");
          SendMessage(h, LB_SETITEMDATA, i, (LPARAM)(i & 1 ? 5 : 0));
        }
      }
      if (n == 0)
        for (i = 0; i < 3; i++) SendMessage(h, LB_DELETESTRING, 0, 0);
      if (n == 1) SendMessage(h, LB_RESETCONTENT, 0, 0);
      DestroyWindow(h);
    }
}
/* The same for combo boxes, and CB_SELECTSTRING in a sorted one. */
static void combos(HWND top, HINSTANCE inst) {
  static DWORD styles[] = {CBS_HASSTRINGS, CBS_OWNERDRAWFIXED | CBS_HASSTRINGS,
                           CBS_OWNERDRAWFIXED, CBS_OWNERDRAWFIXED | CBS_SORT};
  char line[80];
  int i, k;
  HWND h;
  answer = 2;
  for (k = 0; k < 4; k++) {
    wsprintf(line, "== combo box, style %lx\r\n", styles[k]);
    put(line);
    h = CreateWindow("COMBOBOX", "", WS_CHILD | CBS_DROPDOWNLIST | styles[k], 0,
                     0, 100, 100, top, (HMENU)7, inst, NULL);
    for (i = 0; i < 3; i++) {
      if (k > 1)
        SendMessage(h, CB_ADDSTRING, 0, (LPARAM)(i & 1 ? 5 : 0));
      else {
        SendMessage(h, CB_ADDSTRING, 0, (LPARAM)(LPSTR) "item");
        SendMessage(h, CB_SETITEMDATA, i, (LPARAM)(i & 1 ? 5 : 0));
      }
    }
    if (k == 3) {
      wsprintf(line, " select=%d\r\n", (int)SendMessage(h, CB_SELECTSTRING, (WPARAM)-1, 5));
      put(line);
      wsprintf(line, " selected=%d\r\n", (int)SendMessage(h, CB_GETCURSEL, 0, 0));
      put(line);
    }
    SendMessage(h, CB_DELETESTRING, 0, 0);
    SendMessage(h, CB_RESETCONTENT, 0, 0);
    DestroyWindow(h);
  }
}
static void space(HWND top, HINSTANCE inst, int focus, int owned, LPARAM key) {
  static DWORD styles[] = {0, LBS_MULTIPLESEL, LBS_EXTENDEDSEL};
  char line[80];
  int i, k, n;
  HWND h;
  for (k = 0; k < 3; k++)
    for (n = 0; n < 4; n++) {
      wsprintf(line, "== space, focus %d, key %lx, style %lx, %d selected\r\n", focus,
               key, styles[k] | owned, n);
      put(line);
      h = make(top, inst, styles[k] | owned);
      if (focus) {
        ShowWindow(h, SW_SHOW);
        SetFocus(h);
      }
      for (i = 0; i < 4; i++)
        SendMessage(h, LB_ADDSTRING, 0, (LPARAM)(LPSTR) "item");
      if (k)
        for (i = 0; i < 4; i++) SendMessage(h, LB_SETSEL, i < n, i);
      else
        SendMessage(h, LB_SETCURSEL, n - 1, 0);
      if (k) SendMessage(h, LB_SETCARETINDEX, 2, 0);
      SendMessage(h, WM_KEYDOWN, VK_SPACE, key);
      put(" selected");
      for (i = 0; i < 4; i++) {
        wsprintf(line, " %d", (int)SendMessage(h, LB_GETSEL, i, 0));
        put(line);
      }
      put("\r\n");
      DestroyWindow(h);
    }
}
int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show) {
  static int adds[] = {40, 39, 38, 37, 45, 42, 40, 50, 1, 60, 41};
  static struct { char *name; UINT msg; int start, data; } finds[] = {
      {"exact 42", LB_FINDSTRINGEXACT, -1, 42},
      {"exact 40", LB_FINDSTRINGEXACT, -1, 40},
      {"exact 40 after 5", LB_FINDSTRINGEXACT, 5, 40},
      {"exact 43", LB_FINDSTRINGEXACT, -1, 43},
      {"find 42", LB_FINDSTRING, -1, 42},
      {"find 43", LB_FINDSTRING, -1, 43},
      {"select 42", LB_SELECTSTRING, -1, 42},
      {"select 43", LB_SELECTSTRING, -1, 43},
  };
  char line[80];
  OFSTRUCT of;
  WNDCLASS c;
  HWND top, h;
  int i, k;
  out = OpenFile("C:\\LIST.TXT", &of, OF_CREATE | OF_WRITE);
  c.style = 0;
  c.lpfnWndProc = owner;
  c.cbClsExtra = c.cbWndExtra = 0;
  c.hInstance = inst;
  c.hIcon = NULL;
  c.hCursor = NULL;
  c.hbrBackground = NULL;
  c.lpszMenuName = NULL;
  c.lpszClassName = "Sorting";
  RegisterClass(&c);
  top = CreateWindow("Sorting", "", WS_POPUP, 0, 0, 200, 200, NULL, NULL, inst, NULL);
  /* An owner that compares, then ones that always answer 0, 1 and -1. */
  for (k = 0; k < 4; k++) {
    static int answers[] = {2, 0, 1, -1};
    answer = answers[k];
    wsprintf(line, "== answer %d\r\n", answer);
    put(line);
    h = CreateWindow("LISTBOX", "",
                     WS_CHILD | LBS_OWNERDRAWFIXED | LBS_SORT, 0, 0, 100, 100, top,
                     (HMENU)7, inst, NULL);
    former = (WNDPROC)SetWindowLong(h, GWL_WNDPROC,
                                    (LONG)MakeProcInstance((FARPROC)list, inst));
    for (i = 0; i < (k ? 5 : 11); i++) {
      LONG r = SendMessage(h, LB_ADDSTRING, 0, (LPARAM)adds[i]);
      wsprintf(line, " add %d=%ld\r\n", adds[i], r);
      put(line);
    }
    items(h);
    for (i = 0; i < 8; i++) {
      LONG r = SendMessage(h, finds[i].msg, finds[i].start, (LPARAM)finds[i].data);
      wsprintf(line, " %s=%ld\r\n", (LPSTR)finds[i].name, r);
      put(line);
    }
    DestroyWindow(h);
  }
  deletes(top, inst);
  combos(top, inst);
  space(top, inst, 0, 0, 0x390001);
  space(top, inst, 0, 0, 0);
  space(top, inst, 0, LBS_OWNERDRAWFIXED | LBS_HASSTRINGS, 0);
  ShowWindow(top, SW_SHOW);
  space(top, inst, 1, 0, 0);
  space(top, inst, 1, LBS_OWNERDRAWFIXED | LBS_HASSTRINGS, 0);
  put("done\r\n");
  _lclose(out);
  return 0;
}
