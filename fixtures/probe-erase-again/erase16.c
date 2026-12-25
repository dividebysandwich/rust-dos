/* ERASE16.EXE: what becomes of an erase that a Win16 program's window
 * didn't do, as part 2 of erainv.c asks for a Win32 one. The program is
 * marked for Windows 3.x. Writes C:\PRB\ERASE16.TXT. */
#include <windows.h>
#include <string.h>

static HFILE out;
static char line[200];
static HWND hwnd;
static LRESULT answer;
static int erases;

LRESULT CALLBACK __export proc(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    if (m == WM_ERASEBKGND) {
        erases++;
        return answer;
    }
    return DefWindowProc(w, m, wp, lp);
}

static void put(void)
{
    _lwrite(out, line, lstrlen(line));
}

static void paint(LPCSTR what)
{
    PAINTSTRUCT ps;
    int n = erases;
    BeginPaint(hwnd, &ps);
    EndPaint(hwnd, &ps);
    wsprintf(line, "  %s: BeginPaint sends %d, fErase %d, rcPaint %d,%d,%d,%d\r\n", what,
             erases - n, ps.fErase != 0, ps.rcPaint.left, ps.rcPaint.top, ps.rcPaint.right,
             ps.rcPaint.bottom);
    put();
}

static void then_false(void)
{
    InvalidateRect(hwnd, NULL, FALSE);
    paint("invalidated FALSE");
}

static void begin(HINSTANCE self, LPCSTR name)
{
    wsprintf(line, "%s\r\n", name);
    put();
    answer = 1;
    hwnd = CreateWindow("ERASE16", "", WS_POPUP, 20, 20, 100, 80, 0, 0, self, NULL);
    ShowWindow(hwnd, SW_SHOW);
    ValidateRect(hwnd, NULL);
    InvalidateRect(hwnd, NULL, TRUE);
    paint("invalidated TRUE, gives 1");
    answer = 0;
    InvalidateRect(hwnd, NULL, TRUE);
    paint("invalidated TRUE, gives 0");
}

int PASCAL WinMain(HINSTANCE self, HINSTANCE before, LPSTR args, int show)
{
    WNDCLASS c;
    int i, n;
    memset(&c, 0, sizeof(c));
    c.lpfnWndProc = proc;
    c.hInstance = self;
    c.lpszClassName = "ERASE16";
    c.hbrBackground = GetStockObject(WHITE_BRUSH);
    RegisterClass(&c);
    out = _lcreat("C:\\PRB\\ERASE16.TXT", 0);

    begin(self, "again and again");
    then_false();
    then_false();
    paint("nothing to paint");
    then_false();
    answer = 1;
    then_false();
    InvalidateRect(hwnd, NULL, TRUE);
    paint("invalidated TRUE, gives 1");
    then_false();
    DestroyWindow(hwnd);

    begin(self, "ValidateRect");
    ValidateRect(hwnd, NULL);
    then_false();
    DestroyWindow(hwnd);

    for (i = 0; i < 2; i++) {
        begin(self, "hidden, and shown without a redraw");
        ShowWindow(hwnd, SW_HIDE);
        if (i)
            paint("hidden");
        n = erases;
        SetWindowPos(hwnd, 0, 0, 0, 0, 0, SWP_SHOWWINDOW | SWP_NOREDRAW | SWP_NOSIZE | SWP_NOMOVE
                     | SWP_NOZORDER | SWP_NOACTIVATE);
        wsprintf(line, "  the show sends %d\r\n", erases - n);
        put();
        then_false();
        DestroyWindow(hwnd);
    }

    lstrcpy(line, "done\r\n");
    put();
    _lclose(out);
    return 0;
}
