/* DOSSCR.EXE: what happens on Windows 98 SE to the screen of a program
   that uses DirectDraw or Direct3D 8 when it starts a DOS program, and
   what that program then gets from DirectDraw and Direct3D 8. DSPW.COM
   (dspw.asm) is the DOS program: it creates C:\DSP\<letter>1.TXT as it
   starts and <letter>2.TXT about 2 s later.

   Three parts, each started with the creation flags 20h and then 2Ch:
   - DirectDraw: exclusive full-screen mode at 640x480x16, a primary
     surface with a back buffer and an off-screen surface in video
     memory;
   - a full-screen Direct3D 8 device (HAL) at 640x480 R5G6B5;
   - a windowed Direct3D 8 device on a desktop of 16 bits, and after it
     a ChangeDisplaySettings to another size, without a DOS program.
   While the DOS program runs, every 100 ms, the probe logs what changed
   of: the screen's size and depth, the foreground window, whether its
   window is minimized, the files, and IsLost or TestCooperativeLevel.
   Its window procedure logs the messages that a change of activation
   or of the display brings. After the program has ended it logs what
   each call gives, then what Restore or Reset gives, and the same calls
   again. Writes C:\DSP\SCR.TXT. Built without the C runtime
   (build.cmd), with the interfaces called through their tables. */
#include <windows.h>

static HANDLE log;
static DWORD t0;

