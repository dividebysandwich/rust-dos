/* RIPPRB.EXE: what RedrawWindow's RDW_INTERNALPAINT and
   RDW_NOINTERNALPAINT do on Windows 98 SE, alone and with the other
   flags, for a parent window and its child (Wine's msg.c
   test_paint_messages, "WmParentOnlyPaint" and "WmParentPaint"). For
   each case it validates both windows, makes the calls, and logs
   GetUpdateRect, GetQueueStatus's QS_PAINT and the WM_PAINT messages
   each window gets, with BeginPaint's rectangle, until the queue is
   empty. Writes C:\RIPPRB\RIPPRB.TXT. Built without the C runtime
   (build.cmd). */
#include <windows.h>

static HANDLE log;
static HINSTANCE inst;
static HWND parent, child;
static int logging;

static void put(const char *fmt, ...)
{
    char line[512];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    SetFilePointer(log, 0, 0, FILE_END);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static const char *who(HWND h)
{
    return h == parent ? "parent" : h == child ? "child" : "other";
}

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM wp, LPARAM lp)
{
    if (m == WM_PAINT) {
        PAINTSTRUCT ps;
        BeginPaint(h, &ps);
        if (logging)
            put("  %s WM_PAINT rect %d,%d-%d,%d erase %d\r\n", who(h), ps.rcPaint.left,
                ps.rcPaint.top, ps.rcPaint.right, ps.rcPaint.bottom, ps.fErase);
        EndPaint(h, &ps);
        return 0;
    }
    if (logging && m == WM_ERASEBKGND)
        put("  %s WM_ERASEBKGND\r\n", who(h));
    if (logging && m == WM_NCPAINT)
        put("  %s WM_NCPAINT\r\n", who(h));
    return DefWindowProcA(h, m, wp, lp);
}

static void pump(void)
{
    MSG m;
    while (PeekMessageA(&m, 0, 0, 0, PM_REMOVE))
        DispatchMessageA(&m);
}

static void clean(void)
{
    pump();
    ValidateRect(parent, 0);
    ValidateRect(child, 0);
    RedrawWindow(parent, 0, 0, RDW_VALIDATE | RDW_NOINTERNALPAINT | RDW_ALLCHILDREN);
    pump();
}

static void pending(void)
{
    RECT r;
    put("  pending: parent update %d child update %d QS_PAINT %d\r\n",
        GetUpdateRect(parent, &r, FALSE), GetUpdateRect(child, &r, FALSE),
        (GetQueueStatus(QS_PAINT) & (QS_PAINT << 16)) != 0);
}

static void after(void)
{
    logging = 1;
    pump();
    logging = 0;
    put("  end\r\n");
}

static void rdw(const char *what, HWND h, UINT flags)
{
    BOOL r;
    put("%s:\r\n", what);
    logging = 1;
    r = RedrawWindow(h, 0, 0, flags);
    logging = 0;
    put("  returns %d\r\n", r);
    pending();
}

static void cases(const char *style)
{
    put("== parent %s\r\n", style);

    clean();
    rdw("INTERNALPAINT on parent", parent, RDW_INTERNALPAINT);
    after();

    clean();
    rdw("INTERNALPAINT|ALLCHILDREN on parent", parent, RDW_INTERNALPAINT | RDW_ALLCHILDREN);
    after();

    clean();
    rdw("INTERNALPAINT|NOCHILDREN on parent", parent, RDW_INTERNALPAINT | RDW_NOCHILDREN);
    after();

    clean();
    rdw("INTERNALPAINT on child", child, RDW_INTERNALPAINT);
    after();

    clean();
    rdw("INTERNALPAINT|INVALIDATE on parent", parent, RDW_INTERNALPAINT | RDW_INVALIDATE);
    after();

    clean();
    rdw("INTERNALPAINT on parent", parent, RDW_INTERNALPAINT);
    rdw("then NOINTERNALPAINT", parent, RDW_NOINTERNALPAINT);
    after();

    clean();
    rdw("INTERNALPAINT|ALLCHILDREN on parent", parent, RDW_INTERNALPAINT | RDW_ALLCHILDREN);
    rdw("then NOINTERNALPAINT|ALLCHILDREN", parent, RDW_NOINTERNALPAINT | RDW_ALLCHILDREN);
    after();

    clean();
    rdw("INTERNALPAINT on parent", parent, RDW_INTERNALPAINT);
    rdw("then VALIDATE|NOINTERNALPAINT", parent, RDW_VALIDATE | RDW_NOINTERNALPAINT);
    after();

    clean();
    rdw("INTERNALPAINT on parent", parent, RDW_INTERNALPAINT);
    rdw("then INVALIDATE|NOINTERNALPAINT", parent, RDW_INVALIDATE | RDW_NOINTERNALPAINT);
    after();

    clean();
    rdw("INTERNALPAINT on parent", parent, RDW_INTERNALPAINT);
    rdw("then VALIDATE", parent, RDW_VALIDATE);
    after();

    clean();
    rdw("INTERNALPAINT|NOINTERNALPAINT on parent", parent,
        RDW_INTERNALPAINT | RDW_NOINTERNALPAINT);
    after();

    clean();
    rdw("INTERNALPAINT|UPDATENOW on parent", parent, RDW_INTERNALPAINT | RDW_UPDATENOW);
    after();

    clean();
    rdw("INTERNALPAINT on parent", parent, RDW_INTERNALPAINT);
    put("UpdateWindow(parent):\r\n");
    logging = 1;
    UpdateWindow(parent);
    logging = 0;
    pending();
    after();
}

void start(void)
{
    WNDCLASSA wc = {0};

    log = CreateFileA("C:\\RIPPRB\\RIPPRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, 0, 0);
    inst = GetModuleHandleA(0);
    put("version %08X\r\n", GetVersion());
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.hbrBackground = (HBRUSH)(COLOR_BTNFACE + 1);
    wc.lpszClassName = "RipPrb";
    RegisterClassA(&wc);
    parent = CreateWindowExA(0, "RipPrb", "Parent", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 100,
                             100, 200, 200, 0, 0, inst, 0);
    child = CreateWindowExA(0, "RipPrb", "Child", WS_CHILD | WS_VISIBLE, 10, 10, 50, 50,
                            parent, 0, inst, 0);
    UpdateWindow(parent);

    cases("without WS_CLIPCHILDREN");
    SetWindowLongA(parent, GWL_STYLE, GetWindowLongA(parent, GWL_STYLE) | WS_CLIPCHILDREN);
    cases("with WS_CLIPCHILDREN");

    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
