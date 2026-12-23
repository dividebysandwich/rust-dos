/* CAPPROBE.EXE: AVICAP32's two functions on a PC without a capture card.
   Logs C:\CAPPROBE.LOG. */
#include <windows.h>
#include <stdio.h>
#include <string.h>

typedef BOOL (WINAPI *DESC)(UINT, LPSTR, int, LPSTR, int);
typedef HWND (WINAPI *CREATE)(LPCSTR, DWORD, int, int, int, int, HWND, int);
static FILE *out;
static int errors;

static LRESULT CALLBACK on_error(HWND h, int id, LPCSTR text)
{
    fprintf(out, "  error callback: id %d \"%s\"\n", id, text ? text : "(null)");
    ++errors;
    return 1;
}

static LRESULT CALLBACK on_status(HWND h, int id, LPCSTR text)
{
    fprintf(out, "  status callback: id %d \"%s\"\n", id, text ? text : "(null)");
    return 1;
}

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    if (m == WM_PARENTNOTIFY || m == WM_COMMAND)
        fprintf(out, "  parent gets %X %08X\n", m, w);
    return DefWindowProc(h, m, w, l);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    HMODULE dll;
    DESC desc;
    CREATE create;
    WNDCLASS wc;
    HWND parent, cap;
    int i, r;
    char a[64], b[64];
    BYTE buf[256];

    out = fopen("C:\\CAPPROBE.LOG", "w");
    dll = LoadLibrary("AVICAP32.DLL");
    fprintf(out, "loaded %d\n", dll != 0);
    desc = (DESC)GetProcAddress(dll, "capGetDriverDescriptionA");
    create = (CREATE)GetProcAddress(dll, "capCreateCaptureWindowA");
    fprintf(out, "W: %d %d\n", GetProcAddress(dll, "capGetDriverDescriptionW") != 0,
            GetProcAddress(dll, "capCreateCaptureWindowW") != 0);
    for (i = -1; i < 12; ++i) {
        strcpy(a, "name");
        strcpy(b, "version");
        SetLastError(7);
        r = desc(i, a, sizeof a, b, sizeof b);
        fprintf(out, "description %d: %d \"%s\" \"%s\" last %lu\n", i, r, a, b, GetLastError());
    }
    fflush(out);
    SetLastError(7);
    r = desc(0, 0, 0, 0, 0);
    fprintf(out, "description 0 without buffers: %d last %lu\n", r, GetLastError());
    fflush(out);

    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    wc.lpszClassName = "CapParent";
    RegisterClass(&wc);
    parent = CreateWindow("CapParent", "Parent", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 40, 40, 400, 300, 0, 0, inst, 0);
    for (i = 0; i < 3; ++i) {
        RECT rc;
        HDC dc;
        WNDCLASS got;
        SetLastError(7);
        if (i == 0)
            cap = create("Capture", WS_CHILD | WS_VISIBLE, 10, 20, 160, 120, parent, 77);
        else if (i == 1)
            cap = create("Capture", WS_POPUP | WS_VISIBLE, 10, 20, 160, 120, 0, 0);
        else
            cap = create(0, WS_CHILD, 0, 0, 0, 0, 0, 0);
        fprintf(out, "window %d: %d last %lu\n", i, cap != 0, GetLastError());
        fflush(out);
        if (!cap)
            continue;
        a[0] = b[0] = 0;
        GetClassName(cap, a, sizeof a);
        GetWindowText(cap, b, sizeof b);
        GetWindowRect(cap, &rc);
        fprintf(out, "  class \"%s\" text \"%s\" style %08lX ex %08lX id %d rect %ld,%ld %ldx%ld\n", a, b,
                GetWindowLong(cap, GWL_STYLE), GetWindowLong(cap, GWL_EXSTYLE), GetDlgCtrlID(cap), rc.left,
                rc.top, rc.right - rc.left, rc.bottom - rc.top);
        memset(&got, 0, sizeof got);
        r = GetClassInfo(dll, a, &got);
        fprintf(out, "  class info %d style %X extra %d %d brush %p\n", r, got.style, got.cbClsExtra,
                got.cbWndExtra, got.hbrBackground);
        UpdateWindow(cap);
        dc = GetDC(cap);
        fprintf(out, "  pixels %06lX %06lX\n", GetPixel(dc, 5, 5), GetPixel(dc, 80, 60));
        ReleaseDC(cap, dc);
        fflush(out);
        /* The callbacks (WM_CAP_SET_CALLBACK_ERROR 402h and _STATUS 403h),
           then each message with wParam 0. */
        fprintf(out, "  set error callback %ld\n", SendMessage(cap, WM_USER + 2, 0, (LPARAM)on_error));
        fprintf(out, "  set status callback %ld\n", SendMessage(cap, WM_USER + 3, 0, (LPARAM)on_status));
        for (r = 0; r <= 9; ++r)
            fprintf(out, "  connect %d: %ld\n", r, SendMessage(cap, WM_USER + 10, r, 0));
        fflush(out);
        memset(buf, 0xEE, sizeof buf);
        fprintf(out, "  caps %ld first %02X\n", SendMessage(cap, WM_USER + 14, 44, (LPARAM)buf), buf[0]);
        memset(buf, 0xEE, sizeof buf);
        fprintf(out, "  status %ld:", SendMessage(cap, WM_USER + 54, 76, (LPARAM)buf));
        for (r = 0; r < 19; ++r)
            fprintf(out, " %lX", ((DWORD *)buf)[r]);
        fprintf(out, "\n");
        fprintf(out, "  driver name %ld\n", SendMessage(cap, WM_USER + 12, sizeof a, (LPARAM)a));
        fprintf(out, "  preview %ld\n", SendMessage(cap, WM_USER + 50, 1, 0));
        fprintf(out, "  grab %ld\n", SendMessage(cap, WM_USER + 60, 0, 0));
        fprintf(out, "  copy %ld\n", SendMessage(cap, WM_USER + 30, 0, 0));
        fprintf(out, "  video format %ld\n", SendMessage(cap, WM_USER + 44, 0, 0));
        fprintf(out, "  disconnect %ld\n", SendMessage(cap, WM_USER + 11, 0, 0));
        fflush(out);
        fprintf(out, "  destroyed %d\n", DestroyWindow(cap));
    }
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
