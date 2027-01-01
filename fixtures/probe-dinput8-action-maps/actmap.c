/* ACTMAP.EXE: what DirectInput 8 does for action maps on Windows 98 SE
   (#378, #3399: Need for Speed Underground 2 reads its keyboard through
   one). Writes C:\PRB\PRB.TXT, ending with a line "done". It presses keys
   and moves the mouse itself, with keybd_event and mouse_event. Build
   with Open Watcom (build.cmd). */
#define DIRECTINPUT_VERSION 0x0800
#define CINTERFACE
#include <windows.h>
#include <conio.h>
#include <stdarg.h>
#include <dinput.h>

#define G(n, a, b, c, d, e, f, g, h, i, j, k) \
    static const GUID n = {a, b, c, {d, e, f, g, h, i, j, k}}
G(iid_di8, 0xBF798030, 0x483A, 0x4DA2, 0xAA, 0x99, 0x5D, 0x64, 0xED, 0x36, 0x97, 0);
G(sys_key, 0x6F1D2B61, 0xD5A0, 0x11CF, 0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0, 0);
G(sys_mouse, 0x6F1D2B60, 0xD5A0, 0x11CF, 0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0, 0);
static GUID map_id = {0x5A3C1D20, 0x77F1, 0x4B6E, {0x8A, 0x11, 1, 2, 3, 4, 5, 6}};
static const GUID zero;

static HANDLE logf;
static HWND window;
static IDirectInput8A *di;
static IDirectInputDevice8A *key, *mouse;

static void put(const char *fmt, ...)
{
    char line[1024];
    DWORD n;
    va_list ap;
    va_start(ap, fmt);
    wvsprintfA(line, fmt, ap);
    va_end(ap);
    lstrcatA(line, "\r\n");
    WriteFile(logf, line, lstrlenA(line), &n, NULL);
    FlushFileBuffers(logf);
}

static const char *guid(const GUID *g)
{
    static char other[40];
    if (!memcmp(g, &sys_key, 16)) return "keyboard";
    if (!memcmp(g, &sys_mouse, 16)) return "mouse";
    if (!memcmp(g, &zero, 16)) return "zero";
    wsprintfA(other, "%08lX...", g->Data1);
    return other;
}

/* ---- the formats ---- */
#define K(k) (0x81000400 | (k))
static DIACTIONA acts[32];
static DIACTIONFORMATA fmt;
/* The actions' name, with room after it: EnumDevicesBySemantics refuses
   one whose page ends soon after it. */
static char name_room[1024] = "action";

static void action(DWORD data, DWORD sem, DWORD flags)
{
    DIACTIONA *a = &acts[fmt.dwNumActions++];
    ZeroMemory(a, sizeof *a);
    a->uAppData = data;
    a->dwSemantic = sem;
    a->dwFlags = flags;
    a->lptszActionName = name_room;
    fmt.dwDataSize = fmt.dwNumActions * 4;
}

/* A new map, whose GUID no earlier test saved one for. */
static void begin(void)
{
    map_id.Data1++;
    ZeroMemory(&fmt, sizeof fmt);
    fmt.dwSize = sizeof fmt;
    fmt.dwActionSize = sizeof(DIACTIONA);
    fmt.rgoAction = acts;
    fmt.guidActionMap = map_id;
    fmt.dwGenre = DIVIRTUAL_DRIVING_RACE;
    fmt.dwBufferSize = 16;
    fmt.lAxisMin = -100;
    fmt.lAxisMax = 100;
    lstrcpyA(fmt.tszActionMap, "rust-dos probe");
}

static void keys_only(void)
{
    begin();
    action(0x101, K(DIK_A), 0);
    action(0x102, K(DIK_B), 0);
    action(0x101, K(DIK_UP), 0);      /* the first one's data again */
}

/* The first key again, for another action. */
static void key_twice(void)
{
    keys_only();
    action(0x103, K(DIK_A), 0);
}

static void mouse_only(void)
{
    begin();
    action(0x201, DIMOUSE_XAXIS, 0);
    action(0x202, DIMOUSE_BUTTON0, 0);
}

static void everything(void)
{
    begin();
    action(0x101, K(DIK_A), 0);
    action(0x201, DIMOUSE_XAXIS, 0);
    action(0x202, DIMOUSE_BUTTON0, 0);
    action(0x301, DIAXIS_DRIVINGR_STEER, 0);
    action(0x302, DIBUTTON_DRIVINGR_SHIFTUP, 0);
    action(0x401, K(DIK_C), DIA_APPNOMAP);
    action(0x402, K(DIK_D), DIA_APPFIXED);
    action(0x403, K(0x7F), 0);        /* no such key */
    action(0x404, 0x12345678, 0);     /* no such semantic */
    action(0x405, 0, DIA_APPMAPPED);
    acts[9].guidInstance = sys_key;
    acts[9].dwObjID = DIDFT_MAKEINSTANCE(DIK_E) | DIDFT_PSHBUTTON;
    action(0x406, DIMOUSE_WHEEL, 0);
    action(0x407, DIMOUSE_YAXIS, DIA_NORANGE);
    action(0x408, 0x81000000 | DIK_F, 0);
}

/* The same without the semantics that there aren't. */
static void valid(void)
{
    begin();
    action(0x101, K(DIK_A), 0);
    action(0x201, DIMOUSE_XAXIS, 0);
    action(0x202, DIMOUSE_BUTTON0, 0);
    action(0x301, DIAXIS_DRIVINGR_STEER, 0);
    action(0x302, DIBUTTON_DRIVINGR_SHIFTUP, 0);
    action(0x401, K(DIK_C), DIA_APPNOMAP);
    action(0x402, K(DIK_D), DIA_APPFIXED);
    action(0x406, DIMOUSE_WHEEL, 0);
}

static void virtual_only(void)
{
    begin();
    action(0x301, DIAXIS_DRIVINGR_STEER, 0);
    action(0x302, DIBUTTON_DRIVINGR_SHIFTUP, 0);
}

static void rest(const char *name)
{
    put("%s: format now size %lu actions %lu data %lu buffer %lu time %08lX:%08lX CRC %08lX",
        name, fmt.dwSize, fmt.dwNumActions, fmt.dwDataSize, fmt.dwBufferSize,
        fmt.ftTimeStamp.dwHighDateTime, fmt.ftTimeStamp.dwLowDateTime, fmt.dwCRC ? 1 : 0);
}

static void shown(const char *name)
{
    DWORD i;
    for (i = 0; i < fmt.dwNumActions; i++)
        put("%s: action %lu data %03lX semantic %08lX flags %lX guid %s object %08lX how %08lX",
            name, i, (DWORD)acts[i].uAppData, acts[i].dwSemantic, acts[i].dwFlags,
            guid(&acts[i].guidInstance), acts[i].dwObjID, acts[i].dwHow);
}

