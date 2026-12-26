/* DMPRB.EXE: what the default DirectMusic port of Windows 98 SE with
   DirectX 7 gives for IKsControl, and what its KsProperty does with the
   property sets No One Lives Forever sets on it (#3716): the synthesizer's
   effects and its Waves reverb. Writes C:\DMPRB\DMPRB.TXT. Built without
   the C library (build.sh). */
#include <windows.h>

typedef struct {
    GUID Set;
    ULONG Id;
    ULONG Flags;
} KSPROP;

#define KSPROPERTY_TYPE_GET 0x00000001
#define KSPROPERTY_TYPE_SET 0x00000002
#define KSPROPERTY_TYPE_BASICSUPPORT 0x00000200

static const GUID CLSID_DirectMusic = {
    0x636b9f10, 0x0c7d, 0x11d1, {0x95, 0xb2, 0x00, 0x20, 0xaf, 0xdc, 0x74, 0x21}};
static const GUID IID_IDirectMusic = {
    0x6536115a, 0x7b2d, 0x11d2, {0xba, 0x18, 0x00, 0x00, 0xf8, 0x75, 0xac, 0x12}};
static const GUID IID_IDirectMusicPort = {
    0x08f2d8c9, 0x37c2, 0x11d2, {0xb9, 0xf9, 0x00, 0x00, 0xf8, 0x75, 0xac, 0x12}};
static const GUID IID_IKsControl = {
    0x28f54685, 0x06fd, 0x11d2, {0xb2, 0x7a, 0x00, 0xa0, 0xc9, 0x22, 0x31, 0x96}};
static const GUID GUID_NULL_ = {0};
static const GUID GUID_DMUS_PROP_Effects = {
    0xcda8d611, 0x684a, 0x11d2, {0x87, 0x1e, 0x00, 0x60, 0x08, 0x93, 0xb1, 0xbd}};
static const GUID GUID_DMUS_PROP_WavesReverb = {
    0x04cb5622, 0x32e5, 0x11d2, {0xaf, 0xa6, 0x00, 0xaa, 0x00, 0x24, 0xd8, 0xb6}};
static const GUID GUID_DMUS_PROP_Volume = {
    0xfedfae25, 0xe46e, 0x11d1, {0xaa, 0xce, 0x00, 0x00, 0xf8, 0x75, 0xac, 0x12}};
static const GUID GUID_DMUS_PROP_GM_Hardware = {
    0x178f2f24, 0xc364, 0x11d1, {0xa7, 0x60, 0x00, 0x00, 0xf8, 0x75, 0xac, 0x12}};
static const GUID GUID_DMUS_PROP_DLS1 = {
    0x178f2f27, 0xc364, 0x11d1, {0xa7, 0x60, 0x00, 0x00, 0xf8, 0x75, 0xac, 0x12}};
static const GUID GUID_DMUS_PROP_MemorySize = {
    0x178f2f28, 0xc364, 0x11d1, {0xa7, 0x60, 0x00, 0x00, 0xf8, 0x75, 0xac, 0x12}};
/* A set no one has: the probe's own GUID. */
/* The port's other property sets in dmusicc.h. */
static const GUID more_sets[] = {
    {0x6496aba2, 0x61b0, 0x11d2, {0xaf, 0xa6, 0x00, 0xaa, 0x00, 0x24, 0xd8, 0xb6}},
    {0x178f2f25, 0xc364, 0x11d1, {0xa7, 0x60, 0x00, 0x00, 0xf8, 0x75, 0xac, 0x12}},
    {0x6496aba1, 0x61b0, 0x11d2, {0xaf, 0xa6, 0x00, 0xaa, 0x00, 0x24, 0xd8, 0xb6}},
    {0x178f2f26, 0xc364, 0x11d1, {0xa7, 0x60, 0x00, 0x00, 0xf8, 0x75, 0xac, 0x12}},
    {0xf14599e5, 0x4689, 0x11d2, {0xaf, 0xa6, 0x00, 0xaa, 0x00, 0x24, 0xd8, 0xb6}},
    {0x865fd372, 0x9f67, 0x11d2, {0x87, 0x2a, 0x00, 0x60, 0x08, 0x93, 0xb1, 0xbd}},
    {0xcfa7cdc2, 0x00a1, 0x11d2, {0xaa, 0xd5, 0x00, 0x00, 0xf8, 0x75, 0xac, 0x12}},
    {0x2a91f713, 0xa4bf, 0x11d2, {0xbb, 0xdf, 0x00, 0x60, 0x08, 0x33, 0xdb, 0xd8}},
    {0x268a0fa0, 0x60f2, 0x11d2, {0xaf, 0xa6, 0x00, 0xaa, 0x00, 0x24, 0xd8, 0xb6}},
    {0x268a0fa1, 0x60f2, 0x11d2, {0xaf, 0xa6, 0x00, 0xaa, 0x00, 0x24, 0xd8, 0xb6}},
    {0x0aa97844, 0xc877, 0x11d1, {0x87, 0x0c, 0x00, 0x60, 0x08, 0x93, 0xb1, 0xbd}},
    {0x0aa97845, 0xc877, 0x11d1, {0x87, 0x0c, 0x00, 0x60, 0x08, 0x93, 0xb1, 0xbd}},
};
static const char *more_names[] = {
    "gs_capable", "gs_hardware", "xg_capable", "xg_hardware", "dls2",
    "instrument2", "legacycaps", "playbackrate", "writelatency",
    "writeperiod", "sink_dsound", "sink_wave",
};

