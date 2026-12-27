/* The names DirectInput gives the keyboard's keys. For DirectInput
   versions 3 and 5, the program creates the system keyboard, logs its
   capabilities and each object EnumObjects gives (instance, type and
   name), then sets a data format with one button for each of the 256
   offsets, as c_dfDIKeyboard has, and logs what GetObjectInfo by offset
   returns for each offset: its result and the name. Then, where
   DirectInput 8 is there, its EnumObjects and DIPROP_KEYNAME of three
   keys. Writes C:\DINAMES\DINAMES.TXT and quits. Built without the C
   runtime. */
#define INITGUID
#define DIRECTINPUT_VERSION 0x0500
#include <windows.h>
#include <dinput.h>

#ifndef DIDFT_OPTIONAL
#define DIDFT_OPTIONAL 0x80000000
#endif

typedef HRESULT(WINAPI *Create)(HINSTANCE, DWORD, LPDIRECTINPUTA *, LPUNKNOWN);

static HANDLE out;

static void say(const char *fmt, ...)
{
    char buf[512];
    DWORD n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(buf, fmt, ap);
    va_end(ap);
    WriteFile(out, buf, n, &n, NULL);
}

static BOOL CALLBACK each(LPCDIDEVICEOBJECTINSTANCEA o, LPVOID count)
{
    ++*(int *)count;
    say("  enum instance %u type %08X ofs %u \"%s\"\r\n",
        (unsigned)DIDFT_GETINSTANCE(o->dwType), (unsigned)o->dwType,
        (unsigned)o->dwOfs, o->tszName);
    return DIENUM_CONTINUE;
}

static DIOBJECTDATAFORMAT objs[256];

static void round(Create create, DWORD version)
{
    LPDIRECTINPUTA di = NULL;
    LPDIRECTINPUTDEVICEA dev = NULL;
    DIDATAFORMAT fmt;
    HRESULT hr;
    int i, count = 0;

    say("DirectInput version %X\r\n", (unsigned)version);
    hr = create(GetModuleHandleA(NULL), version, &di, NULL);
    say(" DirectInputCreateA %08X\r\n", (unsigned)hr);
    if (FAILED(hr))
        return;
    hr = IDirectInput_CreateDevice(di, &GUID_SysKeyboard, &dev, NULL);
    say(" CreateDevice %08X\r\n", (unsigned)hr);
    if (FAILED(hr)) {
        IDirectInput_Release(di);
        return;
    }
    {
        DIDEVCAPS_DX3 caps;
        BYTE *b = (BYTE *)&caps;
        DWORD k;
        for (k = 0; k < sizeof caps; k++)
            b[k] = 0;
        caps.dwSize = sizeof caps;
        hr = IDirectInputDevice_GetCapabilities(dev, (LPDIDEVCAPS)&caps);
        say(" GetCapabilities %08X: flags %08X type %08X axes %u buttons %u povs %u\r\n",
            (unsigned)hr, (unsigned)caps.dwFlags, (unsigned)caps.dwDevType,
            (unsigned)caps.dwAxes, (unsigned)caps.dwButtons, (unsigned)caps.dwPOVs);
    }
    hr = IDirectInputDevice_EnumObjects(dev, each, &count, DIDFT_ALL);
    say(" EnumObjects %08X, %d objects\r\n", (unsigned)hr, count);

    for (i = 0; i < 256; i++) {
        objs[i].pguid = &GUID_Key;
        objs[i].dwOfs = i;
        objs[i].dwType = DIDFT_BUTTON | DIDFT_OPTIONAL | DIDFT_MAKEINSTANCE(i);
        objs[i].dwFlags = 0;
    }
    fmt.dwSize = sizeof fmt;
    fmt.dwObjSize = sizeof(DIOBJECTDATAFORMAT);
    fmt.dwFlags = 0;
    fmt.dwDataSize = 256;
    fmt.dwNumObjs = 256;
    fmt.rgodf = objs;
    hr = IDirectInputDevice_SetDataFormat(dev, &fmt);
    say(" SetDataFormat %08X\r\n", (unsigned)hr);
    for (i = 0; i < 256; i++) {
        DIDEVICEOBJECTINSTANCE_DX3A o;
        {
            BYTE *b = (BYTE *)&o;
            DWORD k;
            for (k = 0; k < sizeof o; k++)
                b[k] = 0;
        }
        o.dwSize = sizeof o;
        hr = IDirectInputDevice_GetObjectInfo(dev, (LPDIDEVICEOBJECTINSTANCEA)&o, i,
                                              DIPH_BYOFFSET);
        if (SUCCEEDED(hr))
            say("  ofs %02X: %08X \"%s\"\r\n", i, (unsigned)hr, o.tszName);
        else
            say("  ofs %02X: %08X\r\n", i, (unsigned)hr);
    }
    IDirectInputDevice_Release(dev);
    IDirectInput_Release(di);
}