/* ---- 1: EnumDevicesBySemantics ---- */
static int stop_after, count;

static BOOL PASCAL each(LPCDIDEVICEINSTANCEA d, IDirectInputDevice8A *dev,
                        DWORD flags, DWORD left, LPVOID ref)
{
    DIPROPDWORD p;
    HRESULT r;
    IDirectInputDevice8_AddRef(dev);
    put("  callback: size %lu %s type %08lX flags %08lX left %lu ref %08lX refs %lu device %s",
        d->dwSize, guid(&d->guidInstance), d->dwDevType, flags, left, (DWORD)ref,
        IDirectInputDevice8_Release(dev),
        dev == key ? "ours" : dev == mouse ? "ours" : "a new one");
    p.diph.dwSize = sizeof p; p.diph.dwHeaderSize = sizeof p.diph;
    p.diph.dwObj = 0; p.diph.dwHow = DIPH_DEVICE; p.dwData = 0xABABABAB;
    r = IDirectInputDevice8_GetProperty(dev, DIPROP_BUFFERSIZE, &p.diph);
    put("  its buffer size: %08lX %lu, Acquire %08lX", r, p.dwData,
        IDirectInputDevice8_Acquire(dev));
    IDirectInputDevice8_Unacquire(dev);
    return ++count != stop_after;
}

static BOOL PASCAL quiet(LPCDIDEVICEINSTANCEA d, IDirectInputDevice8A *dev,
                         DWORD flags, DWORD left, LPVOID ref)
{
    return DIENUM_CONTINUE;
}

static void by(const char *name, LPCSTR user, DWORD flags)
{
    HRESULT r;
    count = 0;
    r = IDirectInput8_EnumDevicesBySemantics(di, user, &fmt, each, (void *)0x1234, flags);
    put("1 %s: %08lX, %d called", name, r, count);
}

static void one_key(void)
{
    begin();
    action(0x101, K(DIK_A), 0);
}

/* A genre's actions beside the keys, as a game has them. */
static void genre_and_keys(void)
{
    begin();
    action(0x301, DIAXIS_DRIVINGR_STEER, 0);
    action(0x302, DIBUTTON_DRIVINGR_SHIFTUP, 0);
    action(0x101, K(DIK_A), 0);
    action(0x102, K(DIK_B), 0);
}

static void each_user(const char *name, void (*make)(void))
{
    char line[80];
    make(); wsprintfA(line, "%s, no user", name); by(line, NULL, 0);
    make(); wsprintfA(line, "%s, user ''", name); by(line, "", 0);
    make(); wsprintfA(line, "%s, a user", name); by(line, "Somebody", 0);
}