static const GUID GUID_unknown = {
    0x12345678, 0x1234, 0x1234, {0x12, 0x34, 0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc}};

typedef HRESULT(WINAPI *qi_fn)(void *, const GUID *, void **);
typedef ULONG(WINAPI *rel_fn)(void *);
typedef HRESULT(WINAPI *create_port_fn)(void *, const GUID *, void *, void **, void *);
typedef HRESULT(WINAPI *set_ds_fn)(void *, void *, HWND);
typedef HRESULT(WINAPI *activate_fn)(void *, BOOL);
typedef HRESULT(WINAPI *get_caps_fn)(void *, void *);
typedef HRESULT(WINAPI *ks_property_fn)(void *, KSPROP *, ULONG, void *, ULONG, ULONG *);
typedef HRESULT(WINAPI *ks_method_fn)(void *, KSPROP *, ULONG, void *, ULONG, ULONG *);

#define VT(o, i) ((*(void ***)(o))[i])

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

static void *ks;

/* KsProperty with `flags` on `set`, id `id`, a buffer of `size` bytes
   holding `in` (or 0xEE bytes), and logs the result, the count of bytes
   returned and the buffer's first 16 bytes. */
static void prop(const char *name, const GUID *set, ULONG id, ULONG flags, const void *in,
                 ULONG size)
{
    KSPROP p;
    unsigned char buf[16];
    ULONG got = 0xEEEEEEEE;
    HRESULT hr;
    int i;
    p.Set = *set;
    p.Id = id;
    p.Flags = flags;
    for (i = 0; i < 16; i++)
        buf[i] = i < (int)size && in ? ((const unsigned char *)in)[i] : 0xEE;
    hr = ((ks_property_fn)VT(ks, 3))(ks, &p, sizeof p, buf, size, &got);
    put("%s id %d flags %X size %d: %08X, returned %08X, data", name, (int)id, (UINT)flags,
        (int)size, (UINT)hr, (UINT)got);
    for (i = 0; i < 16; i++)
        put(" %02X", buf[i]);
    put("\r\n");
}

