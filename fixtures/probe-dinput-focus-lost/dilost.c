/* What a DirectInput device acquired in the foreground returns once its
   window stops being the foreground window. For each of a keyboard and a
   mouse, non-exclusive and exclusive, the program acquires the device on
   its window, makes a second window of the same thread the foreground
   one, and logs what GetDeviceState returns twice, then GetDeviceData,
   what Acquire (or, in the last round, Unacquire) returns then, and
   GetDeviceState again; and once its own window is the foreground one
   again, what GetDeviceState, Acquire and GetDeviceState return. Writes
   C:\DILOST.TXT and quits. */
#define DIRECTINPUT_VERSION 0x0500
#include <windows.h>
#include <stdio.h>
#include <dinput.h>

static FILE *out;
static HWND win, other;

static void pump(void)
{
    MSG m;
    DWORD until = GetTickCount() + 500;
    while (GetTickCount() < until) {
        while (PeekMessage(&m, NULL, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessage(&m);
        }
        Sleep(10);
    }
}

static void front(HWND h)
{
    SetForegroundWindow(h);
    pump();
    fprintf(out, "  foreground is %s\n",
            GetForegroundWindow() == win ? "the device's window"
            : GetForegroundWindow() == other ? "the other window" : "another");
}

static void round(LPDIRECTINPUT di, const char *what, REFGUID guid,
                  LPCDIDATAFORMAT format, DWORD size, DWORD coop, int unacquire)
{
    LPDIRECTINPUTDEVICE d;
    BYTE state[256];
    DIDEVICEOBJECTDATA data[4];
    DIPROPDWORD prop;
    DWORD n;
    HRESULT r;
    fprintf(out, "%s, cooperative level %08lX%s\n", what, (long)coop,
            unacquire ? ", Unacquire after the loss" : "");
    front(win);
    r = IDirectInput_CreateDevice(di, guid, &d, NULL);
    if (r != DI_OK) {
        fprintf(out, "  CreateDevice %08lX\n", (long)r);
        return;
    }
    fprintf(out, "  SetDataFormat %08lX\n", (long)IDirectInputDevice_SetDataFormat(d, format));
    fprintf(out, "  SetCooperativeLevel %08lX\n",
            (long)IDirectInputDevice_SetCooperativeLevel(d, win, coop));
    prop.diph.dwSize = sizeof(prop);
    prop.diph.dwHeaderSize = sizeof(prop.diph);
    prop.diph.dwObj = 0;
    prop.diph.dwHow = DIPH_DEVICE;
    prop.dwData = 16;
    fprintf(out, "  SetProperty(BUFFERSIZE) %08lX\n",
            (long)IDirectInputDevice_SetProperty(d, DIPROP_BUFFERSIZE, &prop.diph));
    /* The device's window becomes the foreground one again after the
       device is made: an Acquire just after CreateDevice failed. */
    front(other);
    front(win);
    fprintf(out, "  Acquire %08lX\n", (long)IDirectInputDevice_Acquire(d));
    fprintf(out, "  GetDeviceState %08lX\n",
            (long)IDirectInputDevice_GetDeviceState(d, size, state));
    front(other);
    fprintf(out, "  GetDeviceState %08lX\n",
            (long)IDirectInputDevice_GetDeviceState(d, size, state));
    fprintf(out, "  GetDeviceState %08lX\n",
            (long)IDirectInputDevice_GetDeviceState(d, size, state));
    n = 4;
    fprintf(out, "  GetDeviceData %08lX\n",
            (long)IDirectInputDevice_GetDeviceData(d, sizeof(data[0]), data, &n, 0));
    if (unacquire)
        fprintf(out, "  Unacquire %08lX\n", (long)IDirectInputDevice_Unacquire(d));
    else
        fprintf(out, "  Acquire %08lX\n", (long)IDirectInputDevice_Acquire(d));
    fprintf(out, "  GetDeviceState %08lX\n",
            (long)IDirectInputDevice_GetDeviceState(d, size, state));
    front(win);
    fprintf(out, "  GetDeviceState %08lX\n",
            (long)IDirectInputDevice_GetDeviceState(d, size, state));
    fprintf(out, "  Acquire %08lX\n", (long)IDirectInputDevice_Acquire(d));
    fprintf(out, "  GetDeviceState %08lX\n",
            (long)IDirectInputDevice_GetDeviceState(d, size, state));
    IDirectInputDevice_Unacquire(d);
    IDirectInputDevice_Release(d);
    fflush(out);
}

static HWND make(HINSTANCE inst, int x)
{
    HWND h = CreateWindowEx(0, "dilost", "dilost", WS_POPUP | WS_VISIBLE, x, 0, 300, 200,
                            NULL, NULL, inst, NULL);
    ShowWindow(h, SW_SHOW);
    UpdateWindow(h);
    return h;
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASS c = {0};
    LPDIRECTINPUT di;
    HRESULT r;
    out = fopen("C:\\DILOST.TXT", "w");
    c.lpfnWndProc = DefWindowProc;
    c.hInstance = inst;
    c.hbrBackground = (HBRUSH)GetStockObject(GRAY_BRUSH);
    c.lpszClassName = "dilost";
    RegisterClass(&c);
    win = make(inst, 0);
    other = make(inst, 320);
    fprintf(out, "GetVersion %08lX\n", (long)GetVersion());
    r = DirectInputCreateA(inst, DIRECTINPUT_VERSION, &di, NULL);
    fprintf(out, "DirectInputCreateA %08lX\n", (long)r);
    if (r == DI_OK) {
        round(di, "mouse", &GUID_SysMouse, &c_dfDIMouse, sizeof(DIMOUSESTATE),
              DISCL_NONEXCLUSIVE | DISCL_FOREGROUND, 0);
        round(di, "mouse", &GUID_SysMouse, &c_dfDIMouse, sizeof(DIMOUSESTATE),
              DISCL_EXCLUSIVE | DISCL_FOREGROUND, 0);
        round(di, "keyboard", &GUID_SysKeyboard, &c_dfDIKeyboard, 256,
              DISCL_NONEXCLUSIVE | DISCL_FOREGROUND, 0);
        round(di, "keyboard", &GUID_SysKeyboard, &c_dfDIKeyboard, 256,
              DISCL_EXCLUSIVE | DISCL_FOREGROUND, 0);
        /* Windows gave the first round's window the foreground only
           after its Acquire, so the first round is made again here. */
        round(di, "mouse", &GUID_SysMouse, &c_dfDIMouse, sizeof(DIMOUSESTATE),
              DISCL_NONEXCLUSIVE | DISCL_FOREGROUND, 0);
        round(di, "keyboard", &GUID_SysKeyboard, &c_dfDIKeyboard, 256,
              DISCL_NONEXCLUSIVE | DISCL_FOREGROUND, 1);
        IDirectInput_Release(di);
    }
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
