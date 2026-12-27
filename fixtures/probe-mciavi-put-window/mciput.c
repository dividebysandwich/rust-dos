/* MCIPUT.EXE: where MCIAVI's window goes after "put ... window at X Y W H"
   with a width or height of 0, as Close Combat sends "put vfwblows window
   at 237 158 0 0" before it plays its films. Opens C:\MCIPUT\T.AVI (32x24,
   uncompressed) as a child of a window of its own, as Close Combat does,
   and logs the window's place in the parent's client area, its size and
   whether it is visible, with "where ... window" and "where ...
   destination", after each put and after a play. Writes
   C:\MCIPUT\MCIPUT.TXT. Built without the C runtime. */
#include <windows.h>
#include <mmsystem.h>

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

static void where(HWND video)
{
    RECT r;
    char ret[256];
    GetWindowRect(video, &r);
    MapWindowPoints(0, parent, (POINT *)&r, 2);
    put("  window: at %d,%d in the parent, %dx%d, visible %d\r\n", r.left, r.top,
        r.right - r.left, r.bottom - r.top, IsWindowVisible(video));
    mci("where v window", ret);
    mci("where v destination", ret);
}

void start(void)
{
    char ret[256], command[128];
    HWND video;
    CreateDirectoryA("C:\\MCIPUT", 0);
    log = CreateFileA("C:\\MCIPUT\\MCIPUT.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS,
                      0, 0);
    parent = CreateWindowExA(0, "STATIC", "mciput", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0, 0, 640,
                             480, 0, 0, GetModuleHandleA(0), 0);
    pump();
    wsprintfA(command, "open C:\\MCIPUT\\T.AVI type avivideo alias v parent %lu style child wait",
              (DWORD)parent);
    mci(command, ret);
    mci("status v window handle wait", ret);
    video = number(ret);
    put("== after open\r\n");
    where(video);
    mci("put v window at 237 158 0 0 wait", 0);
    put("== after put window at 237 158 0 0\r\n");
    where(video);
    mci("put v window at 20 30 0 50 wait", 0);
    put("== after put window at 20 30 0 50\r\n");
    where(video);
    mci("put v window at 40 50 60 0 wait", 0);
    put("== after put window at 40 50 60 0\r\n");
    where(video);
    mci("put v window at 237 158 0 0 wait", 0);
    mci("play v from 0 wait", 0);
    put("== after put window at 237 158 0 0 and a play\r\n");
    where(video);
    mci("put v window at 10 10 100 80 wait", 0);
    put("== after put window at 10 10 100 80\r\n");
    where(video);
    mci("close v wait", 0);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
