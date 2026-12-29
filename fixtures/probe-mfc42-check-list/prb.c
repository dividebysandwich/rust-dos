#include <windows.h>
/* CCheckListBox, CButton::Create and CScrollBar. See README.md. */
static HMODULE mfc, app;
static HANDLE file;
static HWND top;
static DWORD object[256], methods[41];

static void note(char *format, ...) {
  char text[400];
  DWORD n;
  va_list ap;
  va_start(ap, format);
  wvsprintfA(text, format, ap);
  va_end(ap);
  lstrcatA(text, "\r\n");
  WriteFile(file, text, lstrlenA(text), &n, NULL);
  FlushFileBuffers(file);
}
static DWORD fn(WORD n) {
  DWORD p = (DWORD)GetProcAddress(mfc, MAKEINTRESOURCEA(n));
  if (!p) {
    note("no ordinal %d", n);
    ExitProcess(3);
  }
  return p;
}
/* Calls a thiscall method with last error 4242 and checks that it pops
   its arguments. */
static DWORD call(DWORD target, void *self, int argc, DWORD a, DWORD b,
                  DWORD c, DWORD d) {
  DWORD v[4], before, after, result;
  v[0] = a; v[1] = b; v[2] = c; v[3] = d;
  SetLastError(4242);
  __asm {
    mov before, esp
    mov ecx, argc
  next:
    test ecx, ecx
    jz go
    dec ecx
    push dword ptr v[ecx * 4]
    jmp next
  go:
    mov ecx, self
    call target
    mov result, eax
    mov after, esp
    mov esp, before
  }
  if (before != after) note("unbalanced call");
  return result;
}
#define p(x) ((DWORD)(x))
/* The result is stored before the error is read, as C may evaluate a
   call's arguments in either order. */
static void result(char *name, DWORD value) {
  DWORD last = GetLastError();
  note("%s=%d last=%d", name, value, last);
}

static DWORD list[80], listvt[64], owner[64], plain[80], plainvt[64];
static HWND top, box;
static WNDPROC former;
static int log_list;
#define COUNT(a) (sizeof(a) / sizeof(a)[0])
/* The list box messages that reach the class procedure. */
static LRESULT CALLBACK list_proc(HWND h, UINT msg, WPARAM w, LPARAM l) {
  int shown = log_list && msg >= 0x180 && msg < 0x1b0;
  LRESULT r;
  if (shown)
    note("    LB %x %d %s", msg, w,
         l > 0xffff ? "pointer" : l == 0 ? "0" : "value");
  r = CallWindowProcA(former, h, msg, w, l);
  if (shown) note("    =%s", r > 0xffff ? "pointer" : r < 0 ? "negative" : "small");
  return r;
}
static void rect(char *name, RECT *r) {
  note("    %s %d %d %d %d", name, r->left, r->top, r->right, r->bottom);
}
static void __fastcall Draw(DWORD *self, DWORD unused, DRAWITEMSTRUCT *d) {
  if (!log_list) return;
  note("  DrawItem id=%d action=%d state=%x data=%d", d->itemID, d->itemAction,
       d->itemState, d->itemData);
  rect("item", &d->rcItem);
}
static void __fastcall Measure(DWORD *self, DWORD unused, MEASUREITEMSTRUCT *m) {
  note("  MeasureItem id=%d height=%d data=%d", m->itemID, m->itemHeight,
       m->itemData);
}
static int __fastcall Compare(DWORD *self, DWORD unused, COMPAREITEMSTRUCT *c) {
  /* What an exact search hands over isn't an item's data. */
  if (c->itemID1 == -1)
    note("  CompareItem -1 (%x) %d (%d)", c->itemData1, c->itemID2, c->itemData2);
  else
    note("  CompareItem %d %d data %d %d", c->itemID1, c->itemID2,
         c->itemData1, c->itemData2);
  return c->itemData1 < c->itemData2 ? -1 : c->itemData1 > c->itemData2;
}
static void __fastcall Delete(DWORD *self, DWORD unused, DELETEITEMSTRUCT *d) {
  note("  DeleteItem id=%d data=%d", d->itemID, d->itemData);
}
static RECT *__fastcall Position(DWORD *self, DWORD unused, RECT *out, RECT item,
                                 RECT check) {
  if (log_list) {
    note("  OnGetCheckPosition");
    rect("item", &item);
    rect("check", &check);
  }
  *out = check;
  return out;
}
static LRESULT CALLBACK top_proc(HWND h, UINT msg, WPARAM w, LPARAM l) {
  if (msg == WM_COMMAND)
    note("  top gets command %d from %d", HIWORD(w), LOWORD(w));
  return DefWindowProcA(h, msg, w, l);
}
/* A class of the program's own: CWnd's table with CCheckListBox's methods,
   as a derived class has them. The constructor clears its two fields. */
