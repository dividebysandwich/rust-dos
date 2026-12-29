/* The cursor of a Direct3D 8 device (#5624): SetCursorProperties,
 * SetCursorPosition and ShowCursor, what they return, and when and
 * where the image is on the screen. The screen is read twice, with
 * GetFrontBuffer and with GDI's BitBlt from the screen's DC. A windowed
 * program with no C runtime; its log is C:\PRB\D3DCUR.TXT, flushed
 * after each line, ending with "done". */
#define COBJMACROS
#include <windows.h>
#include <d3d8.h>
#include <stdarg.h>

typedef IDirect3D8 *(WINAPI *CREATE8)(UINT);

#define W 640
#define H 480
#ifndef D3DCURSOR_IMMEDIATE_UPDATE
#define D3DCURSOR_IMMEDIATE_UPDATE 1
#endif

static HANDLE out;
static HWND win;
static IDirect3D8 *d3d;
static IDirect3DDevice8 *dev;
static IDirect3DSurface8 *front; /* a copy of the front buffer */
static HDC mem;                  /* a copy of the screen, by GDI */
static DWORD *bits;
static D3DFORMAT format;
static int moves; /* the WM_MOUSEMOVEs the window got */

void *memset(void *d, int c, unsigned n)
{
    char *p = d;
    while (n--)
        *p++ = (char)c;
    return d;
}

static void say(const char *text, ...)
{
    char line[512];
    va_list args;
    DWORD n;

    va_start(args, text);
    n = wvsprintfA(line, text, args);
    va_end(args);
    line[n++] = '\r';
    line[n++] = '\n';
    WriteFile(out, line, n, &n, NULL);
    FlushFileBuffers(out);
}

static void pump(DWORD ms)
{
    DWORD end = GetTickCount() + ms;
    MSG m;

    do {
        while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE))
            DispatchMessageA(&m);
        Sleep(5);
    } while ((int)(end - GetTickCount()) > 0);
}

static int blue(DWORD c)
{
    return (c & 0xFFFF00) == 0 && (c & 0xFF) > 0x60;
}

/* The box of the pixels that aren't the background's blue, how many, and
 * the pixels at a quarter and three quarters of the box. */
static void box(const char *who, const DWORD *p, int pitch)
{
    int l = W, t = H, r = -1, b = -1, n = 0, x, y, i;
    DWORD at[4];

    for (y = 0; y < H; y++)
        for (x = 0; x < W; x++)
            if (!blue(p[y * pitch + x])) {
                n++;
                if (x < l) l = x;
                if (x > r) r = x;
                if (y < t) t = y;
                if (y > b) b = y;
            }
    if (n == 0) {
        say("    %s: nothing but the background (%06lX)", who,
            p[H / 2 * pitch + W / 2] & 0xFFFFFF);
        return;
    }
    for (i = 0; i < 4; i++) {
        x = l + (r - l + 1) * (i & 1 ? 3 : 1) / 4;
        y = t + (b - t + 1) * (i & 2 ? 3 : 1) / 4;
        at[i] = p[y * pitch + x] & 0xFFFFFF;
    }
    say("    %s: %d,%d to %d,%d, %d pixels; %06lX %06lX %06lX %06lX", who, l,
        t, r, b, n, at[0], at[1], at[2], at[3]);
}

static void look(const char *when)
{
    D3DLOCKED_RECT lr;
    HRESULT hr;
    HDC dc;

    say("  %s", when);
    hr = IDirect3DDevice8_GetFrontBuffer(dev, front);
    if (SUCCEEDED(hr) &&
        SUCCEEDED(IDirect3DSurface8_LockRect(front, &lr, NULL, 0))) {
        box("front buffer", lr.pBits, lr.Pitch / 4);
        IDirect3DSurface8_UnlockRect(front);
    } else {
        say("    front buffer: %08lX", (DWORD)hr);
    }
    dc = GetDC(NULL);
    BitBlt(mem, 0, 0, W, H, dc, 0, 0, SRCCOPY);
    GdiFlush();
    ReleaseDC(NULL, dc);
    box("GDI", bits, W);
}

/* What the back buffer holds, in a device that lets it be locked. */
static void look_back(const char *when)
{
    IDirect3DSurface8 *s;
    D3DLOCKED_RECT lr;
    HRESULT hr;
    int x, y, n = 0;

    hr = IDirect3DDevice8_GetBackBuffer(dev, 0, D3DBACKBUFFER_TYPE_MONO, &s);
    if (FAILED(hr)) {
        say("  back buffer %s: GetBackBuffer %08lX", when, (DWORD)hr);
        return;
    }
    hr = IDirect3DSurface8_LockRect(s, &lr, NULL, D3DLOCK_READONLY);
    if (SUCCEEDED(hr)) {
        for (y = 0; y < H; y++)
            for (x = 0; x < W; x++)
                if (format == D3DFMT_R5G6B5)
                    n += ((WORD *)((char *)lr.pBits + y * lr.Pitch))[x] != 0x1F;
                else
                    n += !blue(((DWORD *)((char *)lr.pBits + y * lr.Pitch))[x]);
        IDirect3DSurface8_UnlockRect(s);
        say("  back buffer %s: %d pixels aren't the background", when, n);
    } else {
        say("  back buffer %s: LockRect %08lX", when, (DWORD)hr);
    }
    IDirect3DSurface8_Release(s);
}