/* DirectInput 8, where DINPUT8.DLL is there, called through its
   tables, as dinput.h gives its interfaces only to DirectInput 8
   programs: the keyboard's objects as EnumObjects gives them, and
   DIPROP_KEYNAME of the keys at offsets 01h, 48h and CBh. */
typedef HRESULT(WINAPI *Create8)(HINSTANCE, DWORD, REFIID, void **, LPUNKNOWN);
typedef HRESULT(WINAPI *Method)();
DEFINE_GUID(IID_DI8A, 0xBF798030, 0x483A, 0x4DA2, 0xAA, 0x99, 0x5D, 0x64, 0xED, 0x36,
            0x97, 0x00);

static void round8(void)
{
    HMODULE lib = LoadLibraryA("DINPUT8.DLL");
    Create8 create = lib ? (Create8)GetProcAddress(lib, "DirectInput8Create") : NULL;
    void **di = NULL, **dev = NULL;
    HRESULT hr;
    int count = 0, i;
    static const DWORD keys[] = {0x01, 0x48, 0xCB};

    say("DINPUT8.DLL %s, DirectInput8Create %s\r\n", lib ? "loaded" : "missing",
        create ? "found" : "missing");
    if (!create)
        return;
    hr = create(GetModuleHandleA(NULL), 0x0800, &IID_DI8A, (void **)&di, NULL);
    say("DirectInput8Create %08X\r\n", (unsigned)hr);
    if (FAILED(hr))
        return;
    /* IDirectInput8A::CreateDevice is method 3. */
    hr = ((Method)((void **)*di)[3])(di, &GUID_SysKeyboard, &dev, NULL);
    say(" CreateDevice %08X\r\n", (unsigned)hr);
    if (FAILED(hr))
        return;
    /* IDirectInputDevice8A: EnumObjects 4, GetProperty 5, SetDataFormat 11. */
    hr = ((Method)((void **)*dev)[4])(dev, each, &count, DIDFT_ALL);
    say(" EnumObjects %08X, %d objects\r\n", (unsigned)hr, count);
    for (i = 0; i < 256; i++) {
        objs[i].pguid = &GUID_Key;
        objs[i].dwOfs = i;
        objs[i].dwType = DIDFT_BUTTON | DIDFT_OPTIONAL | DIDFT_MAKEINSTANCE(i);
        objs[i].dwFlags = 0;
    }
    {
        DIDATAFORMAT fmt;
        fmt.dwSize = sizeof fmt;
        fmt.dwObjSize = sizeof(DIOBJECTDATAFORMAT);
        fmt.dwFlags = 0;
        fmt.dwDataSize = 256;
        fmt.dwNumObjs = 256;
        fmt.rgodf = objs;
        hr = ((Method)((void **)*dev)[11])(dev, &fmt);
        say(" SetDataFormat %08X\r\n", (unsigned)hr);
    }
    for (i = 0; i < 3; i++) {
        struct {
            DIPROPHEADER h;
            WCHAR name[MAX_PATH];
        } p;
        char name[MAX_PATH];
        p.h.dwSize = sizeof p;
        p.h.dwHeaderSize = sizeof p.h;
        p.h.dwObj = keys[i];
        p.h.dwHow = DIPH_BYOFFSET;
        p.name[0] = 0;
        hr = ((Method)((void **)*dev)[5])(dev, (REFGUID)20, &p.h);
        name[0] = 0;
        WideCharToMultiByte(CP_ACP, 0, p.name, -1, name, sizeof name, NULL, NULL);
        say("  DIPROP_KEYNAME ofs %02X: %08X \"%s\"\r\n", (unsigned)keys[i],
            (unsigned)hr, SUCCEEDED(hr) ? name : "");
    }
}

void start(void)
{
    HMODULE lib;
    Create create;

    CreateDirectoryA("C:\\DINAMES", NULL);
    out = CreateFileA("C:\\DINAMES\\DINAMES.TXT", GENERIC_WRITE, 0, NULL,
                      CREATE_ALWAYS, 0, NULL);
    say("GetVersion %08X\r\n", (unsigned)GetVersion());
    lib = LoadLibraryA("DINPUT.DLL");
    create = lib ? (Create)GetProcAddress(lib, "DirectInputCreateA") : NULL;
    say("DINPUT.DLL %s, DirectInputCreateA %s\r\n", lib ? "loaded" : "missing",
        create ? "found" : "missing");
    if (create) {
        round(create, 0x0300);
        round(create, 0x0500);
    }
    round8();
    say("done\r\n");
    CloseHandle(out);
    ExitProcess(0);
}