static void *__cdecl stock_map(void) { return (void *)fn(4225); }
static void __fastcall no_op(DWORD *self, DWORD unused, void *item) {}
static void construct(DWORD *obj, DWORD *table) {
  static WORD own[] = {2576, 4217, 0, 0, 6366, 1771, 4644};
  int i;
  call(fn(567), obj, 0, 0, 0, 0, 0);
  obj[16] = obj[17] = 0;
  for (i = 0; i < 48; i++) table[i] = ((DWORD *)obj[0])[i];
  table[12] = p(stock_map);
  table[44] = fn(4397);
  for (i = 0; i < COUNT(own); i++) table[48 + i] = own[i] ? fn(own[i]) : p(no_op);
  obj[0] = p(table);
}
/* The same with overrides that log. */
static void construct_logged(void) {
  construct(list, listvt);
  listvt[48] = p(Draw);
  listvt[49] = p(Measure);
  listvt[50] = p(Compare);
  listvt[51] = p(Delete);
  listvt[54] = p(Position);
}
static void described(void) {
  static WORD named[] = {2413, 2581, 4219, 2024, 1771, 6366, 4401,
                         2576, 4217, 4397, 4644, 3352, 3577};
  static WORD ords[] = {4453, 4734, 4744, 4745, 4746, 4747, 4748,
                        4749, 4751, 4752, 4753, 4754, 4758, 4997};
  DWORD *map, *entry, *cls;
  int i, k;
  note("== class");
  cls = (DWORD *)call(fn(3577), plain, 0, 0, 0, 0, 0);
  note("%s size=%d factory=%d", (char *)cls[0], cls[1], cls[3] != 0);
  for (i = 0; i < 58; i++)
    for (k = 0; k < COUNT(named); k++)
      if (((DWORD *)plain[0])[i] == fn(named[k]))
        note("slot %d is %d", i, named[k]);
  for (i = 16; i < 18; i++) note("field %d=%d", i, plain[i]);
  map = (DWORD *)call(fn(3352), plain, 0, 0, 0, 0, 0);
  note("map is 4225=%d", p(map) == fn(4225));
  for (entry = (DWORD *)map[1]; entry[4]; entry += 6) {
    DWORD ordinal = 0;
    for (k = 0; k < COUNT(ords); k++)
      if (entry[5] == fn(ords[k])) ordinal = ords[k];
    note("entry %x %x %x %x %d #%d", entry[0], entry[1], entry[2], entry[3],
         entry[4], ordinal);
  }
}
static void state(int i) {
  DWORD check = call(fn(2937), list, 1, i, 0, 0, 0);
  note("item %d check=%d enabled=%d", i, check,
       call(fn(4060), list, 1, i, 0, 0, 0));
}
static void states(void) {
  int i;
  for (i = 0; i < 3; i++) state(i);
}
static void quietly(int i) {
  int old = log_list;
  log_list = 0;
  state(i);
  log_list = old;
}
static void items(void) {
  static char *names[] = {"one", "two", "three"};
  static int which[] = {1, -1, 9};
  int i, k;
  note("== items");
  for (i = 0; i < 3; i++)
    note("add=%d", SendMessageA(box, LB_ADDSTRING, 0, p(names[i])));
  log_list = 1;
  states();
  state(-1);
  state(9);
  for (k = 0; k < 3; k++)
    for (i = 0; i < 4; i++) {
      result("SetCheck", call(fn(5890), list, 2, which[k], i, 0, 0) & 0);
      quietly(which[k]);
    }
  for (i = 0; i < 2; i++) {
    result("Enable", call(fn(2615), list, 2, 0, i, 0, 0) & 0);
    quietly(0);
  }
  result("Enable 9", call(fn(2615), list, 2, 9, 0, 0, 0) & 0);
  note("== item data");
  note("set=%d", SendMessageA(box, LB_SETITEMDATA, 2, 777));
  note("get=%d", SendMessageA(box, LB_GETITEMDATA, 2, 0));
  note("get unset=%d", SendMessageA(box, LB_GETITEMDATA, 1, 0));
  note("get 9=%d", SendMessageA(box, LB_GETITEMDATA, 9, 0));
  note("== strings");
  note("insert=%d", SendMessageA(box, LB_INSERTSTRING, 0, p("zero")));
  note("find=%d", SendMessageA(box, LB_FINDSTRING, -1, p("tw")));
  note("exact=%d", SendMessageA(box, LB_FINDSTRINGEXACT, -1, p("two")));
  note("select=%d", SendMessageA(box, LB_SELECTSTRING, -1, p("th")));
  note("== heights");
  for (i = 0; i < 2; i++) {
    note("height=%d", SendMessageA(box, LB_SETITEMHEIGHT, 0, i ? 3 : 30));
    note("is=%d", SendMessageA(box, LB_GETITEMHEIGHT, 0, 0));
  }
  note("delete=%d", SendMessageA(box, LB_DELETESTRING, 0, 0));
  log_list = 0;
}
static void click(int x, int y, UINT msg) {
  note("%x at %d,%d", msg, x, y);
  SendMessageA(box, msg, MK_LBUTTON, MAKELONG(x, y));
  SendMessageA(box, WM_LBUTTONUP, 0, MAKELONG(x, y));
  note("  selected=%d", SendMessageA(box, LB_GETCURSEL, 0, 0));
  states();
}
static void input(void) {
  static UINT styles[] = {BS_CHECKBOX, BS_AUTOCHECKBOX, BS_3STATE,
                          BS_AUTO3STATE, BS_PUSHBUTTON};
  int i, k;
  note("== input");
  for (i = 0; i < COUNT(styles); i++) {
    int height = SendMessageA(box, LB_GETITEMHEIGHT, 0, 0);
    result("SetCheckStyle", call(fn(5896), list, 1, styles[i], 0, 0, 0) & 0);
    note("style %d fields %d %d", styles[i], list[16], list[17]);
    call(fn(2615), list, 2, 2, 0, 0, 0);
    for (k = 0; k < 3; k++) call(fn(5890), list, 2, k, 0, 0, 0);
    click(5, 5, WM_LBUTTONDOWN);
    click(5, 5, WM_LBUTTONDOWN);
    click(5, 5, WM_LBUTTONDBLCLK);
    click(60, 5, WM_LBUTTONDOWN);
    click(60, 5, WM_LBUTTONDBLCLK);
    click(5, 2 * height + 5, WM_LBUTTONDOWN);
    click(60, 2 * height + 5, WM_LBUTTONDOWN);
    click(5, 2 * height + 5, WM_LBUTTONDBLCLK);
    click(60, 2 * height + 5, WM_LBUTTONDBLCLK);
    SendMessageA(box, LB_SETCURSEL, 1, 0);
    for (k = 0; k < 3; k++) {
      note("space");
      SendMessageA(box, WM_KEYDOWN, VK_SPACE, 0);
      states();
    }
    note("space on the disabled item");
    SendMessageA(box, LB_SETCURSEL, 2, 0);
    SendMessageA(box, WM_KEYDOWN, VK_SPACE, 0);
    states();
    note("selected=%d", SendMessageA(box, LB_GETCURSEL, 0, 0));
    SendMessageA(box, LB_SETCURSEL, 1, 0);
    note("down");
    SendMessageA(box, WM_KEYDOWN, VK_DOWN, 0);
    note("selected=%d", SendMessageA(box, LB_GETCURSEL, 0, 0));
    call(fn(2615), list, 2, 2, 1, 0, 0);
  }
}
/* The place of the check, a letter for each color, and what the stock
   DrawItem leaves to its right. */
