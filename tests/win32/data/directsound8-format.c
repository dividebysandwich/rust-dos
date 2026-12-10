/* Native DirectSound playback format and class-factory behavior. */
#define COBJMACROS
#define DIRECTSOUND_VERSION 0x0800
#include <windows.h>
#include <mmreg.h>
#include <dsound.h>
#include <stdio.h>
#include <string.h>

typedef HRESULT (WINAPI *device_create)(LPCGUID, void **, LPUNKNOWN);
typedef HRESULT (WINAPI *get_class)(REFCLSID, REFIID, void **);

static const GUID pcm_subformat =
    {1, 0, 0x0010, {0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71}};

static void format_info(const char *label, IDirectSoundBuffer *buf)
{
    union {
        WAVEFORMATEXTENSIBLE value;
        BYTE bytes[80];
    } got;
    DWORD needed = 0, written = 0, truncated = 0;
    HRESULT size_hr, read_hr, short_hr;

    memset(&got, 0, sizeof(got));
    size_hr = IDirectSoundBuffer_GetFormat(buf, NULL, 0, &needed);
    read_hr = IDirectSoundBuffer_GetFormat(
        buf, &got.value.Format, sizeof(got), &written);
    printf("  %s size=%08lx/%lu full=%08lx/%lu "
           "tag=%04x extra=%u valid=%u mask=%08lx tail=%02x,%02x\n",
           label, (unsigned long)size_hr, (unsigned long)needed,
           (unsigned long)read_hr, (unsigned long)written, got.value.Format.wFormatTag,
           got.value.Format.cbSize, got.value.Samples.wValidBitsPerSample,
           (unsigned long)got.value.dwChannelMask, got.bytes[40], got.bytes[57]);
    short_hr = IDirectSoundBuffer_GetFormat(
        buf, &got.value.Format, sizeof(got.value.Format), &truncated);
    printf("  short=%08lx/%lu\n",
           (unsigned long)short_hr, (unsigned long)truncated);
}

static void buffer_case(IDirectSound *sound, const char *label,
                        WORD tag, WORD bits,
                        WORD extra, WORD valid, DWORD mask, int pcm_guid,
                        WORD block, DWORD bytes_per_sec, DWORD flags)
{
    struct {
        WAVEFORMATEXTENSIBLE wf;
        BYTE trailing[32];
    } input = {0};
    DSBUFFERDESC desc = {0};
    IDirectSoundBuffer *buf = NULL, *dupe = NULL;
    HRESULT hr;
    unsigned i;

    for (i = 0; i < sizeof(input.trailing); ++i)
        input.trailing[i] = (BYTE)(0x40 + i);
    input.wf.Format.wFormatTag = tag;
    input.wf.Format.nChannels = 2;
    input.wf.Format.nSamplesPerSec = 22050;
    input.wf.Format.nAvgBytesPerSec = bytes_per_sec;
    input.wf.Format.nBlockAlign = block;
    input.wf.Format.wBitsPerSample = bits;
    input.wf.Format.cbSize = extra;
    input.wf.Samples.wValidBitsPerSample = valid;
    input.wf.dwChannelMask = mask;
    if (pcm_guid)
        input.wf.SubFormat = pcm_subformat;

    desc.dwSize = sizeof(desc);
    desc.dwFlags = flags;
    desc.dwBufferBytes = 4080;
    desc.lpwfxFormat = &input.wf.Format;
    hr = IDirectSound_CreateSoundBuffer(sound, &desc, &buf, NULL);
    printf("%s %08lx %s\n", label, (unsigned long)hr, buf ? "buffer" : "-");
    if (buf) {
        if (strcmp(label, "normal") == 0 || strcmp(label, "larger40") == 0 ||
            strstr(label, "valid0") != NULL || strcmp(label, "valid12") == 0 ||
            strcmp(label, "valid8") == 0 ||
            strcmp(label, "mask0") == 0 || strcmp(label, "badavg") == 0) {
            format_info("original", buf);
            hr = IDirectSound_DuplicateSoundBuffer(sound, buf, &dupe);
            printf("  dupe=%08lx\n", (unsigned long)hr);
            if (dupe) {
                format_info("duplicate", dupe);
                IDirectSoundBuffer_Release(dupe);
            }
        }
        IDirectSoundBuffer_Release(buf);
    }
}