static void draw(void)
{
    IDirect3DDevice8_Clear(dev, 0, NULL, D3DCLEAR_TARGET, 0xFF0000FF, 1.0f, 0);
}

static void present(void)
{
    HRESULT hr = IDirect3DDevice8_Present(dev, NULL, NULL, NULL, NULL);
    if (hr != D3D_OK)
        say("  Present %08lX", (DWORD)hr);
}

/* An image: opaque red, half green; clear white, opaque white. Or, with
 * `other`, all opaque green. */
static void paint(IDirect3DSurface8 *s, int w, int h, int other)
{
    D3DLOCKED_RECT lr;
    int x, y;

    if (FAILED(IDirect3DSurface8_LockRect(s, &lr, NULL, 0))) {
        say("  the image can't be locked");
        return;
    }
    for (y = 0; y < h; y++)
        for (x = 0; x < w; x++)
            ((DWORD *)((char *)lr.pBits + y * lr.Pitch))[x] =
                other ? 0xFF00FF00
                : y < h / 2 ? (x < w / 2 ? 0xFFFF0000 : 0x8000FF00)
                            : (x < w / 2 ? 0x00FFFFFF : 0xFFFFFFFF);
    IDirect3DSurface8_UnlockRect(s);
}

static IDirect3DSurface8 *image(int w, int h, D3DFORMAT f)
{
    IDirect3DSurface8 *s = NULL;
    HRESULT hr = IDirect3DDevice8_CreateImageSurface(dev, w, h, f, &s);
    if (FAILED(hr)) {
        say("  CreateImageSurface %dx%d %lu: %08lX", w, h, (DWORD)f, (DWORD)hr);
        return NULL;
    }
    if (f == D3DFMT_A8R8G8B8)
        paint(s, w, h, 0);
    return s;
}

static void properties(int w, int h, D3DFORMAT f, UINT x, UINT y)
{
    IDirect3DSurface8 *s = image(w, h, f);
    if (s == NULL)
        return;
    say("  SetCursorProperties(%u, %u, %dx%d format %lu) %08lX", x, y, w, h,
        (DWORD)f, (DWORD)IDirect3DDevice8_SetCursorProperties(dev, x, y, s));
    IDirect3DSurface8_Release(s);
}

static const char *name(HCURSOR c)
{
    return !c ? "null" : c == LoadCursorA(NULL, IDC_ARROW) ? "arrow" : "another";
}

/* Windows' own cursor: its count, whether none, the arrow or another one
 * is set, and its place. */
static void system_cursor(const char *when)
{
    CURSORINFO ci;
    POINT p;
    int up = ShowCursor(TRUE), down = ShowCursor(FALSE);

    memset(&ci, 0, sizeof ci);
    ci.cbSize = sizeof ci;
    GetCursorInfo(&ci);
    GetCursorPos(&p);
    say("  %s: ShowCursor(TRUE) %d, (FALSE) %d, flags %lX, cursor %s and %s, "
        "at %ld,%ld",
        when, up, down, ci.flags, name(ci.hCursor), name(GetCursor()), p.x,
        p.y);
}

/* Which alphas show, and how: 32 columns of light red over the blue
 * background, their alphas from `first` in steps of `step`, the last FFh. */
static void alphas(int first, int step)
{
    IDirect3DSurface8 *s = image(32, 32, D3DFMT_A8R8G8B8);
    D3DLOCKED_RECT lr;
    char line[400];
    int x, y, n = 0;

    if (s == NULL || FAILED(IDirect3DSurface8_LockRect(s, &lr, NULL, 0)))
        return;
    for (y = 0; y < 32; y++)
        for (x = 0; x < 32; x++)
            ((DWORD *)((char *)lr.pBits + y * lr.Pitch))[x] =
                (DWORD)(x == 31 ? 255 : first + x * step) << 24 | 0xE16347;
    IDirect3DSurface8_UnlockRect(s);
    say("  SetCursorProperties(0, 0, alphas %d, %d, .. 255) %08lX", first,
        first + step, (DWORD)IDirect3DDevice8_SetCursorProperties(dev, 0, 0, s));
    IDirect3DSurface8_Release(s);
    draw();
    present();
    if (FAILED(IDirect3DDevice8_GetFrontBuffer(dev, front)) ||
        FAILED(IDirect3DSurface8_LockRect(front, &lr, NULL, 0)))
        return;
    for (x = 0; x < 32; x++)
        n += wsprintfA(line + n, " %06lX",
                       ((DWORD *)((char *)lr.pBits + 110 * lr.Pitch))[100 + x] &
                           0xFFFFFF);
    IDirect3DSurface8_UnlockRect(front);
    say("  row in the front buffer:%s", line);
}