static COLORREF colors_shown[6];
static char letter(COLORREF c) {
  static struct {
    int index;
    char letter;
  } colors[] = {{COLOR_WINDOW, '.'},     {COLOR_WINDOWTEXT, '#'},
                {COLOR_BTNFACE, 'f'},    {COLOR_HIGHLIGHT, 'h'},
                {COLOR_BTNSHADOW, 's'}, {COLOR_HIGHLIGHTTEXT, 't'}};
  int i;
  if (!colors_shown[0]) {
    /* As the screen keeps them, whatever its depth. */
    HDC screen = GetDC(NULL), dc = CreateCompatibleDC(screen);
    HBITMAP bitmap = CreateCompatibleBitmap(screen, 1, 1);
    HGDIOBJ old = SelectObject(dc, bitmap);
    for (i = 0; i < COUNT(colors); i++) {
      SetPixel(dc, 0, 0, GetSysColor(colors[i].index));
      colors_shown[i] = GetPixel(dc, 0, 0);
    }
    SelectObject(dc, old);
    DeleteObject(bitmap);
    DeleteDC(dc);
    ReleaseDC(NULL, screen);
  }
  for (i = 0; i < COUNT(colors); i++)
    if (c == colors_shown[i]) return colors[i].letter;
  return '?';
}
static void pixels(HWND h, int item, int width) {
  RECT r;
  HDC dc;
  char line[128];
  int x, y;
  static int count[128];
  for (x = 0; x < 128; x++) count[x] = 0;
  InvalidateRect(h, NULL, TRUE);
  UpdateWindow(h);
  SendMessageA(h, LB_GETITEMRECT, item, p(&r));
  rect("item", &r);
  dc = GetDC(h);
  for (y = r.top; y < r.bottom; y++) {
    for (x = 0; x < width; x++) line[x] = letter(GetPixel(dc, x, y));
    line[x] = 0;
    note("  %s", line);
    for (; x < r.right; x++) count[letter(GetPixel(dc, x, y))]++;
  }
  note("  right: . %d # %d f %d h %d s %d t %d ? %d", count['.'], count['#'],
       count['f'], count['h'], count['s'], count['t'], count['?']);
  ReleaseDC(h, dc);
}
static HWND make(DWORD *obj, DWORD style, int height) {
  static char *names[] = {"one", "two", "three", "four"};
  HWND h = CreateWindowA("LISTBOX", "",
                         WS_CHILD | WS_VISIBLE | LBS_NOTIFY | style, 5, 5, 120,
                         180, top, (HMENU)701, app, NULL);
  int i;
  call(fn(6242), obj, 1, p(h), 0, 0, 0);
  if (height) note("height=%d", SendMessageA(h, LB_SETITEMHEIGHT, 0, height));
  for (i = 0; i < 4; i++)
    note("add=%d", SendMessageA(h, LB_ADDSTRING, 0,
                                style & LBS_HASSTRINGS ? p(names[i]) : 40 - i));
  return h;
}
static void drawn(void) {
  int i, k;
  HWND h;
  HFONT font;
  note("== drawing");
  log_list = 1;
  InvalidateRect(box, NULL, TRUE);
  UpdateWindow(box);
  log_list = 0;
  ShowWindow(box, SW_HIDE);
  for (k = 0; k < 3; k++) {
    static int heights[] = {0, 21, 30};
    construct(plain, plainvt);
    note("== stock drawing, height %d", heights[k]);
    h = make(plain, LBS_OWNERDRAWFIXED | LBS_HASSTRINGS, heights[k]);
    SendMessageA(h, LB_SETCURSEL, 3, 0);
    for (i = 0; i < (k ? 1 : 6); i++) {
      call(fn(5890), plain, 2, 0, i % 3, 0, 0);
      call(fn(2615), plain, 2, 0, i < 3, 0, 0);
      note("check %d enabled %d", i % 3, i < 3);
      pixels(h, 0, 16);
    }
    if (!k) {
      SendMessageA(h, LB_SETCURSEL, 1, 0);
      call(fn(2615), plain, 2, 1, 0, 0, 0);
      note("selected, disabled");
      pixels(h, 1, 16);
      call(fn(2615), plain, 2, 1, 1, 0, 0);
      note("selected");
      pixels(h, 1, 120);
      SetFocus(h);
      note("focus");
      pixels(h, 1, 120);
      SetFocus(NULL);
      SetWindowPos(h, NULL, 0, 0, 10, 180, SWP_NOMOVE | SWP_NOZORDER);
      SetWindowPos(h, NULL, 0, 0, 120, 180, SWP_NOMOVE | SWP_NOZORDER);
      EnableWindow(h, FALSE);
      note("list disabled");
      pixels(h, 0, 16);
      pixels(h, 1, 16);
      EnableWindow(h, TRUE);
      font = CreateFontA(-24, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, "Arial");
      SendMessageA(h, WM_SETFONT, p(font), 0);
      note("font: height=%d", SendMessageA(h, LB_GETITEMHEIGHT, 0, 0));
      pixels(h, 0, 16);
      note("set 10=%d", SendMessageA(h, LB_SETITEMHEIGHT, 0, 10));
      note("height=%d", SendMessageA(h, LB_GETITEMHEIGHT, 0, 0));
      for (i = 8; i < 15; i += 2) {
        HFONT little = CreateFontA(-i, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, "Arial");
        TEXTMETRICA tm;
        HDC dc = GetDC(h);
        HGDIOBJ old = SelectObject(dc, little);
        GetTextMetricsA(dc, &tm);
        SelectObject(dc, old);
        ReleaseDC(h, dc);
        SendMessageA(h, WM_SETFONT, p(little), 0);
        note("font %d: text %d item %d", i, tm.tmHeight,
             SendMessageA(h, LB_GETITEMHEIGHT, 0, 0));
      }
    }
    call(fn(2446), plain, 0, 0, 0, 0, 0);
  }
}
/* Several selected items: a click on a check and the space bar. */
static void several(void) {
  static DWORD styles[] = {LBS_MULTIPLESEL, LBS_EXTENDEDSEL};
  int i, k, n, height;
  for (k = 0; k < 2; k++) {
    HWND h;
    note("== several, style %x", styles[k]);
    construct(plain, plainvt);
    h = make(plain, LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | styles[k], 0);
    height = SendMessageA(h, LB_GETITEMHEIGHT, 0, 0);
    call(fn(2615), plain, 2, 2, 0, 0, 0);
    call(fn(5890), plain, 2, 1, 1, 0, 0);
    for (n = 0; n < 12; n++) {
      for (i = 0; i < 4; i++) SendMessageA(h, LB_SETSEL, i < 3, i);
      switch (n) {
        case 0: note("check of 0"); SendMessageA(h, WM_LBUTTONDOWN, 1, 5 | 5 << 16); break;
        case 1: note("check of 3"); SendMessageA(h, WM_LBUTTONDOWN, 1, 5 | (3 * height + 5) << 16); break;
        case 2: note("text of 3"); SendMessageA(h, WM_LBUTTONDOWN, 1, 60 | (3 * height + 5) << 16); break;
        case 3: note("check of 2"); SendMessageA(h, WM_LBUTTONDOWN, 1, 5 | (2 * height + 5) << 16); break;
        case 4: SendMessageA(h, LB_SETCARETINDEX, 1, 0); note("space on 1"); SendMessageA(h, WM_KEYDOWN, VK_SPACE, 0); break;
        case 5: SendMessageA(h, LB_SETCARETINDEX, 2, 0); note("space on 2"); SendMessageA(h, WM_KEYDOWN, VK_SPACE, 0); break;
        case 6: note("text of 2"); SendMessageA(h, WM_LBUTTONDOWN, 1, 60 | (2 * height + 5) << 16); break;
        case 7: note("second click on 2"); SendMessageA(h, WM_LBUTTONDBLCLK, 1, 5 | (2 * height + 5) << 16); break;
        case 8: note("second click on 1"); SendMessageA(h, WM_LBUTTONDBLCLK, 1, 5 | (height + 5) << 16); break;
        case 9: SendMessageA(h, LB_SETCARETINDEX, 3, 0); note("space on 3"); SendMessageA(h, WM_KEYDOWN, VK_SPACE, 0); break;
        case 10: note("below"); SendMessageA(h, WM_LBUTTONDOWN, 1, 5 | 150 << 16); break;
        case 11: SendMessageA(h, LB_SETSEL, 0, -1); SendMessageA(h, LB_SETCARETINDEX, 1, 0); note("space, none selected"); SendMessageA(h, WM_KEYDOWN, VK_SPACE, 0); break;
      }
      SendMessageA(h, WM_LBUTTONUP, 0, 5 | 5 << 16);
      for (i = 0; i < 4; i++)
        note("  %d check=%d selected=%d", i, call(fn(2937), plain, 1, i, 0, 0, 0),
             SendMessageA(h, LB_GETSEL, i, 0));
    }
    call(fn(2446), plain, 0, 0, 0, 0, 0);
  }
}
/* A list without strings and one with items of their own height. */
static void bare(void) {
  static DWORD styles[] = {LBS_OWNERDRAWFIXED, LBS_OWNERDRAWFIXED | LBS_SORT,
                           LBS_OWNERDRAWVARIABLE,
                           LBS_OWNERDRAWVARIABLE | LBS_HASSTRINGS};
  int i, k;
  HWND h;
  for (k = 0; k < 4; k++) {
    note("== style %x", styles[k]);
    construct_logged();
    log_list = 1;
    h = make(list, styles[k], 0);
    ValidateRect(h, NULL);
    log_list = 0;
    for (i = 0; i < 4; i++)
      note("data %d=%d height=%d", i, k < 3 ? SendMessageA(h, LB_GETITEMDATA, i, 0) : 0,
           SendMessageA(h, LB_GETITEMHEIGHT, i, 0));
    if (k < 3) {
      note("find 39=%d", SendMessageA(h, LB_FINDSTRING, -1, 39));
      note("exact 38=%d", SendMessageA(h, LB_FINDSTRINGEXACT, -1, 38));
      note("exact 39=%d", SendMessageA(h, LB_FINDSTRINGEXACT, -1, 39));
      note("exact 0=%d", SendMessageA(h, LB_FINDSTRINGEXACT, -1, 0));
      note("select 37=%d", SendMessageA(h, LB_SELECTSTRING, -1, 37));
      note("none=%d", SendMessageA(h, LB_FINDSTRING, -1, 5));
      note("insert=%d", SendMessageA(h, LB_INSERTSTRING, 1, 99));
      note("data=%d", SendMessageA(h, LB_GETITEMDATA, 1, 0));
      {
        DWORD text[8] = {0, 1, 2, 3, 4, 5, 6, 7};
        i = SendMessageA(h, LB_GETTEXT, 1, p(text));
        note("text=%d own=%d %d %d", i, text[0] != 99, text[1], text[2]);
        note("length=%d", SendMessageA(h, LB_GETTEXTLEN, 1, 0));
      }
      call(fn(5890), list, 2, 1, 2, 0, 0);
      note("set=%d", SendMessageA(h, LB_SETITEMDATA, 1, 98));
      note("data=%d check=%d", SendMessageA(h, LB_GETITEMDATA, 1, 0),
           call(fn(2937), list, 1, 1, 0, 0, 0));
    }
    note("set height=%d", SendMessageA(h, LB_SETITEMHEIGHT, 1, 9));
    note("height=%d", SendMessageA(h, LB_GETITEMHEIGHT, 1, 0));
    note("delete=%d", SendMessageA(h, LB_DELETESTRING, 0, 0));
    note("destroy");
    call(fn(2446), list, 0, 0, 0, 0, 0);
  }
}
static void others(void) {
  static DWORD scroll[64], button[64];
  RECT rc = {10, 90, 60, 110};
  DWORD target = fn(2078), parent = p(owner), place = p(&rc), name = p("Press");
  DWORD *b = button;
  char text[20];
  BOOL ok;
  HWND s;
  note("== button and scroll bar");
  call(fn(567), button, 0, 0, 0, 0, 0);
  __asm {
    push 55
    push parent
    push place
    push 0x50000000
    push name
    mov ecx, b
    call target
    mov ok, eax
  }
  note("create=%d hwnd=%d", ok, button[8] != 0);
  if (button[8]) {
    HWND h = (HWND)button[8];
    GetWindowRect(h, &rc);
    MapWindowPoints(NULL, top, (POINT *)&rc, 2);
    rect("place", &rc);
    GetWindowTextA(h, text, sizeof text);
    note("text=%s id=%d style=%x", text, GetDlgCtrlID(h),
         GetWindowLongA(h, GWL_STYLE));
    GetClassNameA(h, text, sizeof text);
    note("class=%s", text);
  }
  call(fn(609), button, 0, 0, 0, 0, 0);
  note("hwnd=%d", button[8] != 0);
  call(fn(567), scroll, 0, 0, 0, 0, 0);
  s = CreateWindowA("SCROLLBAR", "", WS_CHILD, 0, 0, 40, 10, top, NULL, app,
                    NULL);
  call(fn(6242), scroll, 1, p(s), 0, 0, 0);
  result("~CScrollBar", call(fn(783), scroll, 0, 0, 0, 0, 0) & 0);
  note("hwnd=%d window=%d", scroll[8] != 0, IsWindow(s) != 0);
}
static RECT *__fastcall Moved(DWORD *self, DWORD unused, RECT *out, RECT item,
                              RECT check) {
  OffsetRect(&check, 1, 2);
  *out = check;
  return out;
}
/* What a changed check repaints, the edge of its column, a state that the
   style doesn't have, a search from an item on, a font for a list without
   strings, and a check at another place. */
