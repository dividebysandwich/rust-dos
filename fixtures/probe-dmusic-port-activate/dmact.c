/* DMACT.EXE: what a DirectMusic port's Activate, PlayBuffer and
   SetDirectSound answer on Windows 98 SE as the port's state changes,
   and what CreatePort answers when it changes the parameters asked
   for. The port gets the program's own DirectSound, so that it can be
   activated. Writes C:\DMACT\DMACT.TXT. Built without the C library
   (build.sh). */
#include <windows.h>

static const GUID CLSID_DirectMusic = {
    0x636b9f10, 0x0c7d, 0x11d1, {0x95, 0xb2, 0x00, 0x20, 0xaf, 0xdc, 0x74, 0x21}};
static const GUID IID_IDirectMusic = {
    0x6536115a, 0x7b2d, 0x11d2, {0xba, 0x18, 0x00, 0x00, 0xf8, 0x75, 0xac, 0x12}};
static const GUID GUID_NULL_ = {0};

typedef HRESULT(WINAPI *ds_create_fn)(const GUID *, void **, void *);
typedef ULONG(WINAPI *rel_fn)(void *);
typedef HRESULT(WINAPI *coop_fn)(void *, HWND, DWORD);
typedef HRESULT(WINAPI *create_port_fn)(void *, const GUID *, void *, void **, void *);
typedef HRESULT(WINAPI *create_buffer_fn)(void *, void *, void **, void *);
typedef HRESULT(WINAPI *set_ds_fn)(void *, void *, HWND);
typedef HRESULT(WINAPI *activate_fn)(void *, BOOL);
typedef HRESULT(WINAPI *play_fn)(void *, void *);
typedef HRESULT(WINAPI *port_ds_fn)(void *, void *, void *);
typedef HRESULT(WINAPI *pack_fn)(void *, LONGLONG, DWORD, DWORD);

#define VT(o, i) ((*(void ***)(o))[i])
/* IDirectMusic's methods. */
#define DM_CREATE_BUFFER 4
#define DM_CREATE_PORT 5
#define DM_ACTIVATE 9
#define DM_SET_DIRECT_SOUND 11
/* IDirectMusicPort's. */
#define PORT_PLAY_BUFFER 3
#define PORT_ACTIVATE 15
#define PORT_SET_DIRECT_SOUND 18
/* IDirectMusicBuffer's PackStructured. */
#define BUF_PACK_STRUCTURED 5

static HANDLE log;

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
}

static void zero(void *p, int n)
{
    volatile char *c = p;
    while (n--)
        *c++ = 0;
}

static void *dm, *port, *buf;

static void activate(const char *what, BOOL on)
{
    HRESULT hr = ((activate_fn)VT(port, PORT_ACTIVATE))(port, on);
    put("%s: port Activate(%s) %08X\r\n", what, on ? "TRUE" : "FALSE", (UINT)hr);
}

static void music_activate(BOOL on)
{
    HRESULT hr = ((activate_fn)VT(dm, DM_ACTIVATE))(dm, on);
    put("IDirectMusic Activate(%s) %08X\r\n", on ? "TRUE" : "FALSE", (UINT)hr);
}

static void play(const char *what)
{
    HRESULT hr;
    /* A note on of channel 1 in channel group 1, at time 0. */
    hr = ((pack_fn)VT(buf, BUF_PACK_STRUCTURED))(buf, 0, 1, 0x00403C90);
    put("%s: PackStructured %08X, ", what, (UINT)hr);
    hr = ((play_fn)VT(port, PORT_PLAY_BUFFER))(port, buf);
    put("PlayBuffer %08X\r\n", (UINT)hr);
}

static void port_ds(const char *what)
{
    HRESULT hr = ((port_ds_fn)VT(port, PORT_SET_DIRECT_SOUND))(port, 0, 0);
    put("%s: port SetDirectSound(NULL, NULL) %08X\r\n", what, (UINT)hr);
}

