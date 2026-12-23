/* MCICLI.EXE: what "put ... window client at X Y W H" does to MCIAVI's
   window, as Mayday: Conflict Earth sends it for the films of its intro.
   Opens C:\MCIPUT\T.AVI (32x24, uncompressed) in a child without a border,
   in one with a border and a caption, and in the device's own overlapped
   window, and logs each command's result and reply and the window's place,
   size and client area after it. Writes C:\MCIPUT\MCICLI.TXT. Built
   without the C runtime. */
#include <windows.h>
#include <mmsystem.h>
#include <digitalv.h>

static HANDLE log;
static HWND parent;

static void put(const char *fmt, ...)
{
    char line[512];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static void pump(void)
{
    MSG msg;
    while (PeekMessageA(&msg, 0, 0, 0, PM_REMOVE)) {
        TranslateMessage(&msg);
        DispatchMessageA(&msg);
    }
}

static void mci(const char *command, char *ret)
{
    static char none[256];
    char *to = ret ? ret : none;
    MCIERROR e;
    to[0] = 0;
    e = mciSendStringA(command, to, 256, 0);
    put("'%s' = %lu '%s'\r\n", command, e, to);
    pump();
}

static HWND number(const char *s)
{
    DWORD n = 0;
    while (*s >= '0' && *s <= '9')
        n = n * 10 + (*s++ - '0');
    return (HWND)n;
}

static void where(HWND video, HWND in)
{
    RECT r, c;
    GetWindowRect(video, &r);
    if (in)
        MapWindowPoints(0, in, (POINT *)&r, 2);
    GetClientRect(video, &c);
    put("    window at %d,%d %dx%d, client %dx%d, visible %d\r\n", r.left, r.top, r.right - r.left,
        r.bottom - r.top, c.right, c.bottom, IsWindowVisible(video));
}

static void flags(MCIDEVICEID id, DWORD f, int x, int y, int w, int h, HWND video, HWND in)
{
    MCI_DGV_PUT_PARMS p;
    MCIERROR e;
    p.dwCallback = 0;
    p.rc.left = x;
    p.rc.top = y;
    p.rc.right = w;
    p.rc.bottom = h;
    e = mciSendCommandA(id, MCI_PUT, f, (DWORD)&p);
    put("MCI_PUT %lX %d %d %d %d = %lu\r\n", f, x, y, w, h, e);
    pump();
    where(video, in);
}

static void group(const char *what, const char *style, HWND in)
{
    static const char *const puts[] = {
        "put v window client at 100 50 64 48",
        "put v window at 20 30 64 48",
        "put v window client at 30 40 0 0",
        "put v window client at 10 10 80 0",
        "put v client window at 50 60 70 40",
        "put v window client",
        "put v window",
        "put v client at 60 70 72 44",
        "put v client",
        "put v window client at 5 6 32 24 wait",
        "where v window client",
        "where v window",
        "where v client",
    };
    char ret[256], command[160];
    HWND video;
    MCIDEVICEID id;
    int n;
    put("==== %s\r\n", what);
    if (in)
        wsprintfA(command, "open C:\\MCIPUT\\T.AVI type avivideo alias v parent %lu style %s wait",
                  (DWORD)in, style);
    else
        lstrcpyA(command, "open C:\\MCIPUT\\T.AVI type avivideo alias v wait");
    mci(command, ret);
    mci("status v window handle wait", ret);
    video = number(ret);
    where(video, in);
    for (n = 0; n < sizeof puts / sizeof puts[0]; n++) {
        mci(puts[n], ret);
        where(video, in);
    }
    id = mciGetDeviceIDA("v");
    flags(id, MCI_DGV_RECT | MCI_DGV_PUT_WINDOW | MCI_DGV_PUT_CLIENT, 40, 44, 64, 48, video, in);
    flags(id, MCI_DGV_RECT | MCI_DGV_PUT_WINDOW, 40, 44, 64, 48, video, in);
    flags(id, MCI_DGV_RECT | MCI_DGV_PUT_CLIENT, 12, 14, 50, 40, video, in);
    flags(id, MCI_DGV_PUT_WINDOW | MCI_DGV_PUT_CLIENT, 1, 2, 3, 4, video, in);
    flags(id, MCI_DGV_RECT | MCI_DGV_PUT_DESTINATION | MCI_DGV_PUT_CLIENT, 1, 2, 20, 10, video, in);
    mci("where v destination", ret);
    mci("close v wait", 0);
}

void start(void)
{
    char style[16];
    CreateDirectoryA("C:\\MCIPUT", 0);
    log = CreateFileA("C:\\MCIPUT\\MCICLI.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS,
                      0, 0);
    parent = CreateWindowExA(0, "STATIC", "mcicli", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0, 0, 640,
                             480, 0, 0, GetModuleHandleA(0), 0);
    pump();
    group("a child", "child", parent);
    wsprintfA(style, "%lu", (DWORD)(WS_CHILD | WS_BORDER | WS_CAPTION));
    group("a child with a caption", style, parent);
    group("the device's own window", 0, 0);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
