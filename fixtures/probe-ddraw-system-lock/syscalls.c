/* Which functions of Windows 98 wait while another thread has a DirectDraw
 * surface in video memory locked: the first thread locks the back buffer
 * for 60 ms, the second starts its call about 15 ms into that. A call
 * that waits takes 30 ms or more. The last lines: the lock released by
 * the second thread, and by the first one's end. Writes
 * C:\PRB\SYSCALLS.TXT. Built with MORE it calls another list, with
 * Direct3D's methods in it, lets a thread that has the lock end with
 * ExitThread, releases a locked surface, and writes C:\PRB\MORE.TXT. */
#include <windows.h>
#include <mmsystem.h>
#include <ddraw.h>
#include <d3d.h>
#include <dsound.h>
#include <stdio.h>
#include <string.h>

static IDirectDraw *dd;
static IDirectDrawSurface *front, *back;
static IDirectSound *ds;
static IDirectSoundBuffer *sound;
static IDirectDrawClipper *clipper;
static IDirectDrawPalette *palette;
static HWND window;
static HDC memory, wdc;
static HBITMAP bitmap;
static HBRUSH brush;
static HMENU menu;
static HRGN region;
static HFONT font;
static LARGE_INTEGER hz;
static HANDLE go, ended;
static volatile int op;
static volatile long took;
static char text[64];
static RECT r1, r2;
static MSG msg;
static DWORD dw, dw2;
static void *ptr, *ptr2;

#ifdef MORE
#define LOG "C:\\PRB\\MORE.TXT"
#else
#define LOG "C:\\PRB\\SYSCALLS.TXT"
#endif

static void say(const char *t)
{
    FILE *f = fopen(LOG, "a");
    fprintf(f, "%s\n", t);
    fclose(f);
}

#ifdef MORE
#define CALLS(X) \
    X(TranslateMessage(&down)) X(TranslateMessage(&quiet)) \
    X(PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) \
    X(LoadStringA(texts, text_id, text, 60)) \
    X(SetTextColor(memory, dw++)) X(SetBkColor(memory, dw++)) \
    X(GetSysColorBrush(COLOR_BTNFACE)) X(GetStockObject(NULL_PEN)) \
    X(CharLowerA(text)) X(IsCharAlphaA('a')) X(OemToCharA("a", text)) \
    X(CopyRect(&r1, &r2)) X(FillRect(memory, &r1, brush)) \
    X(waveInGetNumDevs()) X(midiInGetNumDevs()) \
    X(waveInGetDevCapsA(0, &wic, sizeof wic)) \
    X(waveOutGetDevCapsW(0, &wcw, sizeof wcw)) \
    X(midiOutGetDevCapsA(0, &moc, sizeof moc)) \
    X(midiInGetDevCapsA(0, &mic, sizeof mic)) \
    X(auxGetDevCapsA(0, &ac, sizeof ac)) \
    X(mixerGetDevCapsA(0, &mc, sizeof mc)) \
    X(joyGetDevCapsA(0, &jc, sizeof jc)) X(joyGetPos(0, &ji)) \
    X(mciSendCommandA(MCI_ALL_DEVICE_ID, MCI_SYSINFO, MCI_SYSINFO_QUANTITY, (DWORD_PTR)&info)) \
    X(mciSendCommandW(MCI_ALL_DEVICE_ID, MCI_SYSINFO, MCI_SYSINFO_QUANTITY, (DWORD_PTR)&info)) \
    X(mciSendStringW(L"sysinfo all quantity", wide, 60, NULL)) \
    X(mciExecute("sysinfo all quantity")) X(mciGetErrorStringA(257, text, 60)) \
    X(PlaySoundW(NULL, NULL, 0)) X(sndPlaySoundW(NULL, 0)) \
    X(waveOutGetVolume((HWAVEOUT)0, &dw2)) X(auxGetVolume(0, &dw2)) \
    X(waveOutGetPosition(wave, &mm, sizeof mm)) \
    X(waveOutPause(wave)) X(waveOutRestart(wave)) \
    X(waveOutPrepareHeader(wave, &header, sizeof header)) \
    X(waveOutWrite(wave, &header, sizeof header)) \
    X(waveOutReset(wave)) \
    X(waveOutUnprepareHeader(wave, &header, sizeof header)) \
    X(midiOutShortMsg(midi, 0x4090)) X(midiOutReset(midi)) \
    X(timeGetTime()) X(timeGetDevCaps(&tc, sizeof tc)) \
    X(WaitForSingleObject(ended, 0)) X(GetPrivateProfileStringA("a", "b", "", text, 9, "C:\\A.INI")) \
    X(IDirect3D2_AddRef(d3d)) X(IDirect3D2_Release(d3d)) \
    X(IDirect3DDevice2_GetCaps(device, &hal, &hel)) \
    X(IDirect3DDevice2_GetRenderState(device, D3DRENDERSTATE_ZENABLE, &dw2)) \
    X(IDirect3DDevice2_SetRenderState(device, D3DRENDERSTATE_ZENABLE, 0)) \
    X(IDirect3DDevice2_BeginScene(device)) \
    X(IDirect3DDevice2_DrawPrimitive(device, D3DPT_TRIANGLELIST, D3DVT_TLVERTEX, corners, 3, 0)) \
    X(IDirect3DDevice2_EndScene(device)) \
    X(IDirect3DViewport2_Clear(view, 1, (D3DRECT *)&whole, D3DCLEAR_TARGET))