static void put(const char *fmt, ...)
{
    char line[320];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static void zero(void *at, DWORD size)
{
    volatile char *p = at;
    while (size--)
        *p++ = 0;
}

/* A method of a COM object: its slot in the table. */
typedef DWORD(WINAPI *M0)(void *);
typedef DWORD(WINAPI *M1)(void *, DWORD);
typedef DWORD(WINAPI *M2)(void *, DWORD, DWORD);
typedef DWORD(WINAPI *M3)(void *, DWORD, DWORD, DWORD);
typedef DWORD(WINAPI *M4)(void *, DWORD, DWORD, DWORD, DWORD);
typedef DWORD(WINAPI *M5)(void *, DWORD, DWORD, DWORD, DWORD, DWORD);
typedef DWORD(WINAPI *M6)(void *, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);
#define SLOT(o, i) ((*(void ***)(o))[i])
#define CALL0(o, i) ((M0)SLOT(o, i))(o)
#define CALL1(o, i, a) ((M1)SLOT(o, i))(o, (DWORD)(a))
#define CALL2(o, i, a, b) ((M2)SLOT(o, i))(o, (DWORD)(a), (DWORD)(b))
#define CALL3(o, i, a, b, c) \
    ((M3)SLOT(o, i))(o, (DWORD)(a), (DWORD)(b), (DWORD)(c))
#define CALL4(o, i, a, b, c, d) \
    ((M4)SLOT(o, i))(o, (DWORD)(a), (DWORD)(b), (DWORD)(c), (DWORD)(d))
#define CALL5(o, i, a, b, c, d, e)                                      \
    ((M5)SLOT(o, i))(o, (DWORD)(a), (DWORD)(b), (DWORD)(c), (DWORD)(d), \
                     (DWORD)(e))
#define CALL6(o, i, a, b, c, d, e, f)                                   \
    ((M6)SLOT(o, i))(o, (DWORD)(a), (DWORD)(b), (DWORD)(c), (DWORD)(d), \
                     (DWORD)(e), (DWORD)(f))

/* IDirectDraw. */
enum { DD_RELEASE = 2, DD_CREATE_SURFACE = 6, DD_GET_DISPLAY_MODE = 12,
       DD_RESTORE_DISPLAY_MODE = 19, DD_SET_COOPERATIVE_LEVEL = 20,
       DD_SET_DISPLAY_MODE = 21 };
/* IDirectDrawSurface. */
enum { S_RELEASE = 2, S_BLT = 5, S_FLIP = 11, S_GET_ATTACHED = 12,
       S_IS_LOST = 24, S_LOCK = 25, S_RESTORE = 27, S_UNLOCK = 32 };
/* IDirect3D8. */
enum { D3D_RELEASE = 2, D3D_GET_ADAPTER_DISPLAY_MODE = 8,
       D3D_CREATE_DEVICE = 15 };
/* IDirect3DDevice8. */
enum { DEV_RELEASE = 2, DEV_TEST_COOPERATIVE_LEVEL = 3, DEV_RESET = 14,
       DEV_PRESENT = 15, DEV_GET_BACK_BUFFER = 16,
       DEV_CREATE_IMAGE_SURFACE = 27, DEV_COPY_RECTS = 28,
       DEV_GET_FRONT_BUFFER = 30, DEV_BEGIN_SCENE = 34, DEV_END_SCENE = 35,
       DEV_CLEAR = 36, DEV_VALIDATE_DEVICE = 64 };
/* IDirect3DSurface8. */
enum { S8_RELEASE = 2, S8_LOCK_RECT = 9, S8_UNLOCK_RECT = 10 };

#define DDSCL_FULLSCREEN 1
#define DDSCL_NORMAL 8
#define DDSCL_EXCLUSIVE 16
#define DDSD_CAPS 1
#define DDSD_HEIGHT 2
#define DDSD_WIDTH 4
#define DDSD_BACKBUFFERCOUNT 0x20
#define DDSCAPS_BACKBUFFER 4
#define DDSCAPS_COMPLEX 8
#define DDSCAPS_FLIP 0x10
#define DDSCAPS_OFFSCREENPLAIN 0x40
#define DDSCAPS_PRIMARYSURFACE 0x200
#define DDSCAPS_VIDEOMEMORY 0x4000
#define DDLOCK_WAIT 1
#define DDBLT_COLORFILL 0x400
#define DDBLT_WAIT 0x1000000
#define DDFLIP_WAIT 1
/* DirectX 8.0's, which 8.0a takes; 8.1's 220 fails there. */
#define D3D_SDK_VERSION 120
#define D3DFMT_R5G6B5 23
#define D3DFMT_A8R8G8B8 21
#define D3DSWAPEFFECT_DISCARD 1
#define D3DSWAPEFFECT_COPY 3
#define D3DPRESENTFLAG_LOCKABLE_BACKBUFFER 1
#define D3DCREATE_SOFTWARE_VERTEXPROCESSING 0x20
#define D3DCLEAR_TARGET 1

static HWND window;
static void *primary, *back, *plain;
static void *device;
static DWORD present[13];
static int part; /* 0 DirectDraw, 1 full-screen D3D8, 2 windowed */

static const char *message_name(UINT m)
{
    switch (m) {
    case WM_ACTIVATEAPP: return "WM_ACTIVATEAPP";
    case WM_ACTIVATE: return "WM_ACTIVATE";
    case WM_NCACTIVATE: return "WM_NCACTIVATE";
    case WM_DISPLAYCHANGE: return "WM_DISPLAYCHANGE";
    case WM_SIZE: return "WM_SIZE";
    case WM_SHOWWINDOW: return "WM_SHOWWINDOW";
    case WM_SETFOCUS: return "WM_SETFOCUS";
    case WM_KILLFOCUS: return "WM_KILLFOCUS";
    case WM_QUERYNEWPALETTE: return "WM_QUERYNEWPALETTE";
    case WM_PALETTECHANGED: return "WM_PALETTECHANGED";
    default: return 0;
    }
}

static LRESULT CALLBACK procedure(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    const char *n = message_name(m);
    if (n)
        put("    %5lu ms: %s %08lX %08lX\r\n", GetTickCount() - t0, n, wp, lp);
    return DefWindowProcA(w, m, wp, lp);
}

static void pump(void)
{
    MSG msg;
    while (PeekMessageA(&msg, 0, 0, 0, PM_REMOVE)) {
        TranslateMessage(&msg);
        DispatchMessageA(&msg);
    }
}

static void pause_(DWORD ms)
{
    DWORD end = GetTickCount() + ms;
    do {
        pump();
        Sleep(20);
    } while (GetTickCount() < end);
}

static char name[2][32];

/* What the probe watches while the DOS program runs, in a line. */
static void state(char *out)
{
    HDC dc = GetDC(0);
    int bpp = GetDeviceCaps(dc, BITSPIXEL);
    char lost[64];
    ReleaseDC(0, dc);
    if (part == 0)
        wsprintfA(lost, "IsLost primary %08lX plain %08lX",
                  CALL0(primary, S_IS_LOST), CALL0(plain, S_IS_LOST));
    else
        wsprintfA(lost, "TestCooperativeLevel %08lX",
                  CALL0(device, DEV_TEST_COOPERATIVE_LEVEL));
    wsprintfA(out, "screen %dx%dx%d, foreground %s, %s, files %d%d, %s",
              GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN),
              bpp, GetForegroundWindow() == window ? "ours" : "another",
              IsIconic(window) ? "minimized" : "not minimized",
              GetFileAttributesA(name[0]) != 0xFFFFFFFF,
              GetFileAttributesA(name[1]) != 0xFFFFFFFF, lost);
}