static int show(int on)
{
    return IDirect3DDevice8_ShowCursor(dev, on);
}

static void place(int x, int y, DWORD flags)
{
    IDirect3DDevice8_SetCursorPosition(dev, x, y, flags);
}

/* The cursor's box alone: GetFrontBuffer's picture less the one it has
 * with the cursor hidden, which a desktop beside a window needs. */
static void alone(const char *when)
{
    static DWORD first[W * H];
    D3DLOCKED_RECT lr;
    int x, y, l = W, t = H, r = -1, b = -1, n = 0, pass;

    for (pass = 0; pass < 2; pass++) {
        if (FAILED(IDirect3DDevice8_GetFrontBuffer(dev, front)) ||
            FAILED(IDirect3DSurface8_LockRect(front, &lr, NULL, 0)))
            return;
        for (y = 0; y < H; y++)
            for (x = 0; x < W; x++) {
                DWORD p = ((DWORD *)((char *)lr.pBits + y * lr.Pitch))[x];
                if (pass == 0) {
                    first[y * W + x] = p;
                } else if (first[y * W + x] != p) {
                    n++;
                    if (x < l) l = x;
                    if (x > r) r = x;
                    if (y < t) t = y;
                    if (y > b) b = y;
                }
            }
        IDirect3DSurface8_UnlockRect(front);
        if (pass == 0)
            show(0);
    }
    show(1);
    say("  %s: %d pixels of the cursor, %d,%d to %d,%d", when, n, n ? l : 0,
        n ? t : 0, r, b);
}

static void moved(const char *when)
{
    pump(100);
    say("  %s: %d WM_MOUSEMOVE", when, moves);
    moves = 0;
}

static void more(void)
{
    say(" places outside, and repeated calls");
    show(1);
    place(700, 100, 1);
    pump(100);
    system_cursor("SetCursorPosition(700, 100, 1)");
    alone("then");
    alone("again, after ShowCursor(1)");
    place(100, 500, 1);
    pump(100);
    system_cursor("SetCursorPosition(100, 500, 1)");
    alone("then");
    alone("again, after ShowCursor(1)");
    place(200, -20, 1);
    pump(100);
    system_cursor("SetCursorPosition(200, -20, 1)");
    alone("then");
    alone("again, after ShowCursor(1)");
    place(200, 120, 1);
    alone("SetCursorPosition(200, 120, 1)");
    place(220, 140, 0);
    say("  ShowCursor(1) %d", show(1));
    alone("SetCursorPosition(220, 140, 0), ShowCursor(1) again");
    say("  USER32's ShowCursor(0) %d", ShowCursor(FALSE));
    alone("then");
    say("  USER32's ShowCursor(1) %d", ShowCursor(TRUE));
    alone("then");
    moved("before");
    place(230, 150, 1);
    moved("SetCursorPosition(230, 150, 1)");
    place(230, 150, 1);
    moved("the same again");
    SetCursorPos(240, 160);
    moved("SetCursorPos(240, 160)");
    SetCursorPos(240, 160);
    moved("the same again");
    place(230, 150, 1);
    moved("SetCursorPosition(230, 150, 1), as the last one");
    system_cursor("then");
    place(240, 160, 1);
    moved("SetCursorPosition(240, 160, 1)");
    say("  ShowCursor(0) %d", show(0));
    place(250, 170, 1);
    moved("hidden, SetCursorPosition(250, 170, 1)");
    system_cursor("then");
    place(240, 160, 1);
    moved("hidden, SetCursorPosition(240, 160, 1)");
    say("  ShowCursor(1) %d", show(1));
    SetCursor(LoadCursorA(NULL, IDC_ARROW));
    say("  SetCursor(arrow) while shown, ShowCursor(0) %d", show(0));
    system_cursor("then");
    SetCursor(LoadCursorA(NULL, IDC_ARROW));
    system_cursor("hidden, then SetCursor(arrow)");
    say("  ShowCursor(0) %d", show(0));
    system_cursor("after it");
    SetCursor(LoadCursorA(NULL, IDC_ARROW));
    say("  ShowCursor(1) %d", show(1));
    system_cursor("SetCursor(arrow), ShowCursor(1)");
    alone("then");
    SetCursor(LoadCursorA(NULL, IDC_ARROW));
    say("  ShowCursor(1) %d", show(1));
    system_cursor("SetCursor(arrow), ShowCursor(1) again");
    SetCursor(LoadCursorA(NULL, IDC_ARROW));
    properties(32, 32, D3DFMT_A8R8G8B8, 4, 6);
    system_cursor("SetCursor(arrow), SetCursorProperties");
    show(0);
    SetCursor(LoadCursorA(NULL, IDC_ARROW));
    properties(32, 32, D3DFMT_A8R8G8B8, 4, 6);
    system_cursor("hidden, SetCursor(arrow), SetCursorProperties");
    SetCursor(LoadCursorA(NULL, IDC_ARROW));
    properties(24, 24, D3DFMT_A8R8G8B8, 0, 0);
    system_cursor("SetCursor(arrow), a refused image");
    SetCursor(NULL);
    properties(32, 32, D3DFMT_A8R8G8B8, 0, 32);
    properties(8, 8, D3DFMT_A8R8G8B8, 0, 0);
    properties(1, 1, D3DFMT_A8R8G8B8, 0, 0);
    show(1);
    place(200, 160, 1);
    properties(64, 64, D3DFMT_A8R8G8B8, 41, 21);
    alone("then, at 200,160");
    properties(16, 16, D3DFMT_A8R8G8B8, 5, 3);
    alone("then, at 200,160");
    properties(32, 32, D3DFMT_A8R8G8B8, 4, 6);
}