static void t1(void)
{
    static const DWORD flags[] = {DIEDBSFL_THISUSER, DIEDBSFL_FORCEFEEDBACK,
        DIEDBSFL_AVAILABLEDEVICES, DIEDBSFL_MULTIMICEKEYBOARDS,
        DIEDBSFL_NONGAMINGDEVICES, 1, 0x8000};
    char name[60];
    HRESULT r;
    int i;
    keys_only(); by("keys, no user", NULL, 0); shown("1 keys after");
    rest("1 keys after");
    keys_only(); acts[0].guidInstance = map_id; by("keys, one's guid set", NULL, 0);
    keys_only(); acts[0].guidInstance = sys_key; by("keys, one's guid the keyboard's", NULL, 0);
    keys_only(); acts[0].dwObjID = 0xABABABAB; by("keys, one's object set", NULL, 0);
    keys_only(); acts[0].dwHow = 0xABABABAB; by("keys, one's how set", NULL, 0);
    keys_only(); acts[0].dwHow = DIAH_DEFAULT; by("keys, one's how 20", NULL, 0);
    {
        static const int lefts[] = {7, 8, 64, 127, 128, 255, 256, 259, 260, 261, 300, 512, 519, 520, 521};
        char *page = VirtualAlloc(NULL, 4096, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
        for (i = 0; i < sizeof lefts / sizeof *lefts; i++) {
            one_key();
            acts[0].lptszActionName = page + 4096 - lefts[i];
            lstrcpyA((char *)acts[0].lptszActionName, "action");
            r = IDirectInput8_EnumDevicesBySemantics(di, NULL, &fmt, quiet, NULL, 0);
            put("1 a name %d bytes before its page's end: %08lX", lefts[i], r);
        }
        one_key(); acts[0].lptszActionName = (LPCSTR)0x1234;
        r = IDirectInput8_EnumDevicesBySemantics(di, NULL, &fmt, quiet, NULL, 0);
        put("1 a name at 1234h: %08lX", r);
        one_key(); acts[0].lptszActionName = (LPCSTR)0x80;
        r = IDirectInput8_EnumDevicesBySemantics(di, NULL, &fmt, quiet, NULL, 0);
        put("1 a name at 80h: %08lX", r);
        r = IDirectInputDevice8_BuildActionMap(key, &fmt, NULL, 0);
        put("1 the same to BuildActionMap: %08lX", r);
        r = IDirectInputDevice8_SetActionMap(key, &fmt, NULL, 0);
        put("1 the same to SetActionMap: %08lX", r);
    }
    each_user("keys", keys_only);
    each_user("one key", one_key);
    each_user("one key twice", key_twice);
    each_user("the mouse", mouse_only);
    each_user("a genre and keys", genre_and_keys);
    one_key(); fmt.hInstString = GetModuleHandle(NULL); by("one key, an instance", NULL, 0);
    one_key(); acts[0].lptszActionName = NULL; by("one key, no name", NULL, 0);
    one_key(); fmt.dwBufferSize = 0; by("one key, no buffer", NULL, 0);
    one_key(); fmt.lAxisMin = 0; fmt.lAxisMax = 255; by("one key, 0 to 255", NULL, 0);
    everything(); by("everything", NULL, 0);
    virtual_only(); by("a genre's semantics", NULL, 0);
    begin(); action(1, 0x12345678, 0); by("an unknown semantic", NULL, 0);
    begin(); action(1, K(DIK_A), DIA_APPNOMAP); by("a key that isn't to be mapped", NULL, 0);
    for (i = 0; i < sizeof flags / sizeof *flags; i++) {
        keys_only();
        wsprintfA(name, "keys, flags %lX", flags[i]);
        by(name, NULL, flags[i]);
    }
    keys_only(); by("keys, a user and flags 10", "Somebody", DIEDBSFL_THISUSER);
    stop_after = 1;
    everything(); by("everything, stopped at once", NULL, 0);
    stop_after = 0;
    begin(); by("no actions", NULL, 0);
    keys_only(); fmt.dwSize--; by("dwSize 1 less", NULL, 0);
    keys_only(); fmt.dwActionSize += 4; by("dwActionSize 4 more", NULL, 0);
    keys_only(); fmt.dwDataSize = 4; by("dwDataSize 4", NULL, 0);
    keys_only(); fmt.dwDataSize = 64; by("dwDataSize 64", NULL, 0);
    keys_only(); fmt.guidActionMap = zero; by("a zero map", NULL, 0);
    keys_only(); fmt.dwGenre = 0; by("genre 0", NULL, 0);
    keys_only(); fmt.dwGenre = 0x7F000000; by("genre 7F000000h", NULL, 0);
    keys_only(); fmt.dwBufferSize = 0; by("no buffer", NULL, 0);
    keys_only(); fmt.lAxisMin = 5; fmt.lAxisMax = 5; by("no range", NULL, 0);
    keys_only(); fmt.tszActionMap[0] = 0; by("no name", NULL, 0);
    keys_only();
    r = IDirectInput8_EnumDevicesBySemantics(di, NULL, &fmt, NULL, NULL, 0);
    put("1 no callback: %08lX", r);
    r = IDirectInput8_EnumDevicesBySemantics(di, NULL, NULL, each, NULL, 0);
    put("1 no format: %08lX", r);
}

/* ---- 2: BuildActionMap ---- */
static void build(const char *name, IDirectInputDevice8A *dev, LPCSTR user, DWORD flags)
{
    HRESULT r = IDirectInputDevice8_BuildActionMap(dev, &fmt, user, flags);
    put("2 %s: %08lX", name, r);
    shown("2");
}

static void t2(void)
{

    static const DWORD flags[] = {DIDBAM_PRESERVE, DIDBAM_INITIALIZE,
        DIDBAM_HWDEFAULTS, DIDBAM_PRESERVE | DIDBAM_INITIALIZE, 8};
    char name[60];
    HRESULT r;
    int i;
    keys_only(); build("keys on the keyboard", key, NULL, 0); rest("2 then");
    build("again", key, NULL, 0);
    key_twice(); build("a key twice", key, NULL, 0);
    keys_only(); build("keys on the mouse", mouse, NULL, 0);
    mouse_only(); build("the mouse's on the mouse", mouse, NULL, 0);
    mouse_only(); build("the mouse's on the keyboard", key, NULL, 0);
    everything(); build("everything on the keyboard", key, NULL, 0);
    build("everything then on the mouse", mouse, NULL, 0);
    valid(); build("the valid ones on the keyboard", key, NULL, 0);
    build("the valid ones then on the mouse", mouse, NULL, 0);
    begin(); action(1, K(0x7F), 0); action(2, K(DIK_A), 0);
    build("a key that isn't there", key, NULL, 0);
    begin(); action(1, 0x12345678, 0); action(2, K(DIK_A), 0);
    build("an unknown semantic", key, NULL, 0);
    begin(); action(1, 0x81000000 | DIK_F, 0); action(2, K(DIK_A), 0);
    build("a key without its type", key, NULL, 0);
    virtual_only(); build("a genre's on the keyboard", key, NULL, 0);
    virtual_only(); build("a genre's on the mouse", mouse, NULL, 0);
    for (i = 0; i < sizeof flags / sizeof *flags; i++) {
        keys_only();
        wsprintfA(name, "keys, flags %lX", flags[i]);
        build(name, key, NULL, flags[i]);
    }
    keys_only(); build("keys, a user", key, "Somebody", 0);
    keys_only(); fmt.dwSize--; build("dwSize 1 less", key, NULL, 0);
    keys_only(); fmt.dwDataSize = 4; build("dwDataSize 4", key, NULL, 0);
    begin(); build("no actions", key, NULL, 0);
    begin(); action(1, DIMOUSE_WHEEL, 0); build("the wheel", mouse, NULL, 0);
    begin(); action(1, DIMOUSE_YAXIS, DIA_NORANGE); build("an axis without a range", mouse, NULL, 0);
    begin(); action(1, K(DIK_D), DIA_NORANGE); build("a key without a range", key, NULL, 0);
    begin(); action(1, K(DIK_D), DIA_APPFIXED); build("a key that is fixed", key, NULL, 0);
    begin(); action(1, K(DIK_D), DIA_APPNOMAP); build("a key that isn't to be mapped", key, NULL, 0);
    begin(); action(1, K(DIK_D), DIA_FORCEFEEDBACK); build("a key with force feedback", key, NULL, 0);
    begin(); action(1, K(DIK_D), 0x20); build("a key with flag 20", key, NULL, 0);
    begin(); action(1, 0, DIA_APPMAPPED); acts[0].guidInstance = sys_key;
    acts[0].dwObjID = DIDFT_MAKEINSTANCE(DIK_E) | DIDFT_PSHBUTTON;
    build("the program's own mapping", key, NULL, 0);
    begin(); action(1, K(DIK_E), DIA_APPMAPPED); acts[0].guidInstance = sys_key;
    acts[0].dwObjID = DIDFT_MAKEINSTANCE(DIK_E) | DIDFT_PSHBUTTON;
    build("the program's own mapping with a semantic", key, NULL, 0);
    begin(); action(1, K(DIK_A), 0); acts[0].dwHow = DIAH_USERCONFIG;
    acts[0].guidInstance = sys_mouse; acts[0].dwObjID = 5;
    build("fields set before", key, NULL, 0);
    begin(); action(1, K(DIK_A), 0); fmt.dwBufferSize = 0; build("no buffer", key, NULL, 0);
    begin(); action(1, K(DIK_A), 0); fmt.dwGenre = 0; build("genre 0", key, NULL, 0);
    begin(); action(1, K(DIK_A), 0); fmt.dwGenre = 0x7F000000; build("genre 7F000000h", key, NULL, 0);
    begin(); action(1, K(DIK_A), 0); fmt.guidActionMap = zero; build("a zero map", key, NULL, 0);
    begin(); action(1, K(DIK_A), 0); fmt.tszActionMap[0] = 0; build("no map name", key, NULL, 0);
    begin(); action(1, K(DIK_A), 0); acts[0].lptszActionName = NULL; build("no action name", key, NULL, 0);
    begin(); action(1, K(DIK_A), 0); fmt.lAxisMin = fmt.lAxisMax = 5; build("no range", key, NULL, 0);
    begin(); action(1, DIMOUSE_XAXIS, 0); action(2, DIMOUSE_XAXIS, 0);
    build("an axis twice", mouse, NULL, 0);
    begin(); action(1, DIAXIS_DRIVINGR_STEER, 0); action(2, DIAXIS_DRIVINGR_STEER, 0);
    build("a genre's semantic twice", key, NULL, 0);
    r = IDirectInputDevice8_BuildActionMap(key, NULL, NULL, 0);
    put("2 no format: %08lX", r);
}

/* ---- 3: SetActionMap and the data ---- */
static void pump(DWORD ms)
{
    MSG m;
    DWORD end = GetTickCount() + ms;
    while ((int)(end - GetTickCount()) > 0) {
        while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) DispatchMessageA(&m);
        Sleep(10);
    }
}