/* Start DSPW.COM with `flags`, and log each change of the state until
   it has ended and a second has passed. */
static void dos(char letter, DWORD flags)
{
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    char line[64], now[256], before[256];
    DWORD end, code = 0;
    wsprintfA(name[0], "C:\\DSP\\%c1.TXT", letter);
    wsprintfA(name[1], "C:\\DSP\\%c2.TXT", letter);
    DeleteFileA(name[0]);
    DeleteFileA(name[1]);
    wsprintfA(line, "C:\\DSP\\DSPW.COM %c", letter);
    zero(&si, sizeof si);
    si.cb = sizeof si;
    state(before);
    put("  before: %s\r\n", before);
    put("  case %c: CreateProcessA(\"%s\", flags %08lX)\r\n", letter, line,
        flags);
    t0 = GetTickCount();
    if (!CreateProcessA(0, line, 0, 0, FALSE, flags, 0, "C:\\DSP", &si, &pi)) {
        put("  CreateProcessA failed, error %lu\r\n", GetLastError());
        return;
    }
    end = GetTickCount() + 12000;
    while (GetTickCount() < end) {
        pump();
        state(now);
        if (lstrcmpA(now, before)) {
            put("    %5lu ms: %s\r\n", GetTickCount() - t0, now);
            lstrcpyA(before, now);
        }
        if (WaitForSingleObject(pi.hProcess, 0) == WAIT_OBJECT_0) {
            if (!code) {
                code = 1;
                put("    %5lu ms: the DOS program ended\r\n",
                    GetTickCount() - t0);
                end = GetTickCount() + 1000;
            }
        }
        Sleep(100);
    }
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
    /* What the program's own activation brings it back to, and then its
       window restored, as a player does from the taskbar. */
    SetForegroundWindow(window);
    pause_(500);
    state(now);
    put("  after SetForegroundWindow: %s\r\n", now);
}

static void restore_window(void)
{
    char now[256];
    t0 = GetTickCount();
    put("  ShowWindow(SW_RESTORE) and SetForegroundWindow\r\n");
    ShowWindow(window, SW_RESTORE);
    SetForegroundWindow(window);
    pause_(1000);
    state(now);
    put("  then: %s\r\n", now);
}

