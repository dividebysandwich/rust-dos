/* ERAINV.EXE: a window that invalidates itself while BeginPaint has it
 * erase its background, or while it paints. Writes C:\PRB\ERAINV.TXT. */
#include <windows.h>

static HANDLE out;
static char line[512];
static HWND hwnd;
static int answer, in_erase, in_paint, partly, painting, armed;
static int paints, erases, timers, before_timer, ask_defproc;
static char first[64];

/* 0 nothing, 1 InvalidateRect(FALSE), 2 InvalidateRect(TRUE) */
static void again(int how)
{
    RECT part = { 10, 10, 40, 40 };
    if (how && armed)
        InvalidateRect(hwnd, partly ? &part : NULL, how == 2);
}

static LRESULT CALLBACK proc(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    switch (m) {
    case WM_ERASEBKGND:
        erases++;
        if (painting)
            again(in_erase);
        return ask_defproc ? DefWindowProcA(w, m, wp, lp) : answer;
    case WM_PAINT: {
        PAINTSTRUCT ps;
        char t[16];
        paints++;
        painting = 1;
        BeginPaint(w, &ps);
        painting = 0;
        if (paints <= 3) {
            wsprintfA(t, " %d:%ld,%ld,%ld,%ld", ps.fErase != 0, ps.rcPaint.left, ps.rcPaint.top,
                    ps.rcPaint.right, ps.rcPaint.bottom);
            lstrcatA(first, t);
        }
        again(in_paint);
        EndPaint(w, &ps);
        return 0;
    }
    case WM_TIMER:
        if (!timers++)
            before_timer = paints;
        return 0;
    }
    return DefWindowProcA(w, m, wp, lp);
}

static void put(void)
{
    DWORD n;
    WriteFile(out, line, lstrlenA(line), &n, NULL);
}

static void run(void)
{
    static const char *how[] = { "no", "FALSE", "TRUE" };
    MSG msg;
    DWORD end;
    armed = 0;
    hwnd = CreateWindowExA(0, "ERAINV", "", WS_POPUP | WS_VISIBLE, 20, 20, 100, 80, 0, 0, 0, 0);
    ShowWindow(hwnd, SW_SHOW);
    UpdateWindow(hwnd);
    while (PeekMessageA(&msg, 0, 0, 0, PM_REMOVE))
        ;
    ValidateRect(hwnd, NULL);
    paints = erases = timers = before_timer = 0;
    first[0] = 0;
    armed = 1;
    InvalidateRect(hwnd, NULL, TRUE);
    SetTimer(hwnd, 1, 100, NULL);
    end = GetTickCount() + 1000;
    while (GetTickCount() < end && paints < 200)
        if (PeekMessageA(&msg, 0, 0, 0, PM_REMOVE))
            DispatchMessageA(&msg);
    KillTimer(hwnd, 1);
    wsprintfA(line, "erase gives %d, InvalidateRect of %s: in WM_ERASEBKGND %s, in WM_PAINT %s\r\n",
            answer, partly ? "a part" : "all", how[in_erase], how[in_paint]);
    put();
    wsprintfA(line, "  WM_PAINT %d%s, WM_ERASEBKGND %d%s, a timer %s\r\n  first fErase:rcPaint%s\r\n",
            paints >= 200 ? 200 : paints, paints >= 200 ? " or more" : "", erases >= 199 ? 199 : erases,
            erases >= 199 ? " or more" : "", timers ? "came" : "didn't come", first);
    put();
    armed = 0;
    DestroyWindow(hwnd);
}

/* Part 2: what becomes of an erase that the window didn't do. Its
 * WM_ERASEBKGND gives 0, as DefWindowProc's does without a class brush. */
static void paint(const char *what)
{
    PAINTSTRUCT ps;
    int n = erases;
    HDC dc = BeginPaint(hwnd, &ps);
    EndPaint(hwnd, &ps);
    wsprintfA(line, "  %s: BeginPaint sends %d, fErase %d, rcPaint %ld,%ld,%ld,%ld\r\n", what, erases - n,
              ps.fErase != 0, ps.rcPaint.left, ps.rcPaint.top, ps.rcPaint.right, ps.rcPaint.bottom);
    put();
    (void)dc;
}

static void sent(const char *what, int n)
{
    wsprintfA(line, "  %s sends %d\r\n", what, erases - n);
    put();
}