static void parameters(D3DPRESENT_PARAMETERS *pp, int windowed,
                       D3DSWAPEFFECT effect)
{
    memset(pp, 0, sizeof *pp);
    pp->BackBufferWidth = W;
    pp->BackBufferHeight = H;
    pp->BackBufferFormat = format;
    pp->BackBufferCount = 1;
    pp->SwapEffect = effect;
    pp->hDeviceWindow = win;
    pp->Windowed = windowed;
    if (effect == D3DSWAPEFFECT_COPY)
        pp->Flags = D3DPRESENTFLAG_LOCKABLE_BACKBUFFER;
}

static void session(const char *name, int windowed, D3DSWAPEFFECT effect)
{
    D3DPRESENT_PARAMETERS pp;
    IDirect3DSurface8 *s;
    D3DCAPS8 caps;
    HRESULT hr;
    RECT r;

    say("== %s", name);
    if (windowed) {
        SetWindowPos(win, HWND_TOPMOST, 100, 60, 400, 300, SWP_SHOWWINDOW);
        pump(100);
    }
    SetCursorPos(200, 160);
    system_cursor("before the device");
    parameters(&pp, windowed, effect);
    hr = IDirect3D8_CreateDevice(d3d, 0, D3DDEVTYPE_HAL, win,
                                 D3DCREATE_SOFTWARE_VERTEXPROCESSING, &pp,
                                 &dev);
    say("  CreateDevice %08lX", (DWORD)hr);
    if (FAILED(hr)) {
        pp.Flags = 0;
        hr = IDirect3D8_CreateDevice(d3d, 0, D3DDEVTYPE_HAL, win,
                                     D3DCREATE_SOFTWARE_VERTEXPROCESSING, &pp,
                                     &dev);
        say("  CreateDevice, not lockable, %08lX", (DWORD)hr);
    }
    if (FAILED(hr))
        return;
    IDirect3DDevice8_GetDeviceCaps(dev, &caps);
    say("  CursorCaps %lX", caps.CursorCaps);
    hr = IDirect3DDevice8_CreateImageSurface(dev, W, H, D3DFMT_A8R8G8B8, &front);
    if (FAILED(hr))
        say("  the front buffer's copy: %08lX", (DWORD)hr);
    /* No cursor of Windows' own over the window. */
    SetCursor(NULL);
    pump(200);
    system_cursor("with the device");
    GetClientRect(win, &r);
    say("  client %ldx%ld", r.right, r.bottom);

    say(" before an image");
    say("  ShowCursor(1) %d", show(1));
    say("  ShowCursor(1) %d", show(1));
    say("  ShowCursor(0) %d", show(0));
    say("  ShowCursor(0) %d", show(0));
    SetCursor(LoadCursorA(NULL, IDC_ARROW));
    say("  ShowCursor(1) %d", show(1));
    system_cursor("SetCursor(arrow), ShowCursor(1)");
    SetCursor(LoadCursorA(NULL, IDC_ARROW));
    say("  ShowCursor(0) %d", show(0));
    system_cursor("SetCursor(arrow), ShowCursor(0)");
    SetCursor(NULL);
    show(1);
    draw();
    present();
    look("shown, Present");
    show(0);

    say(" images");
    say("  SetCursorProperties(no surface) %08lX",
        (DWORD)IDirect3DDevice8_SetCursorProperties(dev, 0, 0, NULL));
    properties(32, 32, D3DFMT_X8R8G8B8, 0, 0);
    properties(32, 32, D3DFMT_R5G6B5, 0, 0);
    properties(24, 24, D3DFMT_A8R8G8B8, 0, 0);
    properties(16, 16, D3DFMT_A8R8G8B8, 0, 0);
    properties(64, 32, D3DFMT_A8R8G8B8, 0, 0);
    properties(64, 64, D3DFMT_A8R8G8B8, 0, 0);
    properties(512, 512, D3DFMT_A8R8G8B8, 0, 0);
    properties(1024, 32, D3DFMT_A8R8G8B8, 0, 0);
    properties(32, 32, D3DFMT_A8R8G8B8, 32, 32);
    properties(32, 32, D3DFMT_A8R8G8B8, 40, 0);
    properties(32, 32, D3DFMT_A8R8G8B8, 4, 6);

    SetCursorPos(220, 170);
    pump(50);
    say(" showing");
    say("  ShowCursor(1) %d", show(1));
    say("  ShowCursor(1) %d", show(1));
    system_cursor("shown");
    look("no Present since");
    draw();
    present();
    look("Present, no SetCursorPosition yet (the mouse was at 200,160, now 220,170)");

    say(" places");
    place(100, 100, 0);
    look("SetCursorPosition(100, 100, 0), at once");
    pump(100);
    look("100 ms later");
    draw();
    present();
    look("Present");
    system_cursor("after it");
    look_back("after Present");
    place(200, 150, D3DCURSOR_IMMEDIATE_UPDATE);
    look("SetCursorPosition(200, 150, 1), at once");
    pump(100);
    look("100 ms later");
    draw();
    look_back("after Clear");
    present();
    look("Present");
    SetCursorPos(400, 300);
    pump(100);
    look("SetCursorPos(400, 300), USER32's, 100 ms later");
    draw();
    present();
    look("Present");
    mouse_event(MOUSEEVENTF_MOVE, 40, 20, 0, 0);
    pump(100);
    look("mouse_event(40, 20), 100 ms later");
    system_cursor("after it");
    draw();
    present();
    look("Present");
    place(2, 3, 0);
    draw();
    present();
    look("SetCursorPosition(2, 3, 0), Present");
    place(W - 2, H - 3, 0);
    draw();
    present();
    look("SetCursorPosition(638, 477, 0), Present");
    place(-20, 100, 0);
    draw();
    present();
    look("SetCursorPosition(-20, 100, 0), Present");

    say(" the image");
    place(100, 100, 0);
    draw();
    present();
    s = image(32, 32, D3DFMT_A8R8G8B8);
    if (s != NULL) {
        paint(s, 32, 32, 1);
        say("  SetCursorProperties(0, 0, green) %08lX",
            (DWORD)IDirect3DDevice8_SetCursorProperties(dev, 0, 0, s));
        look("at once");
        draw();
        present();
        look("Present");
        paint(s, 32, 32, 0);
        draw();
        present();
        look("the surface painted anew, Present");
        IDirect3DSurface8_Release(s);
        draw();
        present();
        look("the surface released, Present");
    }
    properties(16, 16, D3DFMT_A8R8G8B8, 0, 0);
    draw();
    present();
    look("Present");
    properties(64, 64, D3DFMT_A8R8G8B8, 0, 0);
    draw();
    present();
    look("Present");
    properties(24, 24, D3DFMT_A8R8G8B8, 0, 0);
    draw();
    present();
    look("Present");

    alphas(0, 8);
    alphas(224, 1);
    say(" hiding");
    properties(32, 32, D3DFMT_A8R8G8B8, 4, 6);
    draw();
    present();
    say("  ShowCursor(0) %d", show(0));
    look("at once");
    draw();
    present();
    look("Present");
    say("  ShowCursor(1) %d", show(1));
    look("at once");
    draw();
    present();
    look("Present");

    say(" Windows' own cursor beside it");
    SetCursor(LoadCursorA(NULL, IDC_ARROW));
    system_cursor("SetCursor(arrow)");
    draw();
    present();
    look("Present");
    say("  USER32's ShowCursor(0) %d", ShowCursor(FALSE));
    draw();
    present();
    look("Present");
    say("  USER32's ShowCursor(1) %d", ShowCursor(TRUE));
    SetCursor(NULL);
    draw();
    present();
    look("SetCursor(NULL), Present");

    say(" Reset");
    IDirect3DSurface8_Release(front);
    hr = IDirect3DDevice8_Reset(dev, &pp);
    say("  Reset %08lX", (DWORD)hr);
    IDirect3DDevice8_CreateImageSurface(dev, W, H, D3DFMT_A8R8G8B8, &front);
    draw();
    present();
    look("Present");
    say("  ShowCursor(1) %d", show(1));
    draw();
    present();
    look("Present");
    properties(32, 32, D3DFMT_A8R8G8B8, 4, 6);
    say("  ShowCursor(1) %d", show(1));
    draw();
    present();
    look("Present");
    say(" what applies a position that waits for Present");
    place(100, 100, 0);
    draw();
    present();
    place(150, 120, 0);
    properties(32, 32, D3DFMT_A8R8G8B8, 4, 6);
    look("(100, 100), Present, (150, 120, 0), SetCursorProperties");
    draw();
    present();
    place(200, 140, 0);
    show(0);
    show(1);
    look("(150, 120), Present, (200, 140, 0), ShowCursor(0), (1)");
    show(0);
    place(250, 160, 1);
    look("hidden, SetCursorPosition(250, 160, 1)");
    show(1);
    look("ShowCursor(1)");
    IDirect3DSurface8_Release(front);
    hr = IDirect3DDevice8_Reset(dev, &pp);
    say("  Reset %08lX", (DWORD)hr);
    IDirect3DDevice8_CreateImageSurface(dev, W, H, D3DFMT_A8R8G8B8, &front);
    place(60, 70, 0);
    properties(32, 32, D3DFMT_A8R8G8B8, 4, 6);
    show(1);
    look("SetCursorPosition(60, 70, 0), then the image and ShowCursor(1)");
    draw();
    present();
    look("Present");
    more();
    say(" Reset while it is shown");
    draw();
    present();
    look("Present");
    IDirect3DSurface8_Release(front);
    hr = IDirect3DDevice8_Reset(dev, &pp);
    say("  Reset %08lX", (DWORD)hr);
    system_cursor("after it");
    IDirect3DDevice8_CreateImageSurface(dev, W, H, D3DFMT_A8R8G8B8, &front);
    look("before a Present");
    IDirect3DSurface8_Release(front);
    IDirect3DDevice8_Release(dev);
    pump(200);
    system_cursor("after the device");
}