BOOL WINAPI mciExecute(LPCSTR);
static MSG down;
static HMODULE texts;
static UINT text_id;
static WCHAR wide[64];
static WAVEINCAPSA wic;
static WAVEOUTCAPSW wcw;
static MIDIOUTCAPSA moc;
static MIDIINCAPSA mic;
static AUXCAPSA ac;
static MIXERCAPSA mc;
static JOYCAPSA jc;
static JOYINFO ji;
static MCI_SYSINFO_PARMSA info;
static HWAVEOUT wave;
static HMIDIOUT midi;
static MMTIME mm;
static TIMECAPS tc;
static char silence[2000];
static WAVEHDR header = {silence, sizeof silence};
static IDirect3D2 *d3d;
static IDirect3DDevice2 *device;
static IDirect3DViewport2 *view;
static D3DDEVICEDESC hal, hel;
static D3DTLVERTEX corners[3];
static RECT whole = {0, 0, 640, 480};
#else
#define CALLS(X) \
    X(wsprintfA(text, "%d", 5)) X(CharUpperA(text)) X(CharNextA(text)) \
    X(lstrlenA(text)) X(SetRect(&r1, 0, 0, 5, 5)) \
    X(IntersectRect(&r2, &r1, &r1)) X(PtInRect(&r1, *(POINT *)&r2)) \
    X(OffsetRect(&r1, 1, 1)) X(GetSystemMetrics(SM_CXSCREEN)) \
    X(GetSysColor(COLOR_WINDOW)) X(GetSysColorBrush(COLOR_WINDOW)) \
    X(IsWindow(window)) X(IsWindowVisible(window)) X(IsIconic(window)) \
    X(GetWindowRect(window, &r2)) X(GetClientRect(window, &r2)) \
    X(ClientToScreen(window, (POINT *)&r2)) X(GetParent(window)) \
    X(GetDesktopWindow()) X(GetFocus()) X(GetActiveWindow()) \
    X(GetForegroundWindow()) X(GetCapture()) X(GetWindowLongA(window, GWL_STYLE)) \
    X(SetWindowLongA(window, GWL_USERDATA, 1)) X(GetWindowThreadProcessId(window, &dw)) \
    X(GetKeyState(VK_LEFT)) X(GetKeyboardState((BYTE *)msgkeys)) \
    X(GetAsyncKeyState(VK_LEFT)) X(MapVirtualKeyA(VK_LEFT, 0)) \
    X(GetMessageTime()) X(GetMessagePos()) X(GetQueueStatus(QS_ALLINPUT)) \
    X(GetInputState()) X(GetTickCount()) X(GetDoubleClickTime()) \
    X(PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) \
    X(PostThreadMessageA(GetCurrentThreadId(), WM_USER, 0, 0)) \
    X(DispatchMessageA(&quiet)) X(TranslateMessage(&quiet)) \
    X(DefWindowProcA(window, WM_NULL, 0, 0)) X(CallWindowProcA(proc, window, WM_NULL, 0, 0)) \
    X(MsgWaitForMultipleObjects(0, NULL, FALSE, 0, QS_ALLINPUT)) \
    X(SetTimer(NULL, 0, 10000, NULL)) X(InvalidateRect(window, NULL, FALSE)) \
    X(LoadCursorA(NULL, IDC_ARROW)) X(SetCursor(NULL)) X(GetCursor()) \
    X(ShowCursor(TRUE)) X(ShowCursor(FALSE)) X(ClipCursor(NULL)) \
    X(LoadStringA(GetModuleHandleA(NULL), 1, text, 9)) X(IsMenu(menu)) \
    X(GetMenuItemCount(menu)) X(RegisterWindowMessageA("abc")) X(MessageBeep(-1)) \
    X(SystemParametersInfoA(SPI_GETBEEP, 0, &dw, 0)) X(FindWindowA("nono", NULL)) \
    X(EnumDisplaySettingsA(NULL, 0, &mode)) \
    X(GetStockObject(BLACK_BRUSH)) X(GetDeviceCaps(memory, BITSPIXEL)) \
    X(SelectObject(memory, brush)) X(DeleteObject(NULL)) \
    X(CreateSolidBrush(5)) X(CreateCompatibleDC(NULL)) \
    X(GetObjectA(bitmap, sizeof bm, &bm)) X(SetPixel(memory, 1, 1, 0)) \
    X(GetPixel(memory, 1, 1)) X(SetTextColor(memory, 5)) \
    X(SetBkMode(memory, TRANSPARENT)) X(TextOutA(memory, 0, 0, "a", 1)) \
    X(GetTextExtentPoint32A(memory, "a", 1, &size)) X(GdiFlush()) \
    X(BitBlt(memory, 0, 0, 4, 4, memory, 1, 1, SRCCOPY)) \
    X(BitBlt(wdc, 0, 0, 4, 4, memory, 1, 1, SRCCOPY)) \
    X(GetDIBits(memory, bitmap, 0, 1, NULL, &bi, 0)) X(SetRectRgn(region, 0, 0, 5, 5)) \
    X(PtInRegion(region, 1, 1)) X(GetObjectType(brush)) X(MoveToEx(memory, 1, 1, NULL)) \
    X(IDirectDrawSurface_AddRef(back)) X(IDirectDrawSurface_Release(back)) \
    X(IDirectDraw_AddRef(dd)) X(IDirectDraw_Release(dd)) \
    X(IDirectDrawSurface_QueryInterface(back, &IID_IDirectDrawSurface2, &ptr)) \
    X(IDirectDrawSurface_GetCaps(back, (DDSCAPS *)&dw)) \
    X(IDirectDrawSurface_GetBltStatus(back, DDGBS_ISBLTDONE)) \
    X(IDirectDrawSurface_SetColorKey(back, DDCKEY_SRCBLT, &key)) \
    X(IDirectDrawSurface_GetPixelFormat(back, &pf)) \
    X(IDirectDrawSurface_Restore(back)) \
    X(IDirectDraw_GetCaps(dd, &caps, NULL)) X(IDirectDraw_GetDisplayMode(dd, &sd)) \
    X(IDirectDraw_WaitForVerticalBlank(dd, DDWAITVB_BLOCKBEGIN, NULL)) \
    X(IDirectDraw_FlipToGDISurface(dd)) X(IDirectDraw_TestCooperativeLevel4()) \
    X(IDirectDrawClipper_SetHWnd(clipper, 0, window)) \
    X(IDirectDrawPalette_SetEntries(palette, 0, 0, 1, &pe)) \
    X(DirectDrawCreate(NULL, (IDirectDraw **)&ptr2, NULL)) \
    X(IDirectDraw_QueryInterface(dd, &IID_IDirect3D2, &ptr)) \
    X(IDirectSoundBuffer_GetCurrentPosition(sound, &dw, &dw2)) \
    X(IDirectSoundBuffer_GetStatus(sound, &dw)) \
    X(IDirectSoundBuffer_Play(sound, 0, 0, 0)) X(IDirectSoundBuffer_Stop(sound)) \
    X(IDirectSoundBuffer_SetVolume(sound, -100)) \
    X((IDirectSoundBuffer_Lock(sound, 0, 100, &ptr, &dw, &ptr2, &dw2, 0), \
       IDirectSoundBuffer_Unlock(sound, ptr, dw, ptr2, dw2))) \
    X(waveOutGetNumDevs()) X(waveOutGetDevCapsA(0, &wc, sizeof wc)) \
    X(midiOutGetNumDevs()) X(joyGetNumDevs()) X(joyGetPosEx(0, &joy)) \
    X(auxGetNumDevs()) X(mixerGetNumDevs()) X(timeBeginPeriod(5)) X(timeEndPeriod(5)) \
    X(timeSetEvent(5000, 10, tick, 0, TIME_ONESHOT)) X(timeKillEvent(9)) \
    X(mciSendStringA("sysinfo all quantity", text, 60, NULL)) \
    X(PlaySoundA(NULL, NULL, 0)) X(sndPlaySoundA(NULL, 0)) \
    X(mmioClose(NULL, 0)) X(LoadLibraryA("KERNEL32.DLL")) \
    X(LoadLibraryA("VERSION.DLL")) X(GetProfileStringA("a", "b", "", text, 9)) \
    X(GetModuleFileNameA(NULL, text, 60)) X(OutputDebugStringA("")) \
    X(GlobalAlloc(0, 5)) X(CreateThread(NULL, 0, nothing, NULL, 0, &dw)) \
    X(GetCurrentDirectoryA(60, text)) X(GetVersion()) X(Sleep(0)) \
    X(WinHelpA(NULL, NULL, HELP_QUIT, 0)) \
    X(RegOpenKeyExA(HKEY_CLASSES_ROOT, "nono", 0, KEY_READ, &hk))