static void modes(HMODULE mod, const char *name)
{
    device_create create = (device_create)GetProcAddress(mod, name);
    IDirectSound *sound = NULL;
    DWORD flags = DSBCAPS_LOCSOFTWARE;
    HRESULT hr;

    if (!create) {
        printf("%s unavailable\n", name);
        return;
    }
    hr = create(NULL, (void **)&sound, NULL);
    printf("%s %08lx\n", name, (unsigned long)hr);
    if (!sound)
        return;

    IDirectSound_SetCooperativeLevel(sound, GetDesktopWindow(), DSSCL_NORMAL);
    buffer_case(sound, "pcm", WAVE_FORMAT_PCM, 16, 0, 16, 3, 1, 4, 88200, flags);
    buffer_case(sound, "normal", 0xfffe, 16, 22, 16, 3, 1, 4, 88200, flags);
    buffer_case(sound, "extra1", 0xfffe, 16, 1, 16, 3, 1, 4, 88200, flags);
    buffer_case(sound, "larger23", 0xfffe, 16, 23, 16, 3, 1, 4, 88200, flags);
    buffer_case(sound, "larger40", 0xfffe, 16, 40, 16, 3, 1, 4, 88200, flags);
    buffer_case(sound, "larger41", 0xfffe, 16, 41, 16, 3, 1, 4, 88200, flags);
    buffer_case(sound, "nullguid", 0xfffe, 16, 22, 16, 3, 0, 4, 88200, flags);
    buffer_case(sound, "valid17", 0xfffe, 16, 22, 17, 3, 1, 4, 88200, flags);
    buffer_case(sound, "valid8", 0xfffe, 16, 22, 8, 3, 1, 4, 88200, flags);
    buffer_case(sound, "valid12", 0xfffe, 16, 22, 12, 3, 1, 4, 88200, flags);
    buffer_case(sound, "valid0", 0xfffe, 16, 22, 0, 3, 1, 4, 88200, flags);
    buffer_case(sound, "mask0", 0xfffe, 16, 22, 16, 0, 1, 4, 88200, flags);
    buffer_case(sound, "mask1", 0xfffe, 16, 22, 16, 1, 1, 4, 88200, flags);
    buffer_case(sound, "badblock", 0xfffe, 16, 22, 16, 3, 1, 2, 88200, flags);
    buffer_case(sound, "badavg", 0xfffe, 16, 22, 16, 3, 1, 4, 44100, flags);
    buffer_case(sound, "stereo3d", WAVE_FORMAT_PCM, 16, 0, 16, 3, 1, 4, 88200,
                flags | DSBCAPS_CTRL3D);
    buffer_case(sound, "stereo3dpan", WAVE_FORMAT_PCM, 16, 0, 16, 3, 1, 4, 88200,
                flags | DSBCAPS_CTRL3D | DSBCAPS_CTRLPAN);
    buffer_case(sound, "pcm24", WAVE_FORMAT_PCM, 24, 0, 0, 3, 1, 6,
                132300, flags);
    buffer_case(sound, "pcm32", WAVE_FORMAT_PCM, 32, 0, 0, 3, 1, 8,
                176400, flags);
    buffer_case(sound, "depth24", 0xfffe, 24, 22, 24, 3, 1, 6, 132300, flags);
    buffer_case(sound, "depth32", 0xfffe, 32, 22, 32, 3, 1, 8, 176400, flags);
    buffer_case(sound, "depth24valid0", 0xfffe, 24, 22, 0, 3, 1, 6,
                132300, flags);
    buffer_case(sound, "depth32valid0", 0xfffe, 32, 22, 0, 3, 1, 8,
                176400, flags);
    buffer_case(sound, "depth24valid20", 0xfffe, 24, 22, 20, 3, 1, 6,
                132300, flags);
    buffer_case(sound, "depth32valid24", 0xfffe, 32, 22, 24, 3, 1, 8,
                176400, flags);
    IDirectSound_Release(sound);
}