static HRESULT device(HWND h, int windowed, int w, int height)
{
    D3DPRESENT_PARAMETERS pp;
    HRESULT hr;

    parameters(&pp, windowed, D3DSWAPEFFECT_COPY);
    pp.BackBufferWidth = w;
    pp.BackBufferHeight = height;
    pp.hDeviceWindow = h;
    pp.Flags = 0;
    hr = IDirect3D8_CreateDevice(d3d, 0, D3DDEVTYPE_HAL, h,
                                 D3DCREATE_SOFTWARE_VERTEXPROCESSING, &pp,
                                 &dev);
    say("  CreateDevice %08lX", (DWORD)hr);
    return hr;
}

/* Images as wide or as high as the mode, in modes of a width or height
 * that is a power of two, and larger than a window's back buffer. */
static void sizes(void)
{
    say("== full screen, 512x384");
    if (SUCCEEDED(device(win, 0, 512, 384))) {
        properties(256, 256, D3DFMT_A8R8G8B8, 0, 0);
        properties(512, 32, D3DFMT_A8R8G8B8, 0, 0);
        properties(512, 256, D3DFMT_A8R8G8B8, 0, 0);
        properties(32, 512, D3DFMT_A8R8G8B8, 0, 0);
        IDirect3DDevice8_Release(dev);
    }
    say("== full screen, 1280x1024");
    if (SUCCEEDED(device(win, 0, 1280, 1024))) {
        properties(32, 1024, D3DFMT_A8R8G8B8, 0, 0);
        properties(1024, 32, D3DFMT_A8R8G8B8, 0, 0);
        properties(2048, 32, D3DFMT_A8R8G8B8, 0, 0);
        IDirect3DDevice8_Release(dev);
    }
    say("== window, back buffer 320x240 on 640x480");
    pump(200);
    if (SUCCEEDED(device(win, 1, 320, 240))) {
        properties(256, 256, D3DFMT_A8R8G8B8, 0, 0);
        properties(512, 32, D3DFMT_A8R8G8B8, 0, 0);
        properties(32, 512, D3DFMT_A8R8G8B8, 0, 0);
        IDirect3DDevice8_Release(dev);
    }
}