#endif

static BYTE msgkeys[256];
static MSG quiet;
static DEVMODEA mode;
static BITMAP bm;
static SIZE size;
static BITMAPINFO bi;
static DDCOLORKEY key;
static DDPIXELFORMAT pf;
static DDCAPS caps;
static DDSURFACEDESC sd;
static PALETTEENTRY pe;
static WAVEOUTCAPSA wc;
static JOYINFOEX joy;
static HKEY hk;
static PALETTEENTRY quads[256];

static LRESULT CALLBACK proc(HWND w, UINT m, WPARAM a, LPARAM b) { return 0; }
static void CALLBACK tick(UINT a, UINT b, DWORD_PTR c, DWORD_PTR d, DWORD_PTR e) {}
static DWORD WINAPI nothing(LPVOID p) { return 0; }

static HRESULT IDirectDraw_TestCooperativeLevel4(void)
{
    IDirectDraw4 *d4;
    IDirectDraw_QueryInterface(dd, &IID_IDirectDraw4, (void **)&d4);
    return IDirectDraw4_TestCooperativeLevel(d4);
}

#define NAME(x) #x,
static const char *const names[] = {CALLS(NAME)};
#define COUNT (int)(sizeof names / sizeof *names)

static void run(int o)
{
    int n = 0;
#define ONE(x) if (o == n++) { (void)(x); return; }
    CALLS(ONE)
}

