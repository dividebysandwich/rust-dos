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
#endif

static char line[200];
static HFILE out;
static HWND lb, multi, multi2, cb;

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

static void cbstate(const char *what, LONG r)
{
    wsprintf(line, "%s ret=%ld cursel=%ld count=%ld textlen=%ld data=%lx,%lx,%lx\r\n",
             (LPSTR)what, r, snd(cb, CB_GETCURSEL, 0, 0), snd(cb, CB_GETCOUNT, 0, 0),
             (LONG)GetWindowTextLength(cb), snd(cb, CB_GETITEMDATA, 0, 0),
             snd(cb, CB_GETITEMDATA, 1, 0), snd(cb, CB_GETITEMDATA, 2, 0));
    put(line);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    OFSTRUCT of;
    HWND top;
    char buf[32];
    LONG r;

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

    put("done\r\n");
    _lclose(out);
    DestroyWindow(top);
    if (lstrcmpi(cmd, "stay") != 0) ExitWindows(0, 0);
    return 0;
}