void start(void)
{
    void *dm = 0, *port = 0, *port2 = 0, *ks2 = 0;
    HRESULT hr;
    DWORD params[9];
    DWORD caps[0x134 / 4];
    DWORD one = 1, none = 0;
    /* DMUS_WAVES_REVERB_PARAMS: in gain, mix, time, high frequency
       ratio, as floats: -3.0, -5.0, 2000.0, 0.01. */
    DWORD reverb[4] = {0xC0400000, 0xC0A00000, 0x44FA0000, 0x3C23D70A};
    int i;

    CreateDirectoryA("C:\\DMPRB", 0);
    log = CreateFileA("C:\\DMPRB\\DMPRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS,
                      0, 0);
    put("version %08X\r\n", GetVersion());
    hr = CoInitialize(0);
    put("CoInitialize %08X\r\n", (UINT)hr);
    hr = CoCreateInstance(&CLSID_DirectMusic, 0, CLSCTX_INPROC_SERVER, &IID_IDirectMusic, &dm);
    put("CoCreateInstance(DirectMusic) %08X\r\n", (UINT)hr);
    if (!dm)
        goto end;
    hr = ((set_ds_fn)VT(dm, 11))(dm, 0, 0);
    put("SetDirectSound(NULL, NULL) %08X\r\n", (UINT)hr);
    /* As the game: the default port, with voices, channel groups, audio
       channels and sample rate given. */
    zero(params, sizeof params);
    params[0] = 0x24;
    params[1] = 0xF;
    params[2] = 32;
    params[3] = 1;
    params[4] = 2;
    params[5] = 22050;
    hr = ((create_port_fn)VT(dm, 5))(dm, &GUID_NULL_, params, &port, 0);
    put("CreatePort(GUID_NULL) %08X\r\n", (UINT)hr);
    if (!port)
        goto end;
    zero(caps, sizeof caps);
    caps[0] = 0x134;
    hr = ((get_caps_fn)VT(port, 11))(port, caps);
    put("GetCaps %08X: flags %08X class %d type %d effects %08X\r\n", (UINT)hr, (UINT)caps[1],
        (int)caps[6], (int)caps[7], (UINT)caps[12]);
    hr = ((activate_fn)VT(port, 15))(port, TRUE);
    put("Activate(TRUE) %08X\r\n", (UINT)hr);

    hr = ((qi_fn)VT(port, 0))(port, &IID_IKsControl, &ks);
    put("QueryInterface(IKsControl) %08X, %s\r\n", (UINT)hr, ks ? "an interface" : "null");
    if (!ks)
        goto end;
    hr = ((qi_fn)VT(port, 0))(port, &IID_IKsControl, &ks2);
    put("again %08X, %s\r\n", (UINT)hr, ks2 == ks ? "the same pointer" : "another pointer");
    if (ks2)
        ((rel_fn)VT(ks2, 2))(ks2);
    hr = ((qi_fn)VT(ks, 0))(ks, &IID_IDirectMusicPort, &port2);
    put("IKsControl's QueryInterface(IDirectMusicPort) %08X, %s\r\n", (UINT)hr,
        port2 == port ? "the port" : port2 ? "another pointer" : "null");
    if (port2)
        ((rel_fn)VT(port2, 2))(port2);

    put("-- effects\r\n");
    prop("effects", &GUID_DMUS_PROP_Effects, 0, KSPROPERTY_TYPE_BASICSUPPORT, 0, 4);
    prop("effects", &GUID_DMUS_PROP_Effects, 0, KSPROPERTY_TYPE_GET, 0, 4);
    prop("effects", &GUID_DMUS_PROP_Effects, 0, KSPROPERTY_TYPE_SET, &one, 4);
    prop("effects", &GUID_DMUS_PROP_Effects, 0, KSPROPERTY_TYPE_GET, 0, 4);
    prop("effects", &GUID_DMUS_PROP_Effects, 0, KSPROPERTY_TYPE_SET, &none, 4);
    prop("effects", &GUID_DMUS_PROP_Effects, 0, KSPROPERTY_TYPE_GET, 0, 4);
    prop("effects", &GUID_DMUS_PROP_Effects, 0, KSPROPERTY_TYPE_SET, &one, 2);
    prop("effects", &GUID_DMUS_PROP_Effects, 0, KSPROPERTY_TYPE_GET, 0, 2);
    prop("effects", &GUID_DMUS_PROP_Effects, 0, KSPROPERTY_TYPE_SET, &one, 8);
    prop("effects", &GUID_DMUS_PROP_Effects, 0, KSPROPERTY_TYPE_GET, 0, 8);
    prop("effects", &GUID_DMUS_PROP_Effects, 1, KSPROPERTY_TYPE_GET, 0, 4);
    prop("effects", &GUID_DMUS_PROP_Effects, 0, 0, 0, 4);

    put("-- waves reverb\r\n");
    prop("reverb", &GUID_DMUS_PROP_WavesReverb, 0, KSPROPERTY_TYPE_BASICSUPPORT, 0, 4);
    prop("reverb", &GUID_DMUS_PROP_WavesReverb, 0, KSPROPERTY_TYPE_GET, 0, 16);
    prop("reverb", &GUID_DMUS_PROP_WavesReverb, 0, KSPROPERTY_TYPE_SET, reverb, 16);
    prop("reverb", &GUID_DMUS_PROP_WavesReverb, 0, KSPROPERTY_TYPE_GET, 0, 16);
    prop("reverb", &GUID_DMUS_PROP_WavesReverb, 0, KSPROPERTY_TYPE_SET, reverb, 8);
    prop("reverb", &GUID_DMUS_PROP_WavesReverb, 0, KSPROPERTY_TYPE_GET, 0, 8);
    prop("reverb", &GUID_DMUS_PROP_WavesReverb, 1, KSPROPERTY_TYPE_GET, 0, 16);

    put("-- others\r\n");
    prop("volume", &GUID_DMUS_PROP_Volume, 0, KSPROPERTY_TYPE_BASICSUPPORT, 0, 4);
    prop("volume", &GUID_DMUS_PROP_Volume, 0, KSPROPERTY_TYPE_GET, 0, 4);
    prop("gm", &GUID_DMUS_PROP_GM_Hardware, 0, KSPROPERTY_TYPE_GET, 0, 4);
    prop("dls1", &GUID_DMUS_PROP_DLS1, 0, KSPROPERTY_TYPE_GET, 0, 4);
    prop("memory", &GUID_DMUS_PROP_MemorySize, 0, KSPROPERTY_TYPE_GET, 0, 4);
    prop("volume", &GUID_DMUS_PROP_Volume, 0, KSPROPERTY_TYPE_SET, &none, 2);
    prop("gm", &GUID_DMUS_PROP_GM_Hardware, 0, KSPROPERTY_TYPE_BASICSUPPORT, 0, 4);
    prop("gm", &GUID_DMUS_PROP_GM_Hardware, 0, KSPROPERTY_TYPE_GET, 0, 2);
    prop("gm", &GUID_DMUS_PROP_GM_Hardware, 0, KSPROPERTY_TYPE_GET, 0, 8);
    prop("gm", &GUID_DMUS_PROP_GM_Hardware, 0, KSPROPERTY_TYPE_SET, &one, 4);
    prop("gm", &GUID_DMUS_PROP_GM_Hardware, 1, KSPROPERTY_TYPE_GET, 0, 4);
    prop("dls1", &GUID_DMUS_PROP_DLS1, 0, KSPROPERTY_TYPE_BASICSUPPORT, 0, 4);
    prop("dls1", &GUID_DMUS_PROP_DLS1, 0, KSPROPERTY_TYPE_GET, 0, 2);
    prop("dls1", &GUID_DMUS_PROP_DLS1, 0, KSPROPERTY_TYPE_SET, &none, 4);
    prop("dls1", &GUID_DMUS_PROP_DLS1, 0, KSPROPERTY_TYPE_GET, 0, 4);
    prop("memory", &GUID_DMUS_PROP_MemorySize, 0, KSPROPERTY_TYPE_BASICSUPPORT, 0, 4);
    prop("memory", &GUID_DMUS_PROP_MemorySize, 0, KSPROPERTY_TYPE_GET, 0, 8);
    prop("memory", &GUID_DMUS_PROP_MemorySize, 0, KSPROPERTY_TYPE_SET, &one, 4);
    put("-- the other sets\r\n");
    for (i = 0; i < (int)(sizeof more_sets / sizeof more_sets[0]); i++) {
        prop(more_names[i], &more_sets[i], 0, KSPROPERTY_TYPE_BASICSUPPORT, 0, 4);
        prop(more_names[i], &more_sets[i], 0, KSPROPERTY_TYPE_GET, 0, 4);
        prop(more_names[i], &more_sets[i], 0, KSPROPERTY_TYPE_GET, 0, 8);
        prop(more_names[i], &more_sets[i], 0, KSPROPERTY_TYPE_GET, 0, 16);
        /* SynthSink sets take an interface: no write. */
        if (i < 10)
            prop(more_names[i], &more_sets[i], 0, KSPROPERTY_TYPE_SET, &none, 4);
    }
    prop("unknown", &GUID_unknown, 0, KSPROPERTY_TYPE_BASICSUPPORT, 0, 4);
    prop("unknown", &GUID_unknown, 0, KSPROPERTY_TYPE_GET, 0, 4);
    prop("unknown", &GUID_unknown, 0, KSPROPERTY_TYPE_SET, &one, 4);
    {
        KSPROP p;
        unsigned char buf[16];
        ULONG got = 0xEEEEEEEE;
        p.Set = GUID_DMUS_PROP_Effects;
        p.Id = 0;
        p.Flags = 1;
        for (i = 0; i < 16; i++)
            buf[i] = 0xEE;
        hr = ((ks_method_fn)VT(ks, 4))(ks, &p, sizeof p, buf, 4, &got);
        put("KsMethod %08X, returned %08X\r\n", (UINT)hr, (UINT)got);
        got = 0xEEEEEEEE;
        hr = ((ks_method_fn)VT(ks, 5))(ks, &p, sizeof p, buf, 4, &got);
        put("KsEvent %08X, returned %08X\r\n", (UINT)hr, (UINT)got);
    }
    put("Release(IKsControl) %d\r\n", (int)((rel_fn)VT(ks, 2))(ks));
end:
    if (port) {
        ((activate_fn)VT(port, 15))(port, FALSE);
        put("Release(port) %d\r\n", (int)((rel_fn)VT(port, 2))(port));
    }
    if (dm)
        ((rel_fn)VT(dm, 2))(dm);
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