/* The 8042's commands D2h and D3h: the byte comes out of it as though
   the keyboard, or the mouse, had sent it, interrupt included.
   DirectInput reads the keyboard below keybd_event, whose keys it
   doesn't see. */
static void from_8042(int command, int byte)
{
    int i;
    for (i = 0; i < 100000 && inp(0x64) & 3; i++) ;
    outp(0x64, command);
    for (i = 0; i < 100000 && inp(0x64) & 2; i++) ;
    outp(0x60, byte);
    pump(20);
}

static void scan(BYTE dik, int up)
{
    if (dik & 0x80) from_8042(0xD2, 0xE0);
    from_8042(0xD2, (dik & 0x7F) | (up ? 0x80 : 0));
}

static void press(BYTE dik)
{
    scan(dik, 0);
    pump(60);
    scan(dik, 1);
    pump(60);
}

/* A packet of a PS/2 mouse. */
static void mouse_sends(int buttons, int dx, int dy)
{
    from_8042(0xD3, 8 | buttons | (dx < 0 ? 0x10 : 0) | (dy < 0 ? 0x20 : 0));
    from_8042(0xD3, dx & 0xFF);
    from_8042(0xD3, dy & 0xFF);
    pump(60);
}

static HRESULT property(IDirectInputDevice8A *dev, int which, DWORD obj, DWORD how, DWORD *out)
{
    DIPROPDWORD p;
    DIPROPPOINTER q;
    HRESULT r;
    if (which == 22) {
        q.diph.dwSize = sizeof q; q.diph.dwHeaderSize = sizeof q.diph;
        q.diph.dwObj = obj; q.diph.dwHow = how; q.uData = 0xABABABAB;
        r = IDirectInputDevice8_GetProperty(dev, DIPROP_APPDATA, &q.diph);
        *out = (DWORD)q.uData;
        return r;
    }
    p.diph.dwSize = sizeof p; p.diph.dwHeaderSize = sizeof p.diph;
    p.diph.dwObj = obj; p.diph.dwHow = how; p.dwData = 0xABABABAB;
    r = IDirectInputDevice8_GetProperty(dev, DIPROP_BUFFERSIZE, &p.diph);
    *out = p.dwData;
    return r;
}

static void username(const char *name, IDirectInputDevice8A *dev)
{
    DIPROPSTRING s;
    char text[64];
    HRESULT r;
    s.diph.dwSize = sizeof s; s.diph.dwHeaderSize = sizeof s.diph;
    s.diph.dwObj = 0; s.diph.dwHow = DIPH_DEVICE;
    memset(s.wsz, 0, sizeof s.wsz);
    r = IDirectInputDevice8_GetProperty(dev, DIPROP_USERNAME, &s.diph);
    WideCharToMultiByte(CP_ACP, 0, s.wsz, -1, text, sizeof text, NULL, NULL);
    put("%s: user name %08lX '%s'", name, r, text);
}

static void set(const char *name, IDirectInputDevice8A *dev, LPCSTR user, DWORD flags)
{
    DWORD v;
    HRESULT r = IDirectInputDevice8_SetActionMap(dev, &fmt, user, flags);
    put("3 %s: SetActionMap %08lX", name, r);
    r = property(dev, 1, 0, DIPH_DEVICE, &v);
    put("3 %s: buffer size %08lX %lu", name, r, v);
}

static void data(const char *name, IDirectInputDevice8A *dev)
{
    DIDEVICEOBJECTDATA e[16];
    DWORD n = 16, i;
    HRESULT r = IDirectInputDevice8_GetDeviceData(dev, sizeof *e, e, &n, 0);
    put("3 %s: GetDeviceData %08lX, %lu", name, r, n);
    for (i = 0; i < n && !FAILED(r); i++)
        put("3 %s:  offset %08lX data %08lX app %08lX", name, e[i].dwOfs, e[i].dwData,
            (DWORD)e[i].uAppData);
}

static void state(const char *name, IDirectInputDevice8A *dev, DWORD size)
{
    DWORD s[64], i;
    char line[400];
    HRESULT r;
    memset(s, 0xAB, sizeof s);
    r = IDirectInputDevice8_GetDeviceState(dev, size, s);
    wsprintfA(line, "3 %s: GetDeviceState of %lu %08lX:", name, size, r);
    for (i = 0; i < 14; i++) wsprintfA(line + lstrlenA(line), " %lX", s[i]);
    put("%s", line);
}

