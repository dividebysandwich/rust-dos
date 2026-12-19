/* lbindex.c: what a list box and a combo box do with an index of -1
 * (0xFFFF in a Win16 wParam, or in LOWORD(lParam) for LB_SETSEL) and
 * with one past the end, sent from a Win16 program.
 * Each line names the message, what it returns and the state after it.
 * Built as a Win32 program, it sends -1 where the Win16 one sends FFFFh.
 * The results go to C:\PRB\LBINDEX.TXT (LBIDX32.TXT for Win32), then
 * Windows exits ("stay": it stays).
 * Build: wcl -bt=windows -l=windows -zW lbindex.c
 *        wcl386 -bt=nt -l=nt_win -fe=lbidx32.exe lbindex.c */
#include <windows.h>

#ifdef __NT__
#define NEG1 ((WPARAM)-1)
#define NEG2 ((WPARAM)-2)
#define NEG1L ((LPARAM)-1)
#define LOG "C:\\PRB\\LBIDX32.TXT"
#else
#define NEG1 0xFFFF
#define NEG2 0xFFFE
#define NEG1L MAKELPARAM(0xFFFF, 0)
#define LOG "C:\\PRB\\LBINDEX.TXT"
#ifndef LB_SETANCHORINDEX
#define LB_SETANCHORINDEX (WM_USER + 29)
#define LB_GETANCHORINDEX (WM_USER + 30)
#endif
#endif

static char line[200];
static HFILE out;
static HWND lb, multi, multi2, cb;
static HWND top;
static HINSTANCE hinst;

static void put(const char *s) { _lwrite(out, s, lstrlen(s)); }

static LONG snd(HWND h, UINT m, WPARAM w, LPARAM l) { return SendMessage(h, m, w, l); }

static void fill(HWND h, int combo)
{
    snd(h, combo ? CB_RESETCONTENT : LB_RESETCONTENT, 0, 0);
    snd(h, combo ? CB_ADDSTRING : LB_ADDSTRING, 0, (LPARAM)(LPSTR) "a");
    snd(h, combo ? CB_ADDSTRING : LB_ADDSTRING, 0, (LPARAM)(LPSTR) "b");
    snd(h, combo ? CB_ADDSTRING : LB_ADDSTRING, 0, (LPARAM)(LPSTR) "c");
    snd(h, combo ? CB_SETITEMDATA : LB_SETITEMDATA, 0, 0x100);
    snd(h, combo ? CB_SETITEMDATA : LB_SETITEMDATA, 1, 0x101);
    snd(h, combo ? CB_SETITEMDATA : LB_SETITEMDATA, 2, 0x102);
}

static void lbstate(const char *what, LONG r)
{
    wsprintf(line, "%s ret=%ld cursel=%ld count=%ld top=%ld caret=%ld data=%lx,%lx,%lx\r\n",
             (LPSTR)what, r, snd(lb, LB_GETCURSEL, 0, 0), snd(lb, LB_GETCOUNT, 0, 0),
             snd(lb, LB_GETTOPINDEX, 0, 0), snd(lb, LB_GETCARETINDEX, 0, 0),
             snd(lb, LB_GETITEMDATA, 0, 0), snd(lb, LB_GETITEMDATA, 1, 0),
             snd(lb, LB_GETITEMDATA, 2, 0));
    put(line);
}

static void mstate_of(HWND multi, const char *what, LONG r)
{
    wsprintf(line, "%s ret=%ld selcount=%ld sel=%ld,%ld,%ld caret=%ld\r\n", (LPSTR)what, r,
             snd(multi, LB_GETSELCOUNT, 0, 0), snd(multi, LB_GETSEL, 0, 0),
             snd(multi, LB_GETSEL, 1, 0), snd(multi, LB_GETSEL, 2, 0),
             snd(multi, LB_GETCARETINDEX, 0, 0));
    put(line);
}

static void mstate(const char *what, LONG r) { mstate_of(multi, what, r); }

static void mstate2(const char *what, LONG r) { mstate_of(multi2, what, r); }

static void r_line(HWND h, const char *what, LONG r)
{
    wsprintf(line, "%s ret=%ld cursel=%ld textlen=%ld\r\n", (LPSTR)what, r,
             snd(h, CB_GETCURSEL, 0, 0), (LONG)GetWindowTextLength(h));
    put(line);
}