static DWORD WINAPI second(LPVOID unused)
{
    LARGE_INTEGER a, b;
    PeekMessageA(&msg, NULL, 0, 0, PM_NOREMOVE);
    for (;;) {
        WaitForSingleObject(go, INFINITE);
        Sleep(15);
        QueryPerformanceCounter(&a);
        if (op == COUNT)
            IDirectDrawSurface_Unlock(back, NULL);
        else
            run(op);
        QueryPerformanceCounter(&b);
        took = (long)((b.QuadPart - a.QuadPart) * 1000 / hz.QuadPart);
        SetEvent(ended);
    }
}

static DWORD WINAPI leaver(LPVOID unused)
{
    DDSURFACEDESC d;
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    IDirectDrawSurface_Lock(back, NULL, &d, DDLOCK_WAIT, NULL);
    Sleep(60);
#ifdef MORE
    ExitThread(0);
#endif
    return 0;
}

#ifdef MORE
static void set_up(void)
{
    static const char *const files[] = {"COMDLG32.DLL", "SHELL32.DLL"};
    WAVEFORMATEX f = {WAVE_FORMAT_PCM, 1, 11025, 11025, 1, 8, 0};
    D3DVIEWPORT2 v = {sizeof v, 0, 0, 640, 480, -1, 1, 2, 2, 0, 1};
    char line[200];
    int i;

    down.hwnd = window;
    down.message = WM_KEYDOWN;
    down.wParam = 'A';
    down.lParam = 0x1E0001;
    for (i = 0; i < 2 && !text_id; i++) {
        UINT id;
        texts = LoadLibraryA(files[i]);
        for (id = 1; id < 9000 && !text_id; id++)
            if (LoadStringA(texts, id, text, 60))
                text_id = id;
    }
    info.dwRetSize = sizeof wide;
    info.lpstrReturn = (char *)wide;
    info.wDeviceType = MCI_DEVTYPE_CD_AUDIO;
    waveOutOpen(&wave, WAVE_MAPPER, &f, 0, 0, 0);
    midiOutOpen(&midi, MIDI_MAPPER, 0, 0, 0);
    mm.wType = TIME_BYTES;
    hal.dwSize = hel.dwSize = sizeof hal;
    IDirectDraw_QueryInterface(dd, &IID_IDirect3D2, (void **)&d3d);
    IDirect3D2_CreateDevice(d3d, &IID_IDirect3DHALDevice, back, &device);
    if (device) {
        IDirect3D2_CreateViewport(d3d, &view, NULL);
        IDirect3DDevice2_AddViewport(device, view);
        IDirect3DViewport2_SetViewport2(view, &v);
        IDirect3DDevice2_SetCurrentViewport(device, view);
    }
    for (i = 0; i < 3; i++) {
        corners[i].sx = i == 1 ? 20 : 10;
        corners[i].sy = i == 2 ? 20 : 10;
        corners[i].sz = 0;
        corners[i].rhw = 1;
        corners[i].color = 0xFFFFFFFF;
    }
    sprintf(line, "string %u, wave %s, midi %s, device %s", text_id,
            wave ? "there" : "missing", midi ? "there" : "missing",
            device ? "there" : "missing");
    say(line);
}