/* Exercise the no-effects path without needing an effect installed. */
static void effects(HMODULE mod)
{
    static const GUID unknown = {0x11223344, 0x1122, 0x3344, {0}};
    device_create create = (device_create)GetProcAddress(mod, "DirectSoundCreate8");
    WAVEFORMATEX wf = {WAVE_FORMAT_PCM, 1, 22050, 44100, 2, 16, 0};
    DSEFFECTDESC effect = {0};
    IDirectSound *sound = NULL;
    IDirectSoundBuffer *buf = NULL, *dupe = NULL;
    IDirectSoundBuffer8 *buf8 = NULL;
    DSBUFFERDESC desc = {0};
    HRESULT hr;
    DWORD result;
    unsigned n;

    if (!create || FAILED(create(NULL, (void **)&sound, NULL)))
        return;
    IDirectSound_SetCooperativeLevel(sound, GetDesktopWindow(), DSSCL_NORMAL);
    desc.dwSize = sizeof(desc);
    desc.dwBufferBytes = 44100;
    desc.lpwfxFormat = &wf;
    effect.dwSize = sizeof(effect);
    effect.guidDSFXClass = unknown;
    for (n = 0; n < 2; ++n) {
        desc.dwFlags = DSBCAPS_CTRLFX | (n ? DSBCAPS_LOCDEFER : DSBCAPS_LOCSOFTWARE);
        hr = IDirectSound_CreateSoundBuffer(sound, &desc, &buf, NULL);
        printf("effects buffer defer=%u %08lx\n", n, (unsigned long)hr);
        if (!buf)
            continue;
        hr = IDirectSoundBuffer_QueryInterface(
            buf, &IID_IDirectSoundBuffer8, (void **)&buf8);
        if (buf8) {
            hr = IDirectSoundBuffer8_AcquireResources(buf8, 0, 0, NULL);
            printf("  acquire no effects=%08lx\n", (unsigned long)hr);
            result = 0xdeadbeef;
            hr = IDirectSoundBuffer8_AcquireResources(buf8, 0, 1, &result);
            printf("  acquire wrong count=%08lx result=%08lx\n",
                   (unsigned long)hr, (unsigned long)result);
            hr = IDirectSoundBuffer8_AcquireResources(buf8, 0x80000000, 0, NULL);
            printf("  acquire bad flags=%08lx\n", (unsigned long)hr);
            result = 0xdeadbeef;
            hr = IDirectSoundBuffer8_SetFX(buf8, 1, &effect, &result);
            printf("  unknown effect=%08lx result=%08lx\n",
                   (unsigned long)hr, (unsigned long)result);
            IDirectSoundBuffer8_Release(buf8);
            buf8 = NULL;
        }
        hr = IDirectSound_DuplicateSoundBuffer(sound, buf, &dupe);
        printf("  duplicate fx buffer=%08lx\n", (unsigned long)hr);
        if (dupe) {
            IDirectSoundBuffer_Release(dupe);
            dupe = NULL;
        }
        IDirectSoundBuffer_Release(buf);
        buf = NULL;
    }
    IDirectSound_Release(sound);
}

int main(void)
{
    HMODULE mod = LoadLibraryA("dsound.dll");
    IClassFactory *factory = NULL;
    IUnknown *object = NULL;
    get_class get;
    HRESULT hr;

    if (!mod)
        return 2;

    modes(mod, "DirectSoundCreate");
    modes(mod, "DirectSoundCreate8");
    if (SUCCEEDED(CoInitialize(NULL))) {
        effects(mod);
        CoUninitialize();
    }

    get = (get_class)GetProcAddress(mod, "DllGetClassObject");
    if (get) {
        hr = get(&CLSID_DirectSoundCapture8, &IID_IClassFactory,
                 (void **)&factory);
        printf("capture8 class %08lx\n", (unsigned long)hr);
        if (factory) {
            hr = IClassFactory_CreateInstance(
                factory, NULL, &IID_IDirectSoundCapture8, (void **)&object);
            printf("capture8 create %08lx\n", (unsigned long)hr);
            if (object)
                IUnknown_Release(object);
            IClassFactory_Release(factory);
        }
    }
    FreeLibrary(mod);
    return 0;
}