/* DirectDraw's mode and each surface: IsLost, Lock, a color fill, Flip. */
static void *dd;
static void dd_log(const char *when)
{
    BYTE sd[108];
    DWORD fx[25];
    DWORD r;
    zero(sd, sizeof sd);
    *(DWORD *)sd = 108;
    r = CALL1(dd, DD_GET_DISPLAY_MODE, sd);
    put("  %s: GetDisplayMode %08lX, %lux%lu at %lu bits\r\n", when, r,
        *(DWORD *)(sd + 12), *(DWORD *)(sd + 8), *(DWORD *)(sd + 84));
    put("    IsLost: primary %08lX, back %08lX, plain %08lX\r\n",
        CALL0(primary, S_IS_LOST), CALL0(back, S_IS_LOST),
        CALL0(plain, S_IS_LOST));
    zero(sd, sizeof sd);
    *(DWORD *)sd = 108;
    r = CALL4(back, S_LOCK, 0, sd, DDLOCK_WAIT, 0);
    put("    Lock of the back buffer %08lX\r\n", r);
    if (!r)
        CALL1(back, S_UNLOCK, 0);
    zero(fx, sizeof fx);
    fx[0] = 100;
    fx[20] = 0xF800;
    put("    color fill of the back buffer %08lX\r\n",
        CALL5(back, S_BLT, 0, 0, 0, DDBLT_COLORFILL | DDBLT_WAIT, fx));
    put("    Flip %08lX\r\n", CALL2(primary, S_FLIP, 0, DDFLIP_WAIT));
}

static void part_ddraw(void)
{
    typedef HRESULT(WINAPI * Create)(GUID *, void **, IUnknown *);
    Create create =
        (Create)GetProcAddress(LoadLibraryA("DDRAW.DLL"), "DirectDrawCreate");
    BYTE sd[108];
    DWORD caps[1] = {DDSCAPS_BACKBUFFER};
    DWORD r;
    int i;
    char letters[2] = {'A', 'B'};
    DWORD flags[2] = {0x20, 0x2C};
    part = 0;
    put("DirectDraw\r\n");
    r = create(0, &dd, 0);
    put("  DirectDrawCreate %08lX\r\n", r);
    if (r)
        return;
    put("  SetCooperativeLevel %08lX\r\n",
        CALL2(dd, DD_SET_COOPERATIVE_LEVEL, window,
              DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN));
    put("  SetDisplayMode %08lX\r\n",
        CALL3(dd, DD_SET_DISPLAY_MODE, 640, 480, 16));
    zero(sd, sizeof sd);
    *(DWORD *)sd = 108;
    *(DWORD *)(sd + 4) = DDSD_CAPS | DDSD_BACKBUFFERCOUNT;
    *(DWORD *)(sd + 20) = 1;
    *(DWORD *)(sd + 104) =
        DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX;
    r = CALL3(dd, DD_CREATE_SURFACE, sd, &primary, 0);
    put("  primary %08lX\r\n", r);
    if (r)
        return;
    put("  back buffer %08lX\r\n",
        CALL2(primary, S_GET_ATTACHED, caps, &back));
    zero(sd, sizeof sd);
    *(DWORD *)sd = 108;
    *(DWORD *)(sd + 4) = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    *(DWORD *)(sd + 8) = 64;
    *(DWORD *)(sd + 12) = 64;
    *(DWORD *)(sd + 104) = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_VIDEOMEMORY;
    put("  off-screen surface in video memory %08lX\r\n",
        CALL3(dd, DD_CREATE_SURFACE, sd, &plain, 0));
    for (i = 0; i < 2; i++) {
        pause_(500);
        dd_log("before");
        dos(letters[i], flags[i]);
        dd_log("after");
        restore_window();
        dd_log("after the window's restore");
        put("  Restore: primary %08lX, plain %08lX\r\n",
            CALL0(primary, S_RESTORE), CALL0(plain, S_RESTORE));
        dd_log("after Restore");
    }
    CALL0(plain, S_RELEASE);
    CALL0(primary, S_RELEASE);
    CALL0(dd, DD_RESTORE_DISPLAY_MODE);
    CALL2(dd, DD_SET_COOPERATIVE_LEVEL, window, DDSCL_NORMAL);
    CALL0(dd, DD_RELEASE);
}