/* A locked surface is released: whether a call still waits. */
static void release_locked(void)
{
    IDirectDrawSurface *s = NULL;
    DDSURFACEDESC d;
    char line[200];
    HRESULT hr;
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    d.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_VIDEOMEMORY;
    d.dwWidth = d.dwHeight = 64;
    IDirectDraw_CreateSurface(dd, &d, &s, NULL);
    if (!s)
        return;
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    hr = IDirectDrawSurface_Lock(s, NULL, &d, DDLOCK_WAIT, NULL);
    for (op = 0; op < COUNT; op++)
        if (!strncmp(names[op], "FillRect", 8))
            break;
    ResetEvent(ended);
    sprintf(line, "Lock gives %08lX, Release %lu", (long)hr,
            IDirectDrawSurface_Release(s));
    say(line);
    SetEvent(go);
    Sleep(100);
    sprintf(line, "FillRect in the other thread after it: %s, %ld ms",
            WaitForSingleObject(ended, 0) ? "still waits" : "returned", took);
    say(line);
}
#endif

static long hold(int o, HRESULT *off)
{
    DDSURFACEDESC d;
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    op = o;
    ResetEvent(ended);
    if (IDirectDrawSurface_Lock(back, NULL, &d, DDLOCK_WAIT, NULL) != DD_OK)
        return -2;
    SetEvent(go);
    Sleep(60);
    *off = IDirectDrawSurface_Unlock(back, NULL);
    if (WaitForSingleObject(ended, 3000) != WAIT_OBJECT_0)
        return -1;
    return took;
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    static const char *const kinds[] = {"waits", "goes on"};
    DDSURFACEDESC d;
    DDSCAPS c;
    DSBUFFERDESC b;
    WAVEFORMATEX f = {WAVE_FORMAT_PCM, 1, 11025, 11025, 1, 8, 0};
    DWORD id;
    HANDLE t;
    HRESULT off = 0, hr;
    char line[200];
    int o;

    QueryPerformanceFrequency(&hz);
    window = CreateWindowA("STATIC", "syscalls", WS_POPUP | WS_VISIBLE, 0, 0,
                           640, 480, NULL, NULL, inst, NULL);
    memory = CreateCompatibleDC(NULL);
    wdc = GetDC(window);
    bitmap = CreateBitmap(8, 8, 1, 1, NULL);
    SelectObject(memory, bitmap);
    brush = CreateSolidBrush(0);
    menu = CreateMenu();
    region = CreateRectRgn(0, 0, 9, 9);
    font = GetStockObject(SYSTEM_FONT);
    mode.dmSize = sizeof mode;
    bi.bmiHeader.biSize = sizeof bi.bmiHeader;
    pf.dwSize = sizeof pf;
    caps.dwSize = sizeof caps;
    sd.dwSize = sizeof sd;
    joy.dwSize = sizeof joy;
    joy.dwFlags = JOY_RETURNALL;
    quiet.hwnd = window;
    go = CreateEventA(NULL, FALSE, FALSE, NULL);
    ended = CreateEventA(NULL, FALSE, FALSE, NULL);
    if (DirectSoundCreate(NULL, &ds, NULL) == DS_OK) {
        IDirectSound_SetCooperativeLevel(ds, window, DSSCL_NORMAL);
        memset(&b, 0, sizeof b);
        b.dwSize = sizeof b;
        b.dwFlags = DSBCAPS_CTRLVOLUME;
        b.dwBufferBytes = 11025;
        b.lpwfxFormat = &f;
        IDirectSound_CreateSoundBuffer(ds, &b, &sound, NULL);
    }
    DirectDrawCreate(NULL, &dd, NULL);
    IDirectDraw_SetCooperativeLevel(dd, window,
                                    DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
    IDirectDraw_SetDisplayMode(dd, 640, 480, 16);
    memset(&d, 0, sizeof d);
    d.dwSize = sizeof d;
    d.dwFlags = DDSD_CAPS | DDSD_BACKBUFFERCOUNT;
    d.ddsCaps.dwCaps = DDSCAPS_PRIMARYSURFACE | DDSCAPS_FLIP | DDSCAPS_COMPLEX;
#ifdef MORE
    d.ddsCaps.dwCaps |= DDSCAPS_3DDEVICE;
#endif
    d.dwBackBufferCount = 1;
    IDirectDraw_CreateSurface(dd, &d, &front, NULL);
    c.dwCaps = DDSCAPS_BACKBUFFER;
    IDirectDrawSurface_GetAttachedSurface(front, &c, &back);
    IDirectDraw_CreateClipper(dd, 0, &clipper, NULL);
    IDirectDraw_CreatePalette(dd, DDPCAPS_8BIT, &quads[0], &palette, NULL);
    sprintf(line, "surface %s, sound %s", back ? "there" : "missing",
            sound ? "there" : "missing");
    say(line);
#ifdef MORE
    set_up();
#endif
    t = CreateThread(NULL, 0, second, NULL, 0, &id);
    for (o = 0; o < COUNT; o++) {
        long ms;
        run(o); /* once before, so that what it loads is there */
        ms = hold(o, &off);
        sprintf(line, "%-8s %4ld ms  %.100s", kinds[ms >= 0 && ms < 30], ms,
                names[o]);
        say(line);
        if (ms < 0)
            break;
    }
    {
        long ms = hold(COUNT, &off);
        sprintf(line, "Unlock by the second thread: %ld ms, the first's then "
                      "gives %08lX", ms, (long)off);
        say(line);
    }
#ifdef MORE
    release_locked();
#endif
    t = CreateThread(NULL, 0, leaver, NULL, 0, &id);
    Sleep(20);
    {
        LARGE_INTEGER a, e;
        POINT p;
        QueryPerformanceCounter(&a);
        GetCursorPos(&p);
        QueryPerformanceCounter(&e);
        sprintf(line, "GetCursorPos while a thread that ends holds it: %ld ms",
                (long)((e.QuadPart - a.QuadPart) * 1000 / hz.QuadPart));
        say(line);
        memset(&d, 0, sizeof d);
        d.dwSize = sizeof d;
        hr = IDirectDrawSurface_Lock(back, NULL, &d, DDLOCK_WAIT, NULL);
        sprintf(line, "Lock after that thread's end gives %08lX", (long)hr);
        say(line);
    }
    say("done");
    ExitProcess(0);
}