static void more(void) {
  static int styles[] = {BS_AUTOCHECKBOX, BS_AUTO3STATE};
  HWND h;
  RECT r;
  int i, k, height;
  note("== more");
  construct(plain, plainvt);
  h = make(plain, LBS_OWNERDRAWFIXED | LBS_HASSTRINGS, 0);
  height = SendMessageA(h, LB_GETITEMHEIGHT, 0, 0);
  for (i = 0; i < 4; i++) {
    PAINTSTRUCT ps;
    UpdateWindow(h);
    ValidateRect(h, NULL);
    if (i < 2) call(fn(5890), plain, 2, 1, i, 0, 0);
    else call(fn(2615), plain, 2, 1, i & 1, 0, 0);
    note("update=%d", GetUpdateRect(h, &r, FALSE));
    rect("update", &r);
    BeginPaint(h, &ps);
    note("erase=%d", ps.fErase);
    EndPaint(h, &ps);
  }
  SendMessageA(h, WM_SETREDRAW, FALSE, 0);
  call(fn(5890), plain, 2, 1, 1, 0, 0);
  note("no redraw: update=%d", GetUpdateRect(h, &r, FALSE));
  SendMessageA(h, WM_SETREDRAW, TRUE, 0);
  for (k = 0; k < 2; k++) {
    call(fn(5896), plain, 1, styles[k], 0, 0, 0);
    for (i = 0; i < 5; i++) {
      call(fn(5890), plain, 2, 0, i, 0, 0);
      SendMessageA(h, WM_LBUTTONDOWN, 1, 5 | 5 << 16);
      SendMessageA(h, WM_LBUTTONUP, 0, 5 | 5 << 16);
      note("style %d: %d -> %d", styles[k], i, call(fn(2937), plain, 1, 0, 0, 0, 0));
    }
  }
  for (i = 0; i < 15; i++) {
    call(fn(5890), plain, 2, 0, 0, 0, 0);
    SendMessageA(h, WM_LBUTTONDOWN, 1, i | 5 << 16);
    SendMessageA(h, WM_LBUTTONUP, 0, i | 5 << 16);
    note("at %d: %d", i, call(fn(2937), plain, 1, 0, 0, 0, 0));
  }
  plainvt[54] = p(Moved);
  note("moved");
  pixels(h, 0, 16);
  call(fn(2446), plain, 0, 0, 0, 0, 0);
  construct(plain, plainvt);
  h = make(plain, LBS_OWNERDRAWFIXED, 30);
  SendMessageA(h, WM_SETFONT, p(GetStockObject(ANSI_VAR_FONT)), 0);
  note("font: height=%d", SendMessageA(h, LB_GETITEMHEIGHT, 0, 0));
  SendMessageA(h, LB_SETITEMDATA, 0, 38);
  for (i = -1; i < 5; i++)
    note("find 38 after %d=%d exact %d", i, SendMessageA(h, LB_FINDSTRING, i, 38),
         SendMessageA(h, LB_FINDSTRINGEXACT, i, 38));
  call(fn(2446), plain, 0, 0, 0, 0, 0);
}
/* Windows that CCheckListBox::Create makes, and a click without focus. */
static void created(void) {
  static DWORD styles[] = {LBS_OWNERDRAWFIXED | LBS_HASSTRINGS,
                           LBS_OWNERDRAWFIXED, LBS_HASSTRINGS, 0};
  RECT rc = {5, 5, 125, 185};
  int i;
  note("== created");
  for (i = 0; i < 4; i++) {
    call(fn(288), plain, 0, 0, 0, 0, 0);
    note("style %x", styles[i]);
    result("Create", call(fn(2079), plain, 4, WS_CHILD | WS_VISIBLE | styles[i],
                          p(&rc), p(owner), 702));
    if (plain[8]) {
      HWND h = (HWND)plain[8];
      char *text = styles[i] & LBS_HASSTRINGS ? "one" : (char *)40;
      note("style=%x height=%d fields %d %d", GetWindowLongA(h, GWL_STYLE),
           SendMessageA(h, LB_GETITEMHEIGHT, 0, 0), plain[16], plain[17]);
      note("add=%d", SendMessageA(h, LB_ADDSTRING, 0, p(text)));
      call(fn(5890), plain, 2, 0, 1, 0, 0);
      note("check=%d data=%d", call(fn(2937), plain, 1, 0, 0, 0, 0),
           SendMessageA(h, LB_GETITEMDATA, 0, 0));
      call(fn(2615), plain, 2, 0, 0, 0, 0);
      note("focus moves=%d", GetFocus() != h &&
           (SendMessageA(h, WM_LBUTTONDOWN, 1, 5 | 5 << 16), GetFocus() == h));
      SendMessageA(h, WM_LBUTTONUP, 0, 0);
      SetFocus(NULL);
    }
    call(fn(2446), plain, 0, 0, 0, 0, 0);
  }
}
static BOOL __fastcall init(DWORD *self) {
  int i;
  top = CreateWindowA("STATIC", "Top", WS_POPUP | WS_VISIBLE, 0, 0, 200, 200,
                      NULL, NULL, app, NULL);
  SetWindowLongA(top, GWL_WNDPROC, (LONG)top_proc);
  call(fn(567), owner, 0, 0, 0, 0, 0);
  call(fn(6242), owner, 1, p(top), 0, 0, 0);
  if (GetProcAddress(mfc, (char *)288)) {
    call(fn(288), plain, 0, 0, 0, 0, 0);
    described();
    created();
  }
  construct_logged();
  box = CreateWindowA("LISTBOX", "",
                      WS_CHILD | WS_VISIBLE | LBS_NOTIFY | LBS_OWNERDRAWFIXED |
                          LBS_HASSTRINGS,
                      5, 5, 120, 80, top, (HMENU)700, app, NULL);
  former = (WNDPROC)SetWindowLongA(box, GWL_WNDPROC, (LONG)list_proc);
  note("subclass=%d", call(fn(6242), list, 1, p(box), 0, 0, 0));
  items();
  input();
  drawn();
  note("== reset");
  log_list = 1;
  SendMessageA(box, LB_RESETCONTENT, 0, 0);
  call(fn(2446), list, 0, 0, 0, 0, 0);
  log_list = 0;
  several();
  bare();
  others();
  more();
  call(fn(6320), owner, 0, 0, 0, 0, 0);
  DestroyWindow(top);
  note("done");
  return FALSE;
}
void start(void) {
  DWORD i;
  char cmd[] = "prb", path[MAX_PATH];
  mfc = LoadLibraryA("MFC42.DLL");
  app = GetModuleHandleA(NULL);
  if (!mfc || !GetModuleFileNameA(mfc, path, MAX_PATH)) ExitProcess(1);
  file = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, 0, NULL, CREATE_NEW, 0, NULL);
  if (file == INVALID_HANDLE_VALUE) ExitProcess(2);
  note("%s", path);
  call(fn(561), object, 1, 0, 0, 0, 0);
  for (i = 0; i < 41; i++) methods[i] = ((DWORD *)object[0])[i];
  methods[22] = p(init);
  object[0] = p(methods);
  ((DWORD(WINAPI *)(HMODULE, DWORD, char *, DWORD))fn(1576))(app, 0, cmd, 7);
  CloseHandle(file);
  ExitProcess(0);
}