/* ShowCursor and Windows' cursor, of a device of SDK version 120, for
 * a system that also takes 220. */
static void older(CREATE8 create)
{
    IDirect3D8 *newer = d3d;

    say("== full screen, SDK version 120");
    d3d = create(120);
    if (d3d != NULL && SUCCEEDED(device(win, 0, W, H))) {
        properties(32, 32, D3DFMT_A8R8G8B8, 4, 6);
        SetCursor(LoadCursorA(NULL, IDC_ARROW));
        say("  ShowCursor(1) %d", show(1));
        system_cursor("SetCursor(arrow), ShowCursor(1)");
        SetCursor(LoadCursorA(NULL, IDC_ARROW));
        say("  ShowCursor(0) %d", show(0));
        system_cursor("SetCursor(arrow), ShowCursor(0)");
        IDirect3DDevice8_Release(dev);
    }
    if (d3d != NULL)
        IDirect3D8_Release(d3d);
    d3d = newer;
}

/* Which window is under the mouse, by its class. */
static void under(const char *when)
{
    char class[64];
    POINT p;

    GetCursorPos(&p);
    class[0] = 0;
    GetClassNameA(WindowFromPoint(p), class, sizeof class);
    say("  %s: at %ld,%ld over a window of class %s", when, p.x, p.y, class);
}

/* The pointer beside the window with no call to the device before the
 * first look, moves to where the mouse is, and what Reset and Release do
 * to a cursor that the program set. */