static void t3(void)
{
    DWORD v;
    HRESULT r;
    GUID saved;
    DIPROPPOINTER q;
    keys_only();
    set("keys not built", key, NULL, 0);
    saved = fmt.guidActionMap;
    keys_only(); fmt.guidActionMap = saved;
    r = IDirectInputDevice8_BuildActionMap(key, &fmt, NULL, 0);
    put("3 the saved empty map: BuildActionMap %08lX", r);
    shown("3 the saved empty map");
    keys_only(); fmt.guidActionMap = saved;
    r = IDirectInputDevice8_BuildActionMap(key, &fmt, NULL, DIDBAM_HWDEFAULTS);
    put("3 the same with the defaults: BuildActionMap %08lX", r);
    shown("3 the same with the defaults");
    keys_only();
    IDirectInputDevice8_BuildActionMap(key, &fmt, NULL, 0);
    set("keys", key, NULL, 0);
    username("3 keys", key);
    shown("3 keys");
    set("keys again", key, NULL, 0);
    saved = fmt.guidActionMap;
    keys_only(); fmt.guidActionMap = saved;
    r = IDirectInputDevice8_BuildActionMap(key, &fmt, NULL, 0);
    put("3 the saved map: BuildActionMap %08lX", r);
    shown("3 the saved map");
    r = property(key, 22, DIK_A, DIPH_BYOFFSET, &v);
    put("3 the data at offset %d: %08lX %lX", DIK_A, r, v);
    r = property(key, 22, 0, DIPH_BYOFFSET, &v);
    put("3 the data at offset 0: %08lX %lX", r, v);
    r = property(key, 22, 4, DIPH_BYOFFSET, &v);
    put("3 the data at offset 4: %08lX %lX", r, v);
    r = property(key, 22, DIDFT_MAKEINSTANCE(DIK_A) | DIDFT_PSHBUTTON, DIPH_BYID, &v);
    put("3 the data of A: %08lX %lX", r, v);
    r = property(key, 22, DIDFT_MAKEINSTANCE(DIK_Z) | DIDFT_PSHBUTTON, DIPH_BYID, &v);
    put("3 the data of Z: %08lX %lX", r, v);
    q.diph.dwSize = sizeof q; q.diph.dwHeaderSize = sizeof q.diph;
    q.diph.dwObj = DIDFT_MAKEINSTANCE(DIK_Z) | DIDFT_PSHBUTTON;
    q.diph.dwHow = DIPH_BYID; q.uData = 0x1234;
    r = IDirectInputDevice8_SetProperty(key, DIPROP_APPDATA, &q.diph);
    put("3 SetProperty of the data of Z: %08lX", r);
    r = IDirectInputDevice8_SetCooperativeLevel(key, window, DISCL_FOREGROUND | DISCL_NONEXCLUSIVE);
    put("3 keys: SetCooperativeLevel %08lX", r);
    r = IDirectInputDevice8_Acquire(key);
    put("3 keys: Acquire %08lX", r);
    pump(200);
    data("keys, nothing pressed", key);
    keybd_event('A', DIK_A, 0, 0); keybd_event('A', DIK_A, KEYEVENTF_KEYUP, 0); pump(60);
    data("A from keybd_event", key);
    press(DIK_A);
    data("A pressed", key);
    press(DIK_B);
    press(DIK_UP);
    press(DIK_Z);
    data("B, Up and Z pressed", key);
    scan(DIK_A, 0); scan(DIK_B, 0);
    state("A and B held", key, 12);
    state("A and B held, 256 asked", key, 256);
    scan(DIK_A, 1); scan(DIK_B, 1);
    state("none held", key, 12);
    data("A and B held", key);
    r = IDirectInputDevice8_SetActionMap(key, &fmt, NULL, 0);
    put("3 SetActionMap while acquired: %08lX", r);
    r = IDirectInputDevice8_BuildActionMap(key, &fmt, NULL, 0);
    put("3 BuildActionMap while acquired: %08lX", r);
    IDirectInputDevice8_Unacquire(key);

    keys_only(); fmt.dwBufferSize = 0;
    IDirectInputDevice8_BuildActionMap(key, &fmt, NULL, 0);
    set("keys with no buffer", key, NULL, 0);
    keys_only(); fmt.dwNumActions = 1; fmt.dwDataSize = 4;
    IDirectInputDevice8_BuildActionMap(key, &fmt, "Somebody", 0);
    set("one key for a user", key, "Somebody", 0);
    username("3 one key for a user", key);
    r = property(key, 22, DIDFT_MAKEINSTANCE(DIK_B) | DIDFT_PSHBUTTON, DIPH_BYID, &v);
    put("3 the data of B then: %08lX %lX", r, v);
    set("one key, flags 1", key, NULL, DIDSAM_NOUSER);
    username("3 one key, flags 1", key);
    set("one key, flags 2", key, NULL, DIDSAM_FORCESAVE);
    set("one key, flags 4", key, NULL, 4);
    set("one key, flags 3", key, NULL, 3);

    valid();
    IDirectInputDevice8_BuildActionMap(key, &fmt, NULL, 0);
    set("everything on the keyboard", key, NULL, 0);
    IDirectInputDevice8_Acquire(key); pump(100);
    press(DIK_A); press(DIK_C); press(DIK_D); press(DIK_E);
    scan(DIK_D, 0);
    state("everything, D held", key, 32);
    scan(DIK_D, 1);
    data("everything, A, C, D and E pressed", key);
    IDirectInputDevice8_Unacquire(key);
    IDirectInputDevice8_BuildActionMap(mouse, &fmt, NULL, 0);
    set("everything on the mouse", mouse, NULL, 0);
    shown("3 everything");
    r = IDirectInputDevice8_SetCooperativeLevel(mouse, window, DISCL_FOREGROUND | DISCL_NONEXCLUSIVE);
    put("3 the mouse: SetCooperativeLevel %08lX", r);
    r = IDirectInputDevice8_Acquire(mouse);
    put("3 the mouse: Acquire %08lX", r);
    pump(100);
    mouse_sends(0, 4, -3);
    mouse_sends(1, 2, 0);
    state("the mouse moved, its button held", mouse, 32);
    state("the same again", mouse, 32);
    mouse_sends(0, 0, 0);
    mouse_sends(2, 0, 0);
    mouse_sends(0, 0, 0);
    data("the mouse moved and clicked", mouse);
    {
        DIPROPDWORD p;
        DIPROPRANGE q;
        p.diph.dwSize = sizeof p; p.diph.dwHeaderSize = sizeof p.diph;
        p.diph.dwObj = 0; p.diph.dwHow = DIPH_DEVICE;
        r = IDirectInputDevice8_GetProperty(mouse, DIPROP_AXISMODE, &p.diph);
        put("3 the mouse: its axis mode %08lX %lu", r, p.dwData);
        q.diph.dwSize = sizeof q; q.diph.dwHeaderSize = sizeof q.diph;
        q.diph.dwObj = 4; q.diph.dwHow = DIPH_BYOFFSET;
        r = IDirectInputDevice8_GetProperty(mouse, DIPROP_RANGE, &q.diph);
        put("3 the mouse: its X axis's range %08lX %ld %ld", r, q.lMin, q.lMax);
    }
    IDirectInputDevice8_Unacquire(mouse);
    virtual_only();
    IDirectInputDevice8_BuildActionMap(key, &fmt, NULL, 0);
    set("a genre's on the keyboard", key, NULL, 0);
    r = IDirectInputDevice8_Acquire(key);
    put("3 then Acquire %08lX", r);
    IDirectInputDevice8_Unacquire(key);
}

/* ---- 4: the order of a game: the devices as the enumeration gives them ---- */
static IDirectInputDevice8A *given;

static BOOL PASCAL take(LPCDIDEVICEINSTANCEA d, IDirectInputDevice8A *dev,
                        DWORD flags, DWORD left, LPVOID ref)
{
    HRESULT b, s;
    if (GET_DIDEVICE_TYPE(d->dwDevType) != DI8DEVTYPE_KEYBOARD) return DIENUM_CONTINUE;
    b = IDirectInputDevice8_BuildActionMap(dev, &fmt, NULL, 0);
    shown("4 in the callback");
    s = IDirectInputDevice8_SetActionMap(dev, &fmt, NULL, 0);
    put("4 in the callback: BuildActionMap %08lX SetActionMap %08lX", b, s);
    given = dev;
    IDirectInputDevice8_AddRef(dev);
    return DIENUM_CONTINUE;
}