static void params_of(DWORD *params, DWORD valid, DWORD groups)
{
    /* DMUS_PORTPARAMS: size, valid, voices, channel groups, audio
       channels, sample rate, effects, share. */
    zero(params, 9 * 4);
    params[0] = 0x20;
    params[1] = valid;
    params[2] = 32;
    params[3] = groups;
    params[4] = 2;
    params[5] = 22050;
}

void start(void)
{
    void *ds = 0, *other = 0;
    HMODULE dsound;
    ds_create_fn ds_create;
    HRESULT hr;
    DWORD params[9];
    DWORD desc[7];
    CreateDirectoryA("C:\\DMACT", 0);
    log = CreateFileA("C:\\DMACT\\DMACT.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS,
                      0, 0);
    put("version %08X\r\n", GetVersion());
    hr = CoInitialize(0);
    put("CoInitialize %08X\r\n", (UINT)hr);
    dsound = LoadLibraryA("DSOUND.DLL");
    ds_create = dsound ? (ds_create_fn)GetProcAddress(dsound, "DirectSoundCreate") : 0;
    hr = ds_create ? ds_create(0, &ds, 0) : E_FAIL;
    put("DirectSoundCreate %08X\r\n", (UINT)hr);
    if (ds) {
        /* DSSCL_PRIORITY. */
        hr = ((coop_fn)VT(ds, 6))(ds, GetDesktopWindow(), 2);
        put("SetCooperativeLevel(PRIORITY) %08X\r\n", (UINT)hr);
    }
    hr = CoCreateInstance(&CLSID_DirectMusic, 0, CLSCTX_INPROC_SERVER, &IID_IDirectMusic, &dm);
    put("CoCreateInstance(DirectMusic) %08X\r\n", (UINT)hr);
    if (!dm)
        goto end;
    hr = ((set_ds_fn)VT(dm, DM_SET_DIRECT_SOUND))(dm, ds, 0);
    put("SetDirectSound(the program's, NULL) %08X\r\n", (UINT)hr);

    put("-- CreatePort with 1000 channel groups asked for\r\n");
    /* DMUS_PORTPARAMS_CHANNELGROUPS (2). */
    params_of(params, 2, 1000);
    hr = ((create_port_fn)VT(dm, DM_CREATE_PORT))(dm, &GUID_NULL_, params, &other, 0);
    put("CreatePort %08X, channel groups now %d\r\n", (UINT)hr, (int)params[3]);
    if (other)
        ((rel_fn)VT(other, 2))(other);

    put("-- a port as a game makes it\r\n");
    /* Voices, channel groups, audio channels, sample rate (0xF). */
    params_of(params, 0xF, 1);
    hr = ((create_port_fn)VT(dm, DM_CREATE_PORT))(dm, &GUID_NULL_, params, &port, 0);
    put("CreatePort %08X\r\n", (UINT)hr);
    if (!port)
        goto end;
    /* DMUS_BUFFERDESC: size, flags, format (GUID_NULL), size. */
    zero(desc, sizeof desc);
    desc[0] = sizeof desc;
    desc[6] = 256;
    hr = ((create_buffer_fn)VT(dm, DM_CREATE_BUFFER))(dm, desc, &buf, 0);
    put("CreateMusicBuffer %08X\r\n", (UINT)hr);
    if (!buf)
        goto end;
    play("new port");
    port_ds("new port");
    activate("new port", FALSE);
    activate("new port", TRUE);
    activate("active", TRUE);
    play("active");
    port_ds("active");
    activate("active", FALSE);
    activate("inactive", FALSE);
    play("inactive");

    put("-- IDirectMusic's Activate\r\n");
    music_activate(TRUE);
    activate("after IDirectMusic Activate(TRUE)", TRUE);
    music_activate(FALSE);
    activate("after IDirectMusic Activate(FALSE)", FALSE);
    music_activate(FALSE);
    activate("after another IDirectMusic Activate(FALSE)", TRUE);
    activate("then", FALSE);
end:
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