static void begin(const char *name, int kept)
{
    MSG msg;
    answer = 0;
    hwnd = CreateWindowExA(0, "ERAINV", "", WS_POPUP, 20, 20, 100, 80, 0, 0, 0, 0);
    ShowWindow(hwnd, SW_SHOW);
    ValidateRect(hwnd, NULL);
    while (PeekMessageA(&msg, 0, 0, 0, PM_REMOVE))
        ;
    wsprintfA(line, "%s\r\n", name);
    put();
    if (kept) {
        InvalidateRect(hwnd, NULL, TRUE);
        paint("invalidated TRUE");
    }
}

/* A window that did its first erases. */
static void done(const char *name)
{
    begin(name, 0);
    answer = 1;
    InvalidateRect(hwnd, NULL, TRUE);
    paint("invalidated TRUE, gives 1");
}

static void then_false(void)
{
    InvalidateRect(hwnd, NULL, FALSE);
    paint("invalidated FALSE");
}

/* Shows a window and draws nothing. */
#define SHOW_ONLY (SWP_SHOWWINDOW | SWP_NOREDRAW | SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE)

static void part2(void)
{
    HWND parent;
    int n;
    begin("again and again", 1);
    InvalidateRect(hwnd, NULL, FALSE);
    paint("invalidated FALSE");
    InvalidateRect(hwnd, NULL, FALSE);
    paint("invalidated FALSE");
    paint("nothing to paint");
    InvalidateRect(hwnd, NULL, FALSE);
    paint("invalidated FALSE");
    DestroyWindow(hwnd);

    begin("then an erase that is done", 1);
    answer = 1;
    InvalidateRect(hwnd, NULL, FALSE);
    paint("invalidated FALSE, would give 1");
    InvalidateRect(hwnd, NULL, TRUE);
    paint("invalidated TRUE, gives 1");
    InvalidateRect(hwnd, NULL, FALSE);
    paint("invalidated FALSE");
    DestroyWindow(hwnd);

    begin("ValidateRect", 1);
    ValidateRect(hwnd, NULL);
    InvalidateRect(hwnd, NULL, FALSE);
    paint("validated, invalidated FALSE");
    DestroyWindow(hwnd);

    begin("ValidateRect of an update region", 1);
    InvalidateRect(hwnd, NULL, FALSE);
    ValidateRect(hwnd, NULL);
    InvalidateRect(hwnd, NULL, FALSE);
    paint("invalidated, validated, invalidated FALSE");
    DestroyWindow(hwnd);

    begin("RDW_VALIDATE | RDW_NOERASE", 1);
    RedrawWindow(hwnd, NULL, 0, RDW_VALIDATE | RDW_NOERASE);
    InvalidateRect(hwnd, NULL, FALSE);
    paint("invalidated FALSE");
    DestroyWindow(hwnd);

    begin("hidden and shown", 1);
    ShowWindow(hwnd, SW_HIDE);
    n = erases;
    ShowWindow(hwnd, SW_SHOWNA);
    sent("the show", n);
    paint("shown");
    InvalidateRect(hwnd, NULL, FALSE);
    paint("invalidated FALSE");
    DestroyWindow(hwnd);

    begin("hidden, and shown without a redraw", 1);
    ShowWindow(hwnd, SW_HIDE);
    paint("hidden");
    n = erases;
    SetWindowPos(hwnd, 0, 0, 0, 0, 0, SHOW_ONLY);
    sent("the show", n);
    InvalidateRect(hwnd, NULL, FALSE);
    paint("invalidated FALSE");
    DestroyWindow(hwnd);

    begin("a child of a window that hides", 0);
    parent = hwnd;
    hwnd = CreateWindowExA(0, "ERAINV", "", WS_CHILD | WS_VISIBLE, 10, 10, 50, 40, parent, 0, 0, 0);
    InvalidateRect(hwnd, NULL, TRUE);
    paint("invalidated TRUE");
    ShowWindow(parent, SW_HIDE);
    n = erases;
    SetWindowPos(parent, 0, 0, 0, 0, 0, SHOW_ONLY);
    sent("the show", n);
    InvalidateRect(hwnd, NULL, FALSE);
    paint("invalidated FALSE");
    DestroyWindow(parent);

    begin("an erase from the show", 0);
    InvalidateRect(hwnd, NULL, FALSE);
    paint("invalidated FALSE");
    DestroyWindow(hwnd);

    begin("RDW_ERASENOW", 0);
    n = erases;
    RedrawWindow(hwnd, NULL, 0, RDW_INVALIDATE | RDW_ERASE | RDW_ERASENOW);
    sent("RDW_ERASENOW", n);
    paint("first");
    InvalidateRect(hwnd, NULL, FALSE);
    paint("invalidated FALSE");
    DestroyWindow(hwnd);

    begin("RDW_ERASENOW after BeginPaint's", 1);
    InvalidateRect(hwnd, NULL, FALSE);
    n = erases;
    RedrawWindow(hwnd, NULL, 0, RDW_ERASENOW);
    sent("RDW_ERASENOW", n);
    paint("then");
    DestroyWindow(hwnd);

    begin("GetUpdateRect(TRUE)", 1);
    InvalidateRect(hwnd, NULL, FALSE);
    n = erases;
    GetUpdateRect(hwnd, NULL, TRUE);
    sent("GetUpdateRect", n);
    paint("then");
    DestroyWindow(hwnd);
}