static void beside(int windowed)
{
    D3DPRESENT_PARAMETERS pp;

    say("== %s, beside it, Reset and Release",
        windowed ? "window" : "full screen");
    if (windowed)
        SetWindowPos(win, HWND_TOPMOST, 100, 60, 400, 300, SWP_SHOWWINDOW);
    SetCursorPos(200, 160);
    pump(200);
    if (FAILED(device(win, windowed, W, H)))
        return;
    IDirect3DDevice8_CreateImageSurface(dev, W, H, D3DFMT_A8R8G8B8, &front);
    properties(32, 32, D3DFMT_A8R8G8B8, 4, 6);
    say("  ShowCursor(1) %d", show(1));
    draw();
    present();
    if (windowed) {
        system_cursor("shown");
        SetCursorPos(620, 100);
        pump(100);
        under("SetCursorPos(620, 100)");
        system_cursor("then");
        say("  ShowCursor(1) %d", show(1));
        system_cursor("then");
        say("  ShowCursor(0) %d", show(0));
        system_cursor("then");
        say("  ShowCursor(1) %d", show(1));
        SetCursorPos(200, 160);
        pump(100);
        under("SetCursorPos(200, 160)");
        system_cursor("then");
        SetCursorPos(620, 100);
        pump(100);
        SetCursorPos(200, 160);
        pump(100);
        system_cursor("out and back, no call between");
        say("  ShowCursor(1) %d", show(1));
        SetCursorPos(620, 100);
        pump(100);
        say("  ShowCursor(0) %d, straight after leaving", show(0));
        system_cursor("then");
        SetCursorPos(200, 160);
        pump(100);
        say("  ShowCursor(1) %d", show(1));
        SetCapture(win);
        SetCursorPos(620, 100);
        pump(100);
        system_cursor("SetCapture, SetCursorPos(620, 100)");
        alone("then");
        ReleaseCapture();
        SetCursorPos(200, 160);
        pump(100);
        SetCursor(NULL);
        SetCursorPos(620, 100);
        pump(100);
        system_cursor("SetCursor(NULL), SetCursorPos(620, 100)");
        SetCursorPos(200, 160);
        pump(100);
    }
    show(1);
    place(230, 150, 1);
    moved("SetCursorPosition(230, 150, 1)");
    SetCursorPos(240, 160);
    moved("SetCursorPos(240, 160)");
    place(240, 160, 1);
    moved("SetCursorPosition(240, 160, 1), where the mouse is");
    place(700, 100, 1);
    moved("SetCursorPosition(700, 100, 1)");
    SetCursorPos(200, 160);
    moved("SetCursorPos(200, 160)");
    place(200, 500, 1);
    moved("SetCursorPosition(200, 500, 1)");
    under("then");
    place(200, 500, 1);
    moved("the same again");
    SetCursorPos(200, 160);
    pump(100);
    SetCursor(LoadCursorA(NULL, IDC_ARROW));
    system_cursor("SetCursor(arrow)");
    IDirect3DSurface8_Release(front);
    parameters(&pp, windowed, D3DSWAPEFFECT_COPY);
    pp.Flags = 0;
    say("  Reset %08lX", (DWORD)IDirect3DDevice8_Reset(dev, &pp));
    system_cursor("then");
    properties(32, 32, D3DFMT_A8R8G8B8, 4, 6);
    say("  ShowCursor(1) %d", show(1));
    SetCursor(LoadCursorA(NULL, IDC_ARROW));
    IDirect3DDevice8_Release(dev);
    system_cursor("SetCursor(arrow), Release");
    if (FAILED(device(win, windowed, W, H)))
        return;
    properties(32, 32, D3DFMT_A8R8G8B8, 4, 6);
    say("  ShowCursor(1) %d", show(1));
    system_cursor("shown");
    IDirect3DDevice8_Release(dev);
    system_cursor("Release");
}

static HCURSOR global(DWORD *flags)
{
    CURSORINFO ci;

    memset(&ci, 0, sizeof ci);
    ci.cbSize = sizeof ci;
    GetCursorInfo(&ci);
    *flags = ci.flags;
    return ci.hCursor;
}

/* The calls of Wine's test_cursor (d3d8/tests/device.c), with a window
 * that is never shown. */
static void wine(const char *when)
{
    HWND h;
    DWORD flags;
    HCURSOR before = global(&flags), now;
    POINT p;

    GetCursorPos(&p);
    say("== Wine's test_cursor, %s", when);
    say("  GetCursorInfo: flags %lX, cursor %s, GetCursor %s, at %ld,%ld",
        flags, name(before), name(GetCursor()), p.x, p.y);
    h = CreateWindowA("static", "d3d8_test", WS_OVERLAPPEDWINDOW, 100, 100,
                      160, 160, NULL, NULL, NULL, NULL);
    if (FAILED(device(h, 1, 0, 0)))
        return;
    say("  ShowCursor(1) %d", show(1));
    say("  ShowCursor(1) %d", show(1));
    properties(32, 32, D3DFMT_A8R8G8B8, 0, 0);
    now = global(&flags);
    say("  GetCursorInfo: flags %lX, cursor %s, %s, GetCursor %s", flags,
        name(now), now == before ? "as before" : "not as before",
        name(GetCursor()));
    say("  ShowCursor(1) %d", show(1));
    say("  ShowCursor(1) %d", show(1));
    now = global(&flags);
    say("  GetCursorInfo: flags %lX, cursor %s, %s, GetCursor %s", flags,
        name(now), now == before ? "as before" : "not as before",
        name(GetCursor()));
    IDirect3DDevice8_Release(dev);
    DestroyWindow(h);
}

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    if (m == WM_MOUSEMOVE)
        moves++;
    if (m == WM_SETCURSOR)
        return TRUE;
    return DefWindowProcA(h, m, w, l);
}