/* Each call of a Direct3D 8 device the evidence pass named. */
static void d3d_log(const char *when)
{
    void *bb = 0, *image = 0;
    DWORD locked[2], passes = 0, r;
    put("  %s: TestCooperativeLevel %08lX\r\n", when,
        CALL0(device, DEV_TEST_COOPERATIVE_LEVEL));
    put("    Clear %08lX\r\n",
        CALL6(device, DEV_CLEAR, 0, 0, D3DCLEAR_TARGET, 0xFF00FF00, 0, 0));
    put("    BeginScene %08lX, EndScene %08lX\r\n",
        CALL0(device, DEV_BEGIN_SCENE), CALL0(device, DEV_END_SCENE));
    r = CALL3(device, DEV_GET_BACK_BUFFER, 0, 0, &bb);
    put("    GetBackBuffer %08lX\r\n", r);
    if (!r) {
        r = CALL3(bb, S8_LOCK_RECT, locked, 0, 0);
        put("    LockRect of the back buffer %08lX\r\n", r);
        if (!r)
            CALL0(bb, S8_UNLOCK_RECT);
    }
    r = CALL4(device, DEV_CREATE_IMAGE_SURFACE, GetSystemMetrics(SM_CXSCREEN),
              GetSystemMetrics(SM_CYSCREEN), D3DFMT_A8R8G8B8, &image);
    put("    CreateImageSurface %08lX\r\n", r);
    if (!r) {
        put("    GetFrontBuffer %08lX\r\n",
            CALL1(device, DEV_GET_FRONT_BUFFER, image));
        CALL0(image, S8_RELEASE);
    }
    r = CALL4(device, DEV_CREATE_IMAGE_SURFACE, present[0], present[1],
              present[2], &image);
    if (!r && bb) {
        put("    CopyRects of the back buffer %08lX\r\n",
            CALL5(device, DEV_COPY_RECTS, bb, 0, 0, image, 0));
        CALL0(image, S8_RELEASE);
    }
    if (bb)
        CALL0(bb, S8_RELEASE);
    put("    ValidateDevice %08lX (%lu passes)\r\n",
        CALL1(device, DEV_VALIDATE_DEVICE, &passes), passes);
    put("    Present %08lX\r\n", CALL4(device, DEV_PRESENT, 0, 0, 0, 0));
    put("    then TestCooperativeLevel %08lX, Clear %08lX, Present %08lX\r\n",
        CALL0(device, DEV_TEST_COOPERATIVE_LEVEL),
        CALL6(device, DEV_CLEAR, 0, 0, D3DCLEAR_TARGET, 0xFF0000FF, 0, 0),
        CALL4(device, DEV_PRESENT, 0, 0, 0, 0));
}