/* One undone erase after the window did the ones before, by who sent it,
 * and one that is done after an undone one. */
static void part3(void)
{
    RECT part = { 10, 10, 40, 40 };
    HWND cover;
    HBRUSH brush;
    HRGN region;
    HDC dc;
    int i, n;

    done("BeginPaint's erase undone");
    answer = 0;
    InvalidateRect(hwnd, NULL, TRUE);
    paint("invalidated TRUE, gives 0");
    then_false();
    DestroyWindow(hwnd);

    done("RDW_ERASENOW's erase undone");
    answer = 0;
    n = erases;
    RedrawWindow(hwnd, NULL, 0, RDW_INVALIDATE | RDW_ERASE | RDW_ERASENOW);
    sent("RDW_ERASENOW", n);
    paint("then");
    then_false();
    DestroyWindow(hwnd);

    done("GetUpdateRect's erase undone");
    answer = 0;
    InvalidateRect(hwnd, NULL, TRUE);
    n = erases;
    GetUpdateRect(hwnd, NULL, TRUE);
    sent("GetUpdateRect", n);
    paint("then");
    then_false();
    DestroyWindow(hwnd);

    done("GetUpdateRgn's erase undone");
    answer = 0;
    InvalidateRect(hwnd, NULL, TRUE);
    region = CreateRectRgn(0, 0, 0, 0);
    n = erases;
    GetUpdateRgn(hwnd, region, TRUE);
    sent("GetUpdateRgn", n);
    DeleteObject(region);
    paint("then");
    then_false();
    DestroyWindow(hwnd);

    done("ScrollWindowEx's erase undone");
    answer = 0;
    n = erases;
    ScrollWindowEx(hwnd, 0, 10, NULL, NULL, 0, NULL, SW_INVALIDATE | SW_ERASE);
    sent("ScrollWindowEx", n);
    paint("then");
    then_false();
    DestroyWindow(hwnd);

    done("the program's own WM_ERASEBKGND undone");
    answer = 0;
    dc = GetDC(hwnd);
    SendMessageA(hwnd, WM_ERASEBKGND, (WPARAM)dc, 0);
    ReleaseDC(hwnd, dc);
    then_false();
    DestroyWindow(hwnd);

    begin("the program's own WM_ERASEBKGND done", 1);
    answer = 1;
    dc = GetDC(hwnd);
    SendMessageA(hwnd, WM_ERASEBKGND, (WPARAM)dc, 0);
    ReleaseDC(hwnd, dc);
    then_false();
    DestroyWindow(hwnd);

    begin("RDW_ERASENOW's erase done", 1);
    answer = 1;
    n = erases;
    RedrawWindow(hwnd, NULL, 0, RDW_INVALIDATE | RDW_ERASE | RDW_ERASENOW);
    sent("RDW_ERASENOW", n);
    paint("then");
    DestroyWindow(hwnd);

    begin("the show's erase done", 1);
    answer = 1;
    ShowWindow(hwnd, SW_HIDE);
    n = erases;
    ShowWindow(hwnd, SW_SHOWNA);
    sent("the show", n);
    paint("shown");
    DestroyWindow(hwnd);

    begin("RDW_VALIDATE | RDW_NOERASE of an update region", 1);
    InvalidateRect(hwnd, NULL, FALSE);
    RedrawWindow(hwnd, NULL, 0, RDW_VALIDATE | RDW_NOERASE);
    then_false();
    DestroyWindow(hwnd);

    begin("RDW_VALIDATE | RDW_NOERASE of a part of one", 1);
    InvalidateRect(hwnd, NULL, FALSE);
    RedrawWindow(hwnd, &part, 0, RDW_VALIDATE | RDW_NOERASE);
    paint("the rest");
    then_false();
    DestroyWindow(hwnd);

    done("RDW_VALIDATE | RDW_NOERASE of an erase that waits");
    answer = 0;
    InvalidateRect(hwnd, NULL, TRUE);
    RedrawWindow(hwnd, &part, 0, RDW_VALIDATE | RDW_NOERASE);
    paint("the rest");
    then_false();
    DestroyWindow(hwnd);

    for (i = 0; i < 2; i++) {
        if (i)
            begin("covered, its last erase undone", 1);
        else
            done("covered, its last erase done");
        cover = CreateWindowExA(WS_EX_TOPMOST, "STATIC", "", WS_POPUP | WS_VISIBLE, 10, 10, 200,
                                200, 0, 0, 0, 0);
        answer = 0;
        InvalidateRect(hwnd, NULL, TRUE);
        paint("invalidated TRUE");
        ShowWindow(cover, SW_HIDE);
        paint("uncovered");
        then_false();
        DestroyWindow(cover);
        DestroyWindow(hwnd);
    }

    for (i = 0; i < 2; i++) {
        if (i)
            begin("minimized, its last erase undone", 1);
        else
            done("minimized, its last erase done");
        answer = 0;
        ShowWindow(hwnd, SW_MINIMIZE);
        InvalidateRect(hwnd, NULL, TRUE);
        paint("invalidated TRUE");
        answer = 1;
        ShowWindow(hwnd, SW_RESTORE);
        paint("restored, would give 1");
        then_false();
        DestroyWindow(hwnd);
    }

    begin("hidden, not painted, and shown without a redraw", 1);
    ShowWindow(hwnd, SW_HIDE);
    n = erases;
    SetWindowPos(hwnd, 0, 0, 0, 0, 0, SHOW_ONLY);
    sent("the show", n);
    then_false();
    DestroyWindow(hwnd);

    done("the same, once erased before");
    answer = 0;
    InvalidateRect(hwnd, NULL, TRUE);
    paint("invalidated TRUE, gives 0");
    ShowWindow(hwnd, SW_HIDE);
    n = erases;
    SetWindowPos(hwnd, 0, 0, 0, 0, 0, SHOW_ONLY);
    sent("the show", n);
    then_false();
    DestroyWindow(hwnd);

    begin("DefWindowProc's erase", 1);
    ask_defproc = 1;
    InvalidateRect(hwnd, NULL, TRUE);
    paint("with a class brush");
    then_false();
    brush = (HBRUSH)SetClassLongA(hwnd, GCL_HBRBACKGROUND, 0);
    then_false();
    InvalidateRect(hwnd, NULL, TRUE);
    paint("without one, invalidated TRUE");
    SetClassLongA(hwnd, GCL_HBRBACKGROUND, (LONG)brush);
    then_false();
    ask_defproc = 0;
    DestroyWindow(hwnd);
}