void start(void)
{
    static BITMAPINFO bi;
    DEVMODEA mode;
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    HDC dc;
    D3DADAPTER_IDENTIFIER8 id;
    D3DDISPLAYMODE dm;
    WNDCLASSA wc;
    HMODULE lib;
    CREATE8 create;

    CreateDirectoryA("C:\\PRB", NULL);
    out = CreateFileA("C:\\PRB\\D3DCUR.TXT", GENERIC_WRITE, FILE_SHARE_READ,
                      NULL, CREATE_ALWAYS, 0, NULL);
    memset(&wc, 0, sizeof wc);
    wc.lpfnWndProc = proc;
    wc.hInstance = GetModuleHandleA(NULL);
    wc.lpszClassName = "D3DCUR";
    RegisterClassA(&wc);
    dc = GetDC(NULL);
    say("%d bits a pixel", GetDeviceCaps(dc, BITSPIXEL));
    if (GetDeviceCaps(dc, BITSPIXEL) != 16) {
        /* Direct3D 8 goes by the mode the program started in, so a second
           run of it starts in a desktop of 16 bits. */
        memset(&mode, 0, sizeof mode);
        mode.dmSize = sizeof mode;
        mode.dmPelsWidth = W;
        mode.dmPelsHeight = H;
        mode.dmBitsPerPel = 16;
        mode.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_BITSPERPEL;
        say("ChangeDisplaySettings %ld", ChangeDisplaySettingsA(&mode, CDS_UPDATEREGISTRY));
        CloseHandle(out);
        memset(&si, 0, sizeof si);
        si.cb = sizeof si;
        CreateProcessA("C:\\PRB\\D3DCUR.EXE", NULL, NULL, NULL, FALSE, 0, NULL,
                       NULL, &si, &pi);
        ExitProcess(0);
    }
    ReleaseDC(NULL, dc);
    bi.bmiHeader.biSize = sizeof bi.bmiHeader;
    bi.bmiHeader.biWidth = W;
    bi.bmiHeader.biHeight = -H;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    mem = CreateCompatibleDC(NULL);
    SelectObject(mem, CreateDIBSection(mem, &bi, DIB_RGB_COLORS, (void **)&bits,
                                       NULL, 0));
    lib = LoadLibraryA("d3d8.dll");
    create = lib ? (CREATE8)GetProcAddress(lib, "Direct3DCreate8") : NULL;
    /* DirectX 8.1's SDK version, then DirectX 8.0's. */
    d3d = create ? create(220) : NULL;
    say("Direct3DCreate8(220) %s", d3d ? "works" : "fails");
    if (d3d == NULL && create)
        d3d = create(120);
    if (d3d == NULL) {
        say("no Direct3D 8");
        say("done");
        ExitProcess(1);
    }
    memset(&id, 0, sizeof id);
    IDirect3D8_GetAdapterIdentifier(d3d, 0, D3DENUM_NO_WHQL_LEVEL, &id);
    IDirect3D8_GetAdapterDisplayMode(d3d, 0, &dm);
    say("adapter %s, desktop %lux%lu format %lu", id.Description, dm.Width,
        dm.Height, (DWORD)dm.Format);
    format = dm.Format;
    wine("at the start");
    pump(6000);
    wine("6 s later");
    win = CreateWindowExA(0, "D3DCUR", "D3DCUR", WS_POPUP | WS_VISIBLE, 0, 0, W,
                          H, NULL, NULL, wc.hInstance, NULL);
    SetForegroundWindow(win);
    pump(500);
    session("window", 1, D3DSWAPEFFECT_COPY);
    SetWindowPos(win, HWND_TOPMOST, 0, 0, W, H, SWP_SHOWWINDOW);
    format = D3DFMT_R5G6B5;
    session("full screen, copy", 0, D3DSWAPEFFECT_COPY);
    session("full screen, flip", 0, D3DSWAPEFFECT_FLIP);
    older(create);
    sizes();
    beside(1);
    SetWindowPos(win, HWND_TOPMOST, 0, 0, W, H, SWP_SHOWWINDOW);
    beside(0);
    IDirect3D8_Release(d3d);
    say("done");
    CloseHandle(out);
    ExitProcess(0);
}