static void cbstate(const char *what, LONG r)
{
    wsprintf(line, "%s ret=%ld cursel=%ld count=%ld textlen=%ld data=%lx,%lx,%lx\r\n",
             (LPSTR)what, r, snd(cb, CB_GETCURSEL, 0, 0), snd(cb, CB_GETCOUNT, 0, 0),
             (LONG)GetWindowTextLength(cb), snd(cb, CB_GETITEMDATA, 0, 0),
             snd(cb, CB_GETITEMDATA, 1, 0), snd(cb, CB_GETITEMDATA, 2, 0));
    put(line);
}

/* A list box's selection, caret, top item and anchor. */
static void xstate(HWND h, const char *what, LONG r)
{
    wsprintf(line, "%s ret=%ld cursel=%ld selcount=%ld top=%ld caret=%ld anchor=%ld\r\n",
             (LPSTR)what, r, snd(h, LB_GETCURSEL, 0, 0), snd(h, LB_GETSELCOUNT, 0, 0),
             snd(h, LB_GETTOPINDEX, 0, 0), snd(h, LB_GETCARETINDEX, 0, 0),
             snd(h, LB_GETANCHORINDEX, 0, 0));
    put(line);
}

static void fill6(HWND h)
{
    snd(h, LB_RESETCONTENT, 0, 0);
    snd(h, LB_ADDSTRING, 0, (LPARAM)(LPSTR) "a");
    snd(h, LB_ADDSTRING, 0, (LPARAM)(LPSTR) "b");
    snd(h, LB_ADDSTRING, 0, (LPARAM)(LPSTR) "c");
    snd(h, LB_ADDSTRING, 0, (LPARAM)(LPSTR) "d");
    snd(h, LB_ADDSTRING, 0, (LPARAM)(LPSTR) "e");
    snd(h, LB_ADDSTRING, 0, (LPARAM)(LPSTR) "f");
}

static HWND child(const char *cls, DWORD style, int y, int h, int id)
{
    return CreateWindow(cls, "", WS_CHILD | WS_VISIBLE | style, 0, y, 100, h, top,
                        (HMENU)id, hinst, NULL);
}

/* A combo box's height (its window's) and CB_GETITEMHEIGHT -1 and 0. */
static void hstate(HWND h, const char *what, LONG r)
{
    RECT rc;
    GetWindowRect(h, &rc);
    wsprintf(line, "%s ret=%ld window=%d field=%ld items=%ld\r\n", (LPSTR)what, r,
             rc.bottom - rc.top, snd(h, CB_GETITEMHEIGHT, NEG1, 0),
             snd(h, CB_GETITEMHEIGHT, 0, 0));
    put(line);
}

