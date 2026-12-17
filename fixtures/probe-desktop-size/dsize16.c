/* The Win16 side of DSIZE.EXE: the screen's size and what Windows
   derives from it, as a Win16 program sees them. Writes the file named
   on its command line, `done` at the end. */
#include <windows.h>

static HFILE out;

static void put(const char *line)
{
    _lwrite(out, line, lstrlen(line));
    _lwrite(out, "\r\n", 2);
}

long FAR PASCAL proc(HWND w, UINT m, WPARAM a, LPARAM b)
{
    return DefWindowProc(w, m, a, b);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    char line[160];
    WNDCLASS c;
    HWND w;
    RECT r;
    HDC dc;
    out = _lcreat(cmd, 0);
    if (out == HFILE_ERROR)
        return 1;
    wsprintf(line, "GetVersion = %08lx", GetVersion());
    put(line);
    wsprintf(line, "GetSystemMetrics(SM_CXSCREEN) = %d", GetSystemMetrics(SM_CXSCREEN));
    put(line);
    wsprintf(line, "GetSystemMetrics(SM_CYSCREEN) = %d", GetSystemMetrics(SM_CYSCREEN));
    put(line);
    wsprintf(line, "GetSystemMetrics(SM_CXFULLSCREEN) = %d", GetSystemMetrics(SM_CXFULLSCREEN));
    put(line);
    wsprintf(line, "GetSystemMetrics(SM_CYFULLSCREEN) = %d", GetSystemMetrics(SM_CYFULLSCREEN));
    put(line);
    dc = GetDC(NULL);
    wsprintf(line, "GetDeviceCaps HORZRES %d VERTRES %d", GetDeviceCaps(dc, HORZRES),
             GetDeviceCaps(dc, VERTRES));
    put(line);
    wsprintf(line, "GetDeviceCaps HORZSIZE %d VERTSIZE %d ASPECTX %d ASPECTY %d LOGPIXELSX %d LOGPIXELSY %d",
             GetDeviceCaps(dc, HORZSIZE), GetDeviceCaps(dc, VERTSIZE), GetDeviceCaps(dc, ASPECTX),
             GetDeviceCaps(dc, ASPECTY), GetDeviceCaps(dc, LOGPIXELSX), GetDeviceCaps(dc, LOGPIXELSY));
    put(line);
    ReleaseDC(NULL, dc);
    GetWindowRect(GetDesktopWindow(), &r);
    wsprintf(line, "desktop window = %d,%d,%d,%d", r.left, r.top, r.right, r.bottom);
    put(line);
    {
        static const int k[][4] = {
            {1000, 1000, 800, 600}, {1000, 1000, 600, 800}, {1000, 1000, 1000, 1000},
            {100, 100, -640, 480},  {1000, 500, 300, 300},  {1, 2, 100, 5},
            {1, 2, -100, 5},        {2, 1, 5, 100},          {3, 1, 1, 1000},
            {3, 2, 14, 5},          {5, 10, 2, 3},           {5, 2, 11, 3},
            {320, 200, 4, 81},      {1000, 1000, 300, -200}, {1000, -1000, 800, 600},
            {-1000, 1000, 600, 800}, {1, -2, 100, -5},       {3, 2, -14, -5},
        };
        int i;
        for (i = 0; i < (int)(sizeof(k) / sizeof(k[0])); i++) {
            DWORD we, ve;
            dc = GetDC(NULL);
            SetMapMode(dc, MM_ISOTROPIC);
            SetWindowExt(dc, k[i][0], k[i][1]);
            SetViewportExt(dc, k[i][2], k[i][3]);
            we = GetWindowExt(dc);
            ve = GetViewportExt(dc);
            wsprintf(line, "MM_ISOTROPIC window %d,%d viewport %d,%d: window %d,%d viewport %d,%d",
                     k[i][0], k[i][1], k[i][2], k[i][3], (int)LOWORD(we), (int)HIWORD(we),
                     (int)LOWORD(ve), (int)HIWORD(ve));
            put(line);
            ReleaseDC(NULL, dc);
        }
    }
    c.style = 0;
    c.lpfnWndProc = proc;
    c.cbClsExtra = 0;
    c.cbWndExtra = 0;
    c.hInstance = inst;
    c.hIcon = 0;
    c.hCursor = 0;
    c.hbrBackground = 0;
    c.lpszMenuName = NULL;
    c.lpszClassName = "DSIZE16";
    RegisterClass(&c);
    w = CreateWindow("DSIZE16", "dsize16", WS_OVERLAPPEDWINDOW, CW_USEDEFAULT, CW_USEDEFAULT,
                     CW_USEDEFAULT, CW_USEDEFAULT, NULL, NULL, inst, NULL);
    GetWindowRect(w, &r);
    wsprintf(line, "CW_USEDEFAULT window = %d,%d,%d,%d", r.left, r.top, r.right, r.bottom);
    put(line);
    ShowWindow(w, SW_SHOWMAXIMIZED);
    GetWindowRect(w, &r);
    wsprintf(line, "maximized window = %d,%d,%d,%d", r.left, r.top, r.right, r.bottom);
    put(line);
    DestroyWindow(w);
    put("done");
    _lclose(out);
    return 0;
}