static HWND cover_it(int width)
{
    return CreateWindowExA(WS_EX_TOPMOST, "STATIC", "", WS_POPUP | WS_VISIBLE, 10, 10, width, 200,
                           0, 0, 0, 0);
}

/* The cover goes, and the window under it isn't to paint for it. */
static void uncover(HWND cover)
{
    SetWindowPos(cover, 0, 0, 0, 0, 0, SWP_HIDEWINDOW | SWP_NOREDRAW | SWP_NOSIZE | SWP_NOMOVE
                 | SWP_NOZORDER | SWP_NOACTIVATE);
    DestroyWindow(cover);
}

/* A window with this style that didn't do its last erase. */
static void styled(const char *name, DWORD style)
{
    begin(name, 0);
    DestroyWindow(hwnd);
    hwnd = CreateWindowExA(0, "ERAINV", "", WS_POPUP | style, 20, 20, 100, 80, 0, 0, 0, 0);
    ShowWindow(hwnd, SW_SHOW);
    ValidateRect(hwnd, NULL);
    InvalidateRect(hwnd, NULL, TRUE);
    paint("invalidated TRUE");
}

/* What ends an undone erase while there is nothing to erase on. */
static void part4(void)
{
    static const char *how[] = { "nothing", "InvalidateRect(FALSE)", "InvalidateRect(TRUE)",
        "RDW_ERASENOW", "GetUpdateRect" };
    RECT part = { 10, 10, 40, 40 }, border = { -1, -1, 100, 0 }, r;
    HWND cover, child;
    int i, n;

    for (i = 0; i < 3; i++) {
        begin("minimized after an undone erase", 1);
        ShowWindow(hwnd, SW_MINIMIZE);
        GetWindowRect(hwnd, &r);
        wsprintfA(line, "  at %ld,%ld, then %s\r\n", r.left, r.top, how[i]);
        put();
        if (i)
            InvalidateRect(hwnd, NULL, i == 2);
        paint("minimized");
        DestroyWindow(hwnd);
    }

    for (i = 0; i < 5; i++) {
        begin("covered after an undone erase", 1);
        cover = cover_it(200);
        wsprintfA(line, "  then %s\r\n", how[i]);
        put();
        n = erases;
        if (i == 3)
            RedrawWindow(hwnd, NULL, 0, RDW_INVALIDATE | RDW_ERASE | RDW_ERASENOW);
        else if (i)
            InvalidateRect(hwnd, NULL, i != 1);
        if (i == 4)
            GetUpdateRect(hwnd, NULL, TRUE);
        if (i >= 3)
            sent("covered, the call", n);
        else
            paint("covered");
        uncover(cover);
        then_false();
        DestroyWindow(hwnd);
    }

    begin("a part covered after an undone erase", 1);
    cover = cover_it(60);
    InvalidateRect(hwnd, &part, TRUE);
    paint("invalidated TRUE under the cover");
    uncover(cover);
    then_false();
    DestroyWindow(hwnd);

    styled("only the border, after an undone erase", WS_BORDER);
    RedrawWindow(hwnd, &border, 0, RDW_INVALIDATE | RDW_ERASE | RDW_FRAME);
    paint("its border invalidated");
    then_false();
    DestroyWindow(hwnd);

    for (i = 0; i < 2; i++) {
        styled("WS_CLIPCHILDREN, under its own child", WS_CLIPCHILDREN);
        child = CreateWindowExA(0, "STATIC", "", WS_CHILD, 0, 0, 100, 80, hwnd, 0, 0, 0);
        SetWindowPos(child, 0, 0, 0, 0, 0, SHOW_ONLY);
        ValidateRect(hwnd, NULL);
        InvalidateRect(hwnd, NULL, i);
        paint(i ? "covered, invalidated TRUE" : "covered, invalidated FALSE");
        SetWindowPos(child, 0, 0, 0, 0, 0, SWP_HIDEWINDOW | SWP_NOREDRAW | SWP_NOSIZE | SWP_NOMOVE
                     | SWP_NOZORDER | SWP_NOACTIVATE);
        then_false();
        DestroyWindow(hwnd);
    }

    for (i = 0; i < 2; i++) {
        begin(i ? "RDW_VALIDATE | RDW_NOERASE of an erase after an undone one"
                : "ValidateRect of an erase after an undone one", 1);
        InvalidateRect(hwnd, NULL, TRUE);
        if (i)
            RedrawWindow(hwnd, NULL, 0, RDW_VALIDATE | RDW_NOERASE);
        else
            ValidateRect(hwnd, NULL);
        then_false();
        DestroyWindow(hwnd);
    }

    begin("ScrollWindow", 0);
    answer = 1;
    n = erases;
    ScrollWindow(hwnd, 0, 10, NULL, NULL);
    sent("ScrollWindow", n);
    paint("then");
    DestroyWindow(hwnd);

    begin("ScrollWindowEx with a child", 0);
    cover = hwnd;
    child = CreateWindowExA(0, "ERAINV", "", WS_CHILD | WS_VISIBLE, 10, 10, 50, 40, cover, 0, 0, 0);
    ValidateRect(cover, NULL);
    ValidateRect(child, NULL);
    answer = 1;
    n = erases;
    ScrollWindowEx(cover, 0, 10, NULL, NULL, 0, NULL, SW_INVALIDATE | SW_ERASE | SW_SCROLLCHILDREN);
    sent("ScrollWindowEx", n);
    paint("then the window");
    hwnd = child;
    paint("then its child");
    DestroyWindow(cover);
}

void start(void)
{
    static WNDCLASSA c;
    c.lpfnWndProc = proc;
    c.lpszClassName = "ERAINV";
    c.hbrBackground = (HBRUSH)GetStockObject(WHITE_BRUSH);
    RegisterClassA(&c);
    out = CreateFileA("C:\\PRB\\ERAINV.TXT", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    for (answer = 0; answer < 2; answer++)
        for (partly = 0; partly < 2; partly++) {
            for (in_erase = 0; in_erase < 3; in_erase++)
                run();
            in_erase = 0;
            for (in_paint = 1; in_paint < 3; in_paint++)
                run();
            in_paint = 0;
        }
    part2();
    part3();
    part4();
    lstrcpyA(line, "done\r\n");
    put();
    CloseHandle(out);
    ExitProcess(0);
}