static void more(void)
{
    HWND h;

    put("-- more\r\n");
    /* LB_SETSEL on a single-selection list box */
    fill(lb, 0);
    snd(lb, LB_SETCURSEL, 0, 0);
    xstate(lb, "single LB_SETSEL 1,1", snd(lb, LB_SETSEL, 1, 1));
    xstate(lb, "single LB_SETSEL 1,0xFFFF", snd(lb, LB_SETSEL, 1, NEG1L));
    xstate(lb, "single LB_SETSEL 0,0xFFFF", snd(lb, LB_SETSEL, 0, NEG1L));
    /* LB_SETTOPINDEX past the end */
    fill(lb, 0);
    xstate(lb, "LB_SETTOPINDEX 3", snd(lb, LB_SETTOPINDEX, 3, 0));
    xstate(lb, "LB_SETTOPINDEX 5", snd(lb, LB_SETTOPINDEX, 5, 0));
    xstate(lb, "LB_SETTOPINDEX 0x8000", snd(lb, LB_SETTOPINDEX, 0x8000, 0));
    /* LB_SETCARETINDEX -1 with the caret on a scrolled-to item */
    snd(lb, LB_SETTOPINDEX, 0, 0);
    xstate(lb, "LB_SETCARETINDEX 2", snd(lb, LB_SETCARETINDEX, 2, 0));
    xstate(lb, "LB_SETCARETINDEX 0xFFFF", snd(lb, LB_SETCARETINDEX, NEG1, 0));
    xstate(lb, "LB_SETCARETINDEX 0xFFFE", snd(lb, LB_SETCARETINDEX, NEG2, 0));
    xstate(lb, "LB_SETITEMDATA 0xFFFE", snd(lb, LB_SETITEMDATA, NEG2, 0x55));
    wsprintf(line, "data %lx,%lx,%lx\r\n", snd(lb, LB_GETITEMDATA, 0, 0),
             snd(lb, LB_GETITEMDATA, 1, 0), snd(lb, LB_GETITEMDATA, 2, 0));
    put(line);

    /* an extended-selection list box of six items, 40 high */
    h = child("LISTBOX", LBS_EXTENDEDSEL, 150, 40, 10);
    fill6(h);
    xstate(h, "x start", 0);
    xstate(h, "x LB_SETSEL 1,5", snd(h, LB_SETSEL, 1, 5));
    xstate(h, "x LB_SETCARETINDEX 0", snd(h, LB_SETCARETINDEX, 0, 0));
    xstate(h, "x LB_SETSEL 1,5 again", snd(h, LB_SETSEL, 1, 5));
    xstate(h, "x LB_SETSEL 0,5", snd(h, LB_SETSEL, 0, 5));
    xstate(h, "x LB_SETANCHORINDEX 2", snd(h, LB_SETANCHORINDEX, 2, 0));
    xstate(h, "x LB_SETANCHORINDEX 0xFFFF", snd(h, LB_SETANCHORINDEX, NEG1, 0));
    xstate(h, "x LB_SETCARETINDEX 0xFFFF", snd(h, LB_SETCARETINDEX, NEG1, 0));
    xstate(h, "x LB_SETSEL 0,0xFFFF", snd(h, LB_SETSEL, 0, NEG1L));
    xstate(h, "x LB_SETCARETINDEX 0xFFFF none", snd(h, LB_SETCARETINDEX, NEG1, 0));
#ifndef __NT__
    xstate(h, "x LB_SETSEL 1,(1,1)", snd(h, LB_SETSEL, 1, MAKELPARAM(1, 1)));
    xstate(h, "x LB_SETSEL 1,(2,0xFFFF)", snd(h, LB_SETSEL, 1, MAKELPARAM(2, 0xFFFF)));
#endif
    DestroyWindow(h);

    /* a multiple-selection list box of six items, 40 high */
    h = child("LISTBOX", LBS_MULTIPLESEL, 150, 40, 11);
    fill6(h);
    xstate(h, "m LB_SETSEL 1,1", snd(h, LB_SETSEL, 1, 1));
    xstate(h, "m LB_SETCARETINDEX 0", snd(h, LB_SETCARETINDEX, 0, 0));
    xstate(h, "m LB_SETSEL 1,1 again", snd(h, LB_SETSEL, 1, 1));
    xstate(h, "m LB_SETSEL 1,5", snd(h, LB_SETSEL, 1, 5));
    xstate(h, "m LB_SETCARETINDEX 0xFFFF", snd(h, LB_SETCARETINDEX, NEG1, 0));
    DestroyWindow(h);

    /* an empty list box */
    h = child("LISTBOX", LBS_EXTENDEDSEL, 150, 40, 12);
    xstate(h, "e LB_SETITEMDATA 0xFFFF", snd(h, LB_SETITEMDATA, NEG1, 0x55));
    xstate(h, "e LB_SETCARETINDEX 0xFFFF", snd(h, LB_SETCARETINDEX, NEG1, 0));
    xstate(h, "e LB_SETSEL 1,0xFFFF", snd(h, LB_SETSEL, 1, NEG1L));
    DestroyWindow(h);

    /* a drop-down combo box, with an edit */
    h = child("COMBOBOX", CBS_DROPDOWN, 150, 100, 13);
    fill(h, 1);
    snd(h, CB_SETCURSEL, 1, 0);
    r_line(h, "d CB_SETCURSEL 0xFFFF", snd(h, CB_SETCURSEL, NEG1, 0));
    hstate(h, "d heights", 0);
    DestroyWindow(h);
    h = child("COMBOBOX", CBS_SIMPLE, 150, 100, 14);
    fill(h, 1);
    hstate(h, "s heights", 0);
    DestroyWindow(h);

    /* drop-down list combo boxes: heights */
    h = child("COMBOBOX", CBS_DROPDOWNLIST, 150, 100, 15);
    fill(h, 1);
    hstate(h, "l heights", 0);
    hstate(h, "l CB_SETITEMHEIGHT 0xFFFF,30", snd(h, CB_SETITEMHEIGHT, NEG1, 30));
    hstate(h, "l CB_SETITEMHEIGHT 0xFFFF,0", snd(h, CB_SETITEMHEIGHT, NEG1, 0));
    hstate(h, "l CB_SETITEMHEIGHT 0xFFFF,255", snd(h, CB_SETITEMHEIGHT, NEG1, 255));
    hstate(h, "l CB_SETITEMHEIGHT 0xFFFF,256", snd(h, CB_SETITEMHEIGHT, NEG1, 256));
    hstate(h, "l CB_GETITEMHEIGHT 0xFFFE", snd(h, CB_GETITEMHEIGHT, NEG2, 0));
    DestroyWindow(h);
    h = child("COMBOBOX", CBS_DROPDOWNLIST, 150, 100, 16);
    snd(h, WM_SETFONT, (WPARAM)GetStockObject(ANSI_VAR_FONT), 0);
    fill(h, 1);
    hstate(h, "f heights (ANSI_VAR_FONT)", 0);
    DestroyWindow(h);
    h = child("COMBOBOX", CBS_DROPDOWNLIST | CBS_OWNERDRAWFIXED | CBS_HASSTRINGS, 150, 100, 17);
    fill(h, 1);
    hstate(h, "o heights (owner-drawn)", 0);
    DestroyWindow(h);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    OFSTRUCT of;
    char buf[32];
    LONG r;

    hinst = inst;
    out = OpenFile(LOG, &of, OF_CREATE | OF_WRITE);
    top = CreateWindow("STATIC", "lbindex", WS_OVERLAPPEDWINDOW, 0, 0, 300, 300, NULL, NULL,
                       inst, NULL);
    lb = CreateWindow("LISTBOX", "", WS_CHILD | WS_VISIBLE | LBS_NOTIFY | WS_VSCROLL, 0, 0, 100,
                      40, top, (HMENU)1, inst, NULL);
    multi = CreateWindow("LISTBOX", "", WS_CHILD | WS_VISIBLE | LBS_EXTENDEDSEL, 100, 0, 100, 60,
                         top, (HMENU)2, inst, NULL);
    multi2 = CreateWindow("LISTBOX", "", WS_CHILD | WS_VISIBLE | LBS_MULTIPLESEL, 200, 0, 100,
                          60, top, (HMENU)4, inst, NULL);
    cb = CreateWindow("COMBOBOX", "", WS_CHILD | WS_VISIBLE | CBS_DROPDOWNLIST, 0, 100, 100, 100,
                      top, (HMENU)3, inst, NULL);

    /* single-selection list box */
    fill(lb, 0);
    lbstate("start", 0);
    lbstate("LB_SETCURSEL 1", snd(lb, LB_SETCURSEL, 1, 0));
    lbstate("LB_SETCURSEL 0xFFFF", snd(lb, LB_SETCURSEL, NEG1, 0));
    snd(lb, LB_SETCURSEL, 1, 0);
    lbstate("LB_SETCURSEL 3", snd(lb, LB_SETCURSEL, 3, 0));
    lbstate("LB_SETCURSEL 0x8000", snd(lb, LB_SETCURSEL, 0x8000, 0));
    lbstate("LB_GETSEL 0xFFFF", snd(lb, LB_GETSEL, NEG1, 0));
    lbstate("LB_GETTEXTLEN 0xFFFF", snd(lb, LB_GETTEXTLEN, NEG1, 0));
    lstrcpy(buf, "unchanged");
    r = snd(lb, LB_GETTEXT, NEG1, (LPARAM)(LPSTR)buf);
    wsprintf(line, "LB_GETTEXT 0xFFFF ret=%ld buf=%s\r\n", r, (LPSTR)buf);
    put(line);
    lbstate("LB_GETITEMDATA 0xFFFF", snd(lb, LB_GETITEMDATA, NEG1, 0));
    lbstate("LB_SETITEMDATA 0xFFFF", snd(lb, LB_SETITEMDATA, NEG1, 0x77));
    fill(lb, 0);
    lbstate("LB_SETTOPINDEX 0xFFFF", snd(lb, LB_SETTOPINDEX, NEG1, 0));
    lbstate("LB_SETTOPINDEX 2", snd(lb, LB_SETTOPINDEX, 2, 0));
    lbstate("LB_SETTOPINDEX 0xFFFE", snd(lb, LB_SETTOPINDEX, NEG2, 0));
    lbstate("LB_SETCARETINDEX 0xFFFF", snd(lb, LB_SETCARETINDEX, NEG1, 0));
    lbstate("LB_SETCARETINDEX 2", snd(lb, LB_SETCARETINDEX, 2, 0));
    lbstate("LB_DELETESTRING 0xFFFF", snd(lb, LB_DELETESTRING, NEG1, 0));
    lbstate("LB_INSERTSTRING 0xFFFF", snd(lb, LB_INSERTSTRING, NEG1, (LPARAM)(LPSTR) "z"));
    lstrcpy(buf, "unchanged");
    r = snd(lb, LB_GETTEXT, 3, (LPARAM)(LPSTR)buf);
    wsprintf(line, "LB_GETTEXT 3 ret=%ld buf=%s\r\n", r, (LPSTR)buf);
    put(line);

    /* extended-selection list box */
    fill(multi, 0);
    mstate("start", 0);
    mstate("LB_SETSEL 1,0xFFFF", snd(multi, LB_SETSEL, 1, NEG1L));
    mstate("LB_SETSEL 0,0xFFFF", snd(multi, LB_SETSEL, 0, NEG1L));
    mstate("LB_SETSEL 1,1", snd(multi, LB_SETSEL, 1, 1));
    mstate("LB_SETSEL 1,0xFFFFFFFF", snd(multi, LB_SETSEL, 1, -1L));
    mstate("LB_SETSEL 0,0xFFFFFFFF", snd(multi, LB_SETSEL, 0, -1L));
    mstate("LB_SELITEMRANGE 1,0..2", snd(multi, LB_SELITEMRANGE, 1, MAKELPARAM(0, 2)));
    mstate("LB_SETCURSEL 0xFFFF", snd(multi, LB_SETCURSEL, NEG1, 0));
    mstate("LB_GETSEL 0xFFFF", snd(multi, LB_GETSEL, NEG1, 0));
    mstate("LB_SETCARETINDEX 0xFFFF", snd(multi, LB_SETCARETINDEX, NEG1, 0));
    mstate("LB_SETSEL 0,0xFFFF", snd(multi, LB_SETSEL, 0, NEG1L));
    mstate("LB_SETSEL 1,2", snd(multi, LB_SETSEL, 1, 2));
    mstate("LB_SETSEL 0,1", snd(multi, LB_SETSEL, 0, 1));
    mstate("LB_SETSEL 0,2", snd(multi, LB_SETSEL, 0, 2));

    /* multiple-selection list box */
    fill(multi2, 0);
    mstate2("start", 0);
    mstate2("LB_SETSEL 1,1", snd(multi2, LB_SETSEL, 1, 1));
    mstate2("LB_SETSEL 1,2", snd(multi2, LB_SETSEL, 1, 2));
    mstate2("LB_SETSEL 0,1", snd(multi2, LB_SETSEL, 0, 1));
    mstate2("LB_SETSEL 1,0xFFFF", snd(multi2, LB_SETSEL, 1, NEG1L));
    mstate2("LB_SETSEL 0,0xFFFF", snd(multi2, LB_SETSEL, 0, NEG1L));
    mstate2("LB_SETCARETINDEX 0xFFFF", snd(multi2, LB_SETCARETINDEX, NEG1, 0));

    /* drop-down list combo box */
    fill(cb, 1);
    cbstate("start", 0);
    cbstate("CB_SETCURSEL 1", snd(cb, CB_SETCURSEL, 1, 0));
    cbstate("CB_SETCURSEL 0xFFFF", snd(cb, CB_SETCURSEL, NEG1, 0));
    snd(cb, CB_SETCURSEL, 1, 0);
    cbstate("CB_SETCURSEL 3", snd(cb, CB_SETCURSEL, 3, 0));
    cbstate("CB_GETLBTEXTLEN 0xFFFF", snd(cb, CB_GETLBTEXTLEN, NEG1, 0));
    cbstate("CB_GETITEMDATA 0xFFFF", snd(cb, CB_GETITEMDATA, NEG1, 0));
    cbstate("CB_SETITEMDATA 0xFFFF", snd(cb, CB_SETITEMDATA, NEG1, 0x77));
    fill(cb, 1);
    cbstate("CB_DELETESTRING 0xFFFF", snd(cb, CB_DELETESTRING, NEG1, 0));
    wsprintf(line, "CB_GETITEMHEIGHT 0xFFFF ret=%ld\r\n", snd(cb, CB_GETITEMHEIGHT, NEG1, 0));
    put(line);
    wsprintf(line, "CB_GETITEMHEIGHT 0 ret=%ld\r\n", snd(cb, CB_GETITEMHEIGHT, 0, 0));
    put(line);
    r = snd(cb, CB_SETITEMHEIGHT, NEG1, 30);
    wsprintf(line, "CB_SETITEMHEIGHT 0xFFFF,30 ret=%ld field=%ld items=%ld\r\n", r,
             snd(cb, CB_GETITEMHEIGHT, NEG1, 0), snd(cb, CB_GETITEMHEIGHT, 0, 0));
    put(line);

    more();
    put("done\r\n");
    _lclose(out);
    DestroyWindow(top);
    if (lstrcmpi(cmd, "stay") != 0) ExitWindows(0, 0);
    return 0;
}