static void t4(void)
{
    keys_only();
    IDirectInput8_EnumDevicesBySemantics(di, NULL, &fmt, take, NULL, 0);
    if (!given) return;
    IDirectInputDevice8_SetCooperativeLevel(given, window, DISCL_FOREGROUND | DISCL_NONEXCLUSIVE);
    IDirectInputDevice8_BuildActionMap(given, &fmt, NULL, 0);
    shown("4 built again after the enumeration");
    put("4 Acquire %08lX", IDirectInputDevice8_Acquire(given));
    pump(100);
    press(DIK_A);
    data("4 the device given, A pressed", given);
    IDirectInputDevice8_Unacquire(given);
    put("4 refs after the enumeration %lu", IDirectInputDevice8_Release(given));
}

/* ---- 5: who the devices belong to afterwards, and the saved files ---- */
static void list(const char *dir)
{
    char path[MAX_PATH];
    WIN32_FIND_DATAA f;
    HANDLE h;
    wsprintfA(path, "%s\\*", dir);
    h = FindFirstFileA(path, &f);
    if (h == INVALID_HANDLE_VALUE) { put("5 %s: none", dir); return; }
    do {
        if (f.cFileName[0] == '.') continue;
        wsprintfA(path, "%s\\%s", dir, f.cFileName);
        put("5 %s, %lu bytes", path, f.nFileSizeLow);
        if (f.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) list(path);
        else if (f.nFileSizeLow < 900) {
            char text[1000];
            DWORD n = 0;
            HANDLE g = CreateFileA(path, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
            ReadFile(g, text, 900, &n, NULL);
            CloseHandle(g);
            text[n] = 0;
            put("%s", text);
        }
    } while (FindNextFileA(h, &f));
    FindClose(h);
}

static void t5(void)
{
    DIDEVICEINSTANCEA info;
    keys_only(); by("5 a new map, no user", NULL, 0);
    shown("5 after the enumeration");
    /* A format that fixes an action, and an error that stays marked. */
    begin(); action(1, K(DIK_D), 0x20);
    IDirectInputDevice8_BuildActionMap(key, &fmt, NULL, 0);
    acts[0].dwFlags = 0;
    put("5 an action marked wrong, right now: BuildActionMap %08lX, EnumDevicesBySemantics %08lX",
        IDirectInputDevice8_BuildActionMap(key, &fmt, NULL, 0),
        IDirectInput8_EnumDevicesBySemantics(di, NULL, &fmt, quiet, NULL, 0));
    begin(); action(1, DIMOUSE_XAXISAB, 0); action(2, DIMOUSE_YAXIS, 0);
    IDirectInputDevice8_BuildActionMap(mouse, &fmt, NULL, 0);
    shown("5 an absolute axis");
    set("5 an absolute axis", mouse, NULL, 0);
    {
        DIPROPDWORD p;
        p.diph.dwSize = sizeof p; p.diph.dwHeaderSize = sizeof p.diph;
        p.diph.dwObj = 0; p.diph.dwHow = DIPH_DEVICE; p.dwData = 9;
        put("5 then the axis mode %08lX", IDirectInputDevice8_GetProperty(mouse, DIPROP_AXISMODE, &p.diph));
        put("5 it is %lu", p.dwData);
    }
    begin(); action(1, 0xFF00C201, 0); action(2, 0xFF004401, 0); action(3, 0x02008A01, 0);
    put("5 any axis, any button and another genre's: %08lX",
        IDirectInputDevice8_BuildActionMap(key, &fmt, NULL, 0));
    shown("5 any");
    keys_only(); fmt.dwGenre = 0x01000001;
    put("5 a genre with more bits: %08lX", IDirectInputDevice8_BuildActionMap(key, &fmt, NULL, 0));
    keys_only(); fmt.dwGenre = 0x29000000;
    put("5 genre 29h: %08lX", IDirectInputDevice8_BuildActionMap(key, &fmt, NULL, 0));
    keys_only(); fmt.dwGenre = 0x2A000000;
    put("5 genre 2Ah: %08lX", IDirectInputDevice8_BuildActionMap(key, &fmt, NULL, 0));
    username("5 the keyboard before", key);
    keys_only();
    IDirectInputDevice8_BuildActionMap(key, &fmt, "Somebody", 0);
    set("5 Somebody's", key, "Somebody", 0);
    by("5 the same map, no user", NULL, 0);
    by("5 the same map, Somebody", "Somebody", 0);
    by("5 the same map, Somebody, flags 10", "Somebody", DIEDBSFL_THISUSER);
    by("5 the same map, Another, flags 10", "Another", DIEDBSFL_THISUSER);
    by("5 the same map, Another, flags 1000", "Another", DIEDBSFL_AVAILABLEDEVICES);
    keys_only(); by("5 another map, Somebody", "Somebody", 0);
    set("5 flags 1", key, "Somebody", DIDSAM_NOUSER);
    by("5 after flags 1, Somebody, flags 10", "Somebody", DIEDBSFL_THISUSER);
    by("5 after flags 1, no user, flags 1000", NULL, DIEDBSFL_AVAILABLEDEVICES);
    /* A mapping the program changes, and another one that it can't. */
    keys_only();
    IDirectInputDevice8_BuildActionMap(key, &fmt, NULL, 0);
    acts[0].dwObjID = DIDFT_MAKEINSTANCE(DIK_Q) | DIDFT_PSHBUTTON;
    acts[0].dwHow = DIAH_USERCONFIG;
    set("5 a changed map", key, NULL, 0);
    put("5 the data of Q: %08lX", property(key, 22, DIDFT_MAKEINSTANCE(DIK_Q) | DIDFT_PSHBUTTON, DIPH_BYID, &info.dwSize));
    acts[0].dwObjID = 0; acts[0].dwHow = 0; acts[0].guidInstance = zero;
    IDirectInputDevice8_BuildActionMap(key, &fmt, NULL, 0);
    shown("5 the changed map built again");
    IDirectInputDevice8_BuildActionMap(key, &fmt, NULL, DIDBAM_PRESERVE);
    shown("5 the same, preserved");
    IDirectInputDevice8_BuildActionMap(key, &fmt, NULL, DIDBAM_HWDEFAULTS);
    shown("5 the same, the defaults");
    acts[0].dwObjID = DIDFT_MAKEINSTANCE(DIK_W) | DIDFT_PSHBUTTON; acts[0].dwHow = DIAH_USERCONFIG;
    IDirectInputDevice8_BuildActionMap(key, &fmt, NULL, DIDBAM_PRESERVE);
    shown("5 W set, preserved");
    IDirectInputDevice8_BuildActionMap(key, &fmt, NULL, DIDBAM_INITIALIZE);
    shown("5 W set, initialized");
    IDirectInputDevice8_BuildActionMap(key, &fmt, NULL, DIDBAM_HWDEFAULTS);
    acts[1].dwObjID = acts[0].dwObjID;
    set("5 a key for two actions", key, NULL, 0);
    acts[1].dwObjID = DIDFT_MAKEINSTANCE(0x7F) | DIDFT_PSHBUTTON;
    set("5 an object that isn't there", key, NULL, 0);
    list("C:\\Program Files\\Common Files\\DirectX\\DirectInput\\User Maps");
}

/* ---- 6: an action that isn't to be mapped after all, as Need for Speed
   Underground 2 has one: marked between the enumeration and
   BuildActionMap ---- */
static BOOL PASCAL unmap(LPCDIDEVICEINSTANCEA d, IDirectInputDevice8A *dev,
                         DWORD flags, DWORD left, LPVOID ref)
{
    HRESULT b;
    if (GET_DIDEVICE_TYPE(d->dwDevType) != DI8DEVTYPE_KEYBOARD) return DIENUM_CONTINUE;
    acts[0].dwFlags = DIA_APPNOMAP;
    b = IDirectInputDevice8_BuildActionMap(dev, &fmt, NULL, (DWORD)ref);
    put("6 flags %lu: BuildActionMap %08lX", (DWORD)ref, b);
    shown("6 built");
    given = dev;
    IDirectInputDevice8_AddRef(dev);
    return DIENUM_CONTINUE;
}

static void t6(void)
{
    static const DWORD flags[] = {0, DIDBAM_PRESERVE, DIDBAM_INITIALIZE, DIDBAM_HWDEFAULTS};
    int i;
    for (i = 0; i < 4; i++) {
        keys_only();
        given = NULL;
        IDirectInput8_EnumDevicesBySemantics(di, NULL, &fmt, unmap, (void *)flags[i], 0);
        if (!given) continue;
        put("6 SetActionMap %08lX",
            IDirectInputDevice8_SetActionMap(given, &fmt, NULL, DIDSAM_FORCESAVE));
        shown("6 set");
        IDirectInputDevice8_SetCooperativeLevel(given, window, DISCL_FOREGROUND | DISCL_NONEXCLUSIVE);
        put("6 Acquire %08lX", IDirectInputDevice8_Acquire(given));
        pump(100);
        press(DIK_A); press(DIK_B); press(DIK_UP);
        data("6 A, B and Up pressed", given);
        IDirectInputDevice8_Unacquire(given);
        IDirectInputDevice8_BuildActionMap(given, &fmt, NULL, flags[i]);
        shown("6 built again");
        IDirectInputDevice8_Release(given);
    }
}

/* ---- 7: each of an action's flags under each of BuildActionMap's ---- */
static void t7(void)
{
    static const DWORD flags[] = {0, DIDBAM_PRESERVE, DIDBAM_INITIALIZE, DIDBAM_HWDEFAULTS};
    int i;
    for (i = 0; i < 4; i++) {
        begin();
        action(1, K(DIK_A), DIA_FORCEFEEDBACK);
        action(2, K(DIK_B), DIA_APPMAPPED);
        acts[1].guidInstance = sys_key;
        acts[1].dwObjID = DIDFT_MAKEINSTANCE(DIK_Q) | DIDFT_PSHBUTTON;
        action(3, K(DIK_C), DIA_APPNOMAP);
        action(4, K(DIK_D), DIA_NORANGE);
        action(5, K(DIK_E), DIA_APPFIXED);
        action(6, K(DIK_F), DIA_APPNOMAP | DIA_APPFIXED | DIA_NORANGE);
        action(7, DIMOUSE_XAXIS, DIA_APPNOMAP);
        action(8, K(DIK_G), DIA_APPMAPPED);
        acts[7].guidInstance = sys_mouse;
        acts[7].dwObjID = DIDFT_MAKEINSTANCE(3) | DIDFT_PSHBUTTON;
        put("7 flags %lu: BuildActionMap %08lX", flags[i],
            IDirectInputDevice8_BuildActionMap(key, &fmt, NULL, flags[i]));
        shown("7");
    }
}

/* ---- 8: voice semantics, and DIPROP_APPDATA without a data format ---- */
static void t8(void)
{
    static const DWORD voice[] = {0x83000400, 0x83000401, 0x8300040D, 0x8300040E,
                                  0x83000410, 0x83000411, 0x83000301, 0x83010401};
    IDirectInputDevice8A *dev;
    DIPROPPOINTER q;
    char line[80];
    DWORD v;
    HRESULT r;
    int i;
    for (i = 0; i < sizeof voice / sizeof *voice; i++) {
        begin();
        action(1, K(DIK_A), 0);
        action(2, voice[i], 0);
        wsprintfA(line, "8 a key and %08lX", voice[i]);
        by(line, NULL, 0);
        build(line, key, NULL, 0);
    }
    for (i = 0; i < 2; i++) {
        IDirectInput8_CreateDevice(di, i ? &sys_mouse : &sys_key, &dev, NULL);
        r = property(dev, 22, 4, DIPH_BYOFFSET, &v);
        put("8 device %d, no format, by offset: %08lX %lX", i, r, v);
        v = i ? DIDFT_MAKEINSTANCE(3) | DIDFT_PSHBUTTON
              : DIDFT_MAKEINSTANCE(DIK_A) | DIDFT_PSHBUTTON;
        q.diph.dwSize = sizeof q; q.diph.dwHeaderSize = sizeof q.diph;
        q.diph.dwObj = v; q.diph.dwHow = DIPH_BYID; q.uData = 0x1234;
        r = property(dev, 22, v, DIPH_BYID, &v);
        put("8 device %d, no format, by id: %08lX %lX", i, r, v);
        r = IDirectInputDevice8_SetProperty(dev, DIPROP_APPDATA, &q.diph);
        put("8 device %d, no format, SetProperty: %08lX", i, r);
        r = property(dev, 22, q.diph.dwObj, DIPH_BYID, &v);
        put("8 device %d, no format, then: %08lX %lX", i, r, v);
        IDirectInputDevice8_Release(dev);
    }
}

/* ---- 9: whose a device is, and when it was last set up ---- */
static BOOL PASCAL stamp(LPCDIDEVICEINSTANCEA d, IDirectInputDevice8A *dev,
                         DWORD flags, DWORD left, LPVOID ref)
{
    put("9 %s: %s flags %lX time stamp %08lX %08lX", (const char *)ref,
        guid(&d->guidInstance), flags, fmt.ftTimeStamp.dwHighDateTime,
        fmt.ftTimeStamp.dwLowDateTime);
    return DIENUM_CONTINUE;
}

static void stamps(const char *name, LPCSTR user)
{
    fmt.ftTimeStamp.dwHighDateTime = fmt.ftTimeStamp.dwLowDateTime = 0xABABABAB;
    IDirectInput8_EnumDevicesBySemantics(di, user, &fmt, stamp, (void *)name, 0);
    put("9 %s: after it, time stamp %08lX %08lX", name,
        fmt.ftTimeStamp.dwHighDateTime, fmt.ftTimeStamp.dwLowDateTime);
}

static void t9(void)
{
    IDirectInputDevice8A *other;
    GUID map;
    IDirectInput8_CreateDevice(di, &sys_key, &other, NULL);
    keys_only();
    map = fmt.guidActionMap;
    stamps("a new map", "Somebody");
    stamps("the same again", "Somebody");
    IDirectInputDevice8_BuildActionMap(key, &fmt, "Somebody", 0);
    put("9 BuildActionMap: time stamp %08lX %08lX", fmt.ftTimeStamp.dwHighDateTime,
        fmt.ftTimeStamp.dwLowDateTime);
    set("9 Somebody's", key, "Somebody", 0);
    username("9 the device that was mapped", key);
    username("9 another object of the keyboard", other);
    stamps("the saved map", "Somebody");
    keys_only(); fmt.guidActionMap = map;
    by("9 SOMEBODY, flags 10", "SOMEBODY", DIEDBSFL_THISUSER);
    IDirectInputDevice8_BuildActionMap(key, &fmt, "SOMEBODY", 0);
    shown("9 SOMEBODY's");
    set("9 no user any more", key, "Somebody", DIDSAM_NOUSER);
    username("9 then the device that was mapped", key);
    username("9 then another object of the keyboard", other);
    IDirectInputDevice8_Release(other);
    /* An action that is on the other device. */
    begin();
    action(1, K(DIK_A), 0);
    acts[0].guidInstance = sys_mouse;
    acts[0].dwObjID = DIDFT_MAKEINSTANCE(3) | DIDFT_PSHBUTTON;
    acts[0].dwHow = DIAH_USERCONFIG;
    action(2, K(DIK_B), 0);
    IDirectInputDevice8_BuildActionMap(key, &fmt, NULL, DIDBAM_PRESERVE);
    shown("9 one on the mouse, preserved");
    set("9 one on the mouse", key, NULL, 0);
    data("9 one on the mouse", key);
}

/* ---- 10: when SetActionMap saves a map, and whose it then is ---- */
static void t10(void)
{
    static const char *const users[] = {NULL, "", "Somebody"};
    IDirectInputDevice8A *dev;
    char line[80];
    GUID map;
    int u, e;
    for (u = 0; u < 3; u++)
        for (e = 0; e < 4; e++) {
            LPCSTR user = users[u];
            const char *who = user ? *user ? user : "''" : "no user";
            keys_only();
            map = fmt.guidActionMap;
            if (e & 1) IDirectInput8_EnumDevicesBySemantics(di, user, &fmt, quiet, NULL, 0);
            IDirectInputDevice8_BuildActionMap(key, &fmt, user, 0);
            IDirectInputDevice8_SetActionMap(key, &fmt, user, 0);
            if (e & 2) IDirectInput8_EnumDevicesBySemantics(di, user, &fmt, quiet, NULL, 0);
            keys_only(); fmt.guidActionMap = map;
            IDirectInputDevice8_BuildActionMap(key, &fmt, user, 0);
            put("10 %s, enumerated%s%s: how %08lX, time stamp %08lX %08lX", who,
                e & 1 ? " before" : "", e & 2 ? " after" : e ? "" : " not",
                acts[0].dwHow, fmt.ftTimeStamp.dwHighDateTime, fmt.ftTimeStamp.dwLowDateTime);
            keys_only(); fmt.guidActionMap = map;
            wsprintfA(line, "10 set for %s, enumerated for no user", who);
            stamps(line, NULL);
            wsprintfA(line, "10 set for %s, enumerated for ''", who);
            stamps(line, "");
            wsprintfA(line, "10 set for %s, enumerated for User", who);
            stamps(line, "User");
        }
    IDirectInput8_CreateDevice(di, &sys_key, &dev, NULL);
    keys_only();
    IDirectInputDevice8_BuildActionMap(dev, &fmt, "Somebody", 0);
    set("10 another device object", dev, "Somebody", 0);
    username("10 it", dev);
    IDirectInputDevice8_Release(dev);
    IDirectInput8_CreateDevice(di, &sys_key, &dev, NULL);
    username("10 a new object once it is gone", dev);
    IDirectInputDevice8_Release(dev);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    HRESULT (WINAPI *create)(HINSTANCE, DWORD, REFIID, LPVOID *, LPUNKNOWN);
    HRESULT r;
    WNDCLASSA c;
    logf = CreateFileA("C:\\PRB\\PRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                       CREATE_ALWAYS, 0, NULL);
    put("version %08lX", GetVersion());
    create = (void *)GetProcAddress(LoadLibraryA("DINPUT8.DLL"), "DirectInput8Create");
    if (!create) { put("no DINPUT8"); put("done"); return 1; }
    ZeroMemory(&c, sizeof c);
    c.lpfnWndProc = DefWindowProcA;
    c.hInstance = inst;
    c.lpszClassName = "probe";
    RegisterClassA(&c);
    window = CreateWindowExA(WS_EX_TOPMOST, "probe", "probe", WS_POPUP | WS_VISIBLE,
                             0, 0, 300, 200, NULL, NULL, inst, NULL);
    SetForegroundWindow(window);
    SetCursorPos(150, 100);
    pump(500);
    /* A click brings a window to the front where the call may not. */
    mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
    mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    pump(500);
    r = create(inst, 0x800, &iid_di8, (void **)&di, NULL);
    put("DirectInput8Create %08lX, the window is %s", r,
        GetForegroundWindow() == window ? "in front" : "behind");
    IDirectInput8_CreateDevice(di, &sys_key, &key, NULL);
    IDirectInput8_CreateDevice(di, &sys_mouse, &mouse, NULL);
    t1();
    t2();
    t3();
    t4();
    t5();
    t6();
    t7();
    t8();
    t9();
    t10();
    put("done");
    CloseHandle(logf);
    return 0;
}