static void part_d3d8(void *d3d, BOOL windowed)
{
    DWORD r, mode[4];
    int i;
    char letters[2][2] = {{'C', 'D'}, {'E', 'F'}};
    DWORD flags[2] = {0x20, 0x2C};
    part = windowed ? 2 : 1;
    put("Direct3D 8, %s\r\n", windowed ? "windowed" : "full screen");
    zero(present, sizeof present);
    present[0] = 640;
    present[1] = 480;
    present[2] = D3DFMT_R5G6B5;
    present[3] = 1;
    present[5] = D3DSWAPEFFECT_DISCARD;
    present[6] = (DWORD)window;
    present[10] = D3DPRESENTFLAG_LOCKABLE_BACKBUFFER;
    if (windowed) {
        r = CALL2(d3d, D3D_GET_ADAPTER_DISPLAY_MODE, 0, mode);
        put("  the desktop: %08lX, %lux%lu format %lu\r\n", r, mode[0],
            mode[1], mode[3]);
        present[2] = mode[3];
        present[5] = D3DSWAPEFFECT_COPY;
        present[7] = 1;
    }
    r = CALL6(d3d, D3D_CREATE_DEVICE, 0, 1, window,
              D3DCREATE_SOFTWARE_VERTEXPROCESSING, present, &device);
    put("  CreateDevice %08lX\r\n", r);
    if (r)
        return;
    for (i = 0; i < 2; i++) {
        pause_(500);
        d3d_log("before");
        dos(letters[windowed][i], flags[i]);
        d3d_log("after");
        restore_window();
        d3d_log("after the window's restore");
        put("  Reset %08lX\r\n", CALL1(device, DEV_RESET, present));
        d3d_log("after Reset");
    }
    if (windowed) {
        DEVMODEA dm;
        zero(&dm, sizeof dm);
        dm.dmSize = sizeof dm;
        dm.dmPelsWidth = 640;
        dm.dmPelsHeight = 480;
        dm.dmBitsPerPel = 16;
        dm.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_BITSPERPEL;
        put("ChangeDisplaySettings to 640x480x16 with a windowed device\r\n");
        t0 = GetTickCount();
        put("  ChangeDisplaySettings %ld\r\n", ChangeDisplaySettingsA(&dm, 0));
        pause_(1000);
        d3d_log("after it");
        put("  Reset %08lX\r\n", CALL1(device, DEV_RESET, present));
        d3d_log("after Reset");
    }
    CALL0(device, DEV_RELEASE);
}

void start(void)
{
    WNDCLASSA wc;
    typedef void *(WINAPI * Create8)(UINT);
    Create8 create8;
    void *d3d;
    DEVMODEA dm;
    CreateDirectoryA("C:\\DSP", 0);
    log = CreateFileA("C:\\DSP\\SCR.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, 0, 0);
    put("GetVersion %08lX\r\n", GetVersion());
    zero(&wc, sizeof wc);
    wc.lpfnWndProc = procedure;
    wc.hInstance = GetModuleHandleA(0);
    wc.hCursor = LoadCursorA(0, IDC_ARROW);
    wc.hbrBackground = GetStockObject(BLACK_BRUSH);
    wc.lpszClassName = "DosScr";
    RegisterClassA(&wc);
    t0 = GetTickCount();
    window = CreateWindowExA(WS_EX_TOPMOST, "DosScr", "DosScr",
                             WS_POPUP | WS_VISIBLE, 0, 0,
                             GetSystemMetrics(SM_CXSCREEN),
                             GetSystemMetrics(SM_CYSCREEN), 0, 0,
                             wc.hInstance, 0);
    SetForegroundWindow(window);
    pause_(500);
    part_ddraw();
    create8 = (Create8)GetProcAddress(LoadLibraryA("D3D8.DLL"),
                                      "Direct3DCreate8");
    d3d = create8 ? create8(D3D_SDK_VERSION) : 0;
    put("Direct3DCreate8 %08lX\r\n", (DWORD)d3d);
    if (d3d) {
        part_d3d8(d3d, FALSE);
        DestroyWindow(window);
        /* A desktop of 16 bits for the windowed device. */
        zero(&dm, sizeof dm);
        dm.dmSize = sizeof dm;
        dm.dmPelsWidth = 800;
        dm.dmPelsHeight = 600;
        dm.dmBitsPerPel = 16;
        dm.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_BITSPERPEL;
        put("ChangeDisplaySettings to 800x600x16: %ld\r\n",
            ChangeDisplaySettingsA(&dm, 0));
        window = CreateWindowExA(0, "DosScr", "DosScr",
                                 WS_OVERLAPPEDWINDOW | WS_VISIBLE, 40, 40,
                                 660, 520, 0, 0, wc.hInstance, 0);
        SetForegroundWindow(window);
        pause_(500);
        part_d3d8(d3d, TRUE);
        CALL0(d3d, D3D_RELEASE);
        ChangeDisplaySettingsA(0, 0);
    }
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
