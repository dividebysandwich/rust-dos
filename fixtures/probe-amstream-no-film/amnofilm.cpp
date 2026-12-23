// What AMSTREAM.DLL's multimedia stream does when no film could be opened,
// as Hell-Copter and Galaga: Destination Earth leave it. Writes
// C:\PRB\AMNOFILM.TXT and ends with "done". Only our own code; no CRT.
#define INITGUID
#include <windows.h>
#include <ddraw.h>
#include <mmstream.h>
#include <amstream.h>
#include <ddstream.h>
#include <austream.h>

static HANDLE out;
static char line[512];

static void put(const char *format, ...) {
    va_list args;
    DWORD n;
    va_start(args, format);
    n = wvsprintfA(line, format, args);
    va_end(args);
    WriteFile(out, line, n, &n, NULL);
    WriteFile(out, "\r\n", 2, &n, NULL);
    FlushFileBuffers(out);
}

static void update(IDirectDrawStreamSample *s, const char *when, DWORD flags) {
    DWORD start = GetTickCount();
    HRESULT hr = s->Update(flags, NULL, NULL, 0);
    put("  Update(%lx) %s %08lx, %s", flags, when, hr,
        GetTickCount() - start < 500 ? "at once" : "after a wait");
}

// What the streams say of their formats.
static void formats(IDirectDrawMediaStream *dms, IAMMultiMediaStream *mms) {
    DDSURFACEDESC desc, want;
    IDirectDrawPalette *palette = NULL;
    DWORD flags = 0xCCCCCCCC;
    STREAM_TIME time = -1;
    IMediaStream *ms = NULL;
    IAudioMediaStream *audio = NULL;
    WAVEFORMATEX wave;
    HRESULT hr;
    memset(&desc, 0, sizeof desc);
    memset(&want, 0, sizeof want);
    desc.dwSize = want.dwSize = sizeof desc;
    hr = dms->GetFormat(&desc, &palette, &want, &flags);
    put("  GetFormat %08lx, %lux%lux%lu flags %08lx, wanted %lux%lux%lu flags %08lx, %08lx", hr,
        desc.dwWidth, desc.dwHeight, desc.ddpfPixelFormat.dwRGBBitCount, desc.dwFlags,
        want.dwWidth, want.dwHeight, want.ddpfPixelFormat.dwRGBBitCount, want.dwFlags, flags);
    hr = dms->GetTimePerFrame(&time);
    put("  GetTimePerFrame %08lx, low %08lx", hr, (DWORD)time);
    hr = mms->GetMediaStream(MSPID_PrimaryAudio, &ms);
    if (!ms) { put("  audio stream %08lx", hr); return; }
    hr = ms->QueryInterface(__uuidof(IAudioMediaStream), (void **)&audio);
    if (audio) {
        memset(&wave, 0, sizeof wave);
        hr = audio->GetFormat(&wave);
        put("  audio GetFormat %08lx, tag %u, %lu Hz", hr, wave.wFormatTag, wave.nSamplesPerSec);
        audio->Release();
    } else put("  no IAudioMediaStream %08lx", hr);
    ms->Release();
}

// `file`: NULL opens nothing. `own`: the sample draws into a surface of ours.
static void one(const char *name, const WCHAR *file, IDirectDraw *dd, DWORD audio, DWORD own) {
    IAMMultiMediaStream *mms = NULL;
    IMediaStream *ms = NULL;
    IDirectDrawMediaStream *dms = NULL;
    IDirectDrawStreamSample *sample = NULL;
    IDirectDrawSurface *surface = NULL, *mine = NULL;
    DDSURFACEDESC desc;
    RECT rect = {-1, -1, -1, -1};
    STREAM_STATE state = (STREAM_STATE)-1;
    STREAM_TIME time = -1;
    HANDLE end = NULL;
    HRESULT hr;

    put("%s", name);
    hr = CoCreateInstance(CLSID_AMMultiMediaStream, NULL, CLSCTX_INPROC_SERVER,
                          __uuidof(IAMMultiMediaStream), (void **)&mms);
    if (FAILED(hr)) { put("  CoCreateInstance %08lx", hr); return; }
    put("  Initialize %08lx", mms->Initialize(STREAMTYPE_READ, 0, NULL));
    put("  AddMediaStream video %08lx", mms->AddMediaStream(dd, &MSPID_PrimaryVideo, 0, NULL));
    if (audio)
        put("  AddMediaStream audio %08lx",
            mms->AddMediaStream(NULL, &MSPID_PrimaryAudio, AMMSF_ADDDEFAULTRENDERER, NULL));
    if (file) put("  OpenFile %08lx", mms->OpenFile(file, 0));
    put("  GetMediaStream %08lx", mms->GetMediaStream(MSPID_PrimaryVideo, &ms));
    if (!ms) return;
    ms->QueryInterface(__uuidof(IDirectDrawMediaStream), (void **)&dms);
    formats(dms, mms);
    if (own) {
        memset(&desc, 0, sizeof desc);
        desc.dwSize = sizeof desc;
        desc.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
        desc.dwWidth = 48;
        desc.dwHeight = 40;
        desc.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY;
        put("  own surface, 48x40 %08lx", dd->CreateSurface(&desc, &mine, NULL));
    }
    hr = dms->CreateSample(mine, NULL, 0, &sample);
    put("  CreateSample %08lx, sample %s", hr, sample ? "made" : "null");
    if (sample) {
        hr = sample->GetSurface(&surface, &rect);
        put("  GetSurface %08lx, rect %ld %ld %ld %ld", hr, rect.left, rect.top,
            rect.right, rect.bottom);
        if (surface) {
            memset(&desc, 0, sizeof desc);
            desc.dwSize = sizeof desc;
            hr = surface->GetSurfaceDesc(&desc);
            put("  surface %08lx, %lux%lux%lu, caps %08lx", hr, desc.dwWidth, desc.dwHeight,
                desc.ddpfPixelFormat.dwRGBBitCount, desc.ddsCaps.dwCaps);
        }
        update(sample, "stopped", 0);
    }
    hr = mms->SetState(STREAMSTATE_RUN);
    put("  SetState(run) %08lx", hr);
    hr = mms->GetState(&state);
    put("  GetState %08lx, %d", hr, (int)state);
    if (sample) {
        update(sample, "running", 0);
        update(sample, "running", SSUPDATE_ASYNC);
        put("  CompletionStatus(0) %08lx", sample->CompletionStatus(0, 0));
        update(sample, "running, again", 0);
    }
    hr = mms->GetTime(&time);
    put("  GetTime %08lx, %s", hr, time == 0 ? "0" : time == -1 ? "unset" : "other");
    hr = mms->GetDuration(&time);
    put("  GetDuration %08lx, low %08lx", hr, (DWORD)time);
    put("  Seek(0) %08lx", mms->Seek(0));
    hr = mms->GetEndOfStreamEventHandle(&end);
    put("  end event %08lx, %s", hr,
        end && WaitForSingleObject(end, 0) == WAIT_OBJECT_0 ? "set" : "not set");
    put("  SetState(stop) %08lx", mms->SetState(STREAMSTATE_STOP));
    if (sample) {
        update(sample, "stopped again", 0);
        put("  sample Release %lu", sample->Release());
    }
    if (mine) put("  own surface Release %lu", mine->Release());
    if (surface) put("  surface Release %lu", surface->Release());
    dms->Release();
    ms->Release();
    put("  stream Release %lu", mms->Release());
}

static const char *event_of(IAMMultiMediaStream *mms, HRESULT *hr) {
    HANDLE end = NULL;
    *hr = mms->GetEndOfStreamEventHandle(&end);
    return !end ? "no handle" : WaitForSingleObject(end, 0) == WAIT_OBJECT_0 ? "set" : "not set";
}

// The end event of a stream that is stopped, runs and is stopped again,
// with `file` open or NULL. `video`: 0 adds only an audio stream.
static void events(const char *name, const WCHAR *file, IDirectDraw *dd, DWORD video) {
    IAMMultiMediaStream *mms = NULL;
    IMediaStream *ms = NULL;
    IDirectDrawMediaStream *dms = NULL;
    IDirectDrawStreamSample *sample = NULL;
    IDirectDrawSurface *surface = NULL;
    RECT rect = {-1, -1, -1, -1};
    const char *end;
    HRESULT hr;
    put("%s", name);
    CoCreateInstance(CLSID_AMMultiMediaStream, NULL, CLSCTX_INPROC_SERVER,
                     __uuidof(IAMMultiMediaStream), (void **)&mms);
    if (!mms) return;
    mms->Initialize(STREAMTYPE_READ, 0, NULL);
    if (video) mms->AddMediaStream(dd, &MSPID_PrimaryVideo, 0, NULL);
    put("  AddMediaStream audio %08lx",
        mms->AddMediaStream(NULL, &MSPID_PrimaryAudio, AMMSF_ADDDEFAULTRENDERER, NULL));
    if (file) put("  OpenFile %08lx", mms->OpenFile(file, 0));
    end = event_of(mms, &hr);
    put("  end event %08lx, %s", hr, end);
    put("  SetState(run) %08lx", mms->SetState(STREAMSTATE_RUN));
    end = event_of(mms, &hr);
    put("  end event, running %08lx, %s", hr, end);
    if (video) {
        mms->GetMediaStream(MSPID_PrimaryVideo, &ms);
        ms->QueryInterface(__uuidof(IDirectDrawMediaStream), (void **)&dms);
        hr = dms->CreateSample(NULL, NULL, 0, &sample);
        put("  CreateSample %08lx", hr);
        if (sample) {
            sample->GetSurface(&surface, &rect);
            put("  rect %ld %ld %ld %ld", rect.left, rect.top, rect.right, rect.bottom);
            update(sample, "running", 0);
            end = event_of(mms, &hr);
            put("  end event, after Update %08lx, %s", hr, end);
            surface->Release();
            sample->Release();
        }
        dms->Release();
        ms->Release();
    }
    put("  SetState(stop) %08lx", mms->SetState(STREAMSTATE_STOP));
    end = event_of(mms, &hr);
    put("  end event, stopped again %08lx, %s", hr, end);
    put("  stream Release %lu", mms->Release());
}

static void sized(IDirectDrawMediaStream *dms, const char *what, DWORD flags, DWORD w, DWORD h) {
    IDirectDrawStreamSample *sample = NULL;
    IDirectDrawSurface *surface = NULL;
    DDSURFACEDESC desc;
    RECT rect = {-1, -1, -1, -1};
    HRESULT hr;
    memset(&desc, 0, sizeof desc);
    desc.dwSize = sizeof desc;
    desc.dwFlags = flags;
    desc.dwWidth = w;
    desc.dwHeight = h;
    desc.ddpfPixelFormat.dwSize = sizeof desc.ddpfPixelFormat;
    desc.ddpfPixelFormat.dwFlags = DDPF_RGB;
    desc.ddpfPixelFormat.dwRGBBitCount = 32;
    desc.ddpfPixelFormat.dwRBitMask = 0xFF0000;
    desc.ddpfPixelFormat.dwGBitMask = 0xFF00;
    desc.ddpfPixelFormat.dwBBitMask = 0xFF;
    put("  SetFormat %s %08lx", what, dms->SetFormat(&desc, NULL));
    hr = dms->CreateSample(NULL, NULL, 0, &sample);
    if (sample) {
        sample->GetSurface(&surface, &rect);
        memset(&desc, 0, sizeof desc);
        desc.dwSize = sizeof desc;
        surface->GetSurfaceDesc(&desc);
        put("    CreateSample %08lx, rect %ld %ld, %lu bits", hr, rect.right, rect.bottom,
            desc.ddpfPixelFormat.dwRGBBitCount);
        memset(&desc, 0, sizeof desc);
        desc.dwSize = sizeof desc;
        desc.dwFlags = DDSD_WIDTH | DDSD_HEIGHT;
        desc.dwWidth = desc.dwHeight = 16;
        put("    with a sample, SetFormat of a size alone %08lx", dms->SetFormat(&desc, NULL));
        surface->Release();
        sample->Release();
    } else
        put("    CreateSample %08lx", hr);
}

// Which size SetFormat gives samples.
static void sizes(IDirectDraw *dd) {
    IAMMultiMediaStream *mms = NULL;
    IMediaStream *ms = NULL;
    IDirectDrawMediaStream *dms = NULL;
    IStreamSample *any = NULL;
    HRESULT hr;
    put("SetFormat without a film");
    CoCreateInstance(CLSID_AMMultiMediaStream, NULL, CLSCTX_INPROC_SERVER,
                     __uuidof(IAMMultiMediaStream), (void **)&mms);
    if (!mms) return;
    mms->Initialize(STREAMTYPE_READ, 0, NULL);
    mms->AddMediaStream(dd, &MSPID_PrimaryVideo, 0, NULL);
    mms->GetMediaStream(MSPID_PrimaryVideo, &ms);
    ms->QueryInterface(__uuidof(IDirectDrawMediaStream), (void **)&dms);
    hr = ms->AllocateSample(0, &any);
    put("  AllocateSample %08lx, sample %s", hr, any ? "made" : "null");
    if (any) any->Release();
    sized(dms, "of a size alone", DDSD_WIDTH | DDSD_HEIGHT, 48, 24);
    sized(dms, "of a pixel format alone", DDSD_PIXELFORMAT, 0, 0);
    sized(dms, "of both", DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT, 40, 20);
    sized(dms, "of a pixel format alone", DDSD_PIXELFORMAT, 0, 0);
    sized(dms, "of a size alone", DDSD_WIDTH | DDSD_HEIGHT, 48, 24);
    dms->Release();
    ms->Release();
    put("  stream Release %lu", mms->Release());
}

// A quarter of a second of silence.
static void write_wav(void) {
    static BYTE wav[44 + 2756];
    DWORD n, i;
    static const DWORD head[11] = {0x46464952, 36 + 2756, 0x45564157, 0x20746D66, 16, 0x00010001,
                                   11025, 11025, 0x00080001, 0x61746164, 2756};
    HANDLE f = CreateFileA("C:\\PRB\\TONE.WAV", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    for (i = 0; i < 11; i++) ((DWORD *)wav)[i] = head[i];
    for (i = 44; i < sizeof wav; i++) wav[i] = 0x80;
    WriteFile(f, wav, sizeof wav, &n, NULL);
    CloseHandle(f);
}

// An uncompressed film: `frames` of 32x24 at 10 a second, in the 8 bits a
// pixel of the image's desktop.
static void write_avi(const char *name, DWORD frames, DWORD fourcc, DWORD cut) {
    static BYTE avi[64 * 1024];
    static DWORD at;
    DWORD i, n, hdrl, strl, movi, riff, index;
    HANDLE f;
    at = 0;
#define DW(v) (*(DWORD *)(avi + at) = (v), at += 4)
#define CC(a) DW(*(const DWORD *)(a))
    memset(avi, 0, sizeof avi);
    CC("RIFF"); riff = at; DW(0); CC("AVI ");
    CC("LIST"); hdrl = at; DW(0); CC("hdrl");
    CC("avih"); DW(56);
    DW(100000); DW(7680); DW(0); DW(0x10); DW(frames); DW(0); DW(1); DW(768); DW(32); DW(24);
    DW(0); DW(0); DW(0); DW(0);
    CC("LIST"); strl = at; DW(0); CC("strl");
    CC("strh"); DW(56);
    CC("vids"); DW(fourcc); DW(0); DW(0); DW(0); DW(1); DW(10); DW(0); DW(frames); DW(768);
    DW(0xFFFFFFFF); DW(0); DW(0); DW(32 | 24 << 16);
    CC("strf"); DW(40 + 1024);
    DW(40); DW(32); DW(24); DW(1 | 8 << 16); DW(fourcc); DW(768); DW(0); DW(0); DW(256); DW(0);
    for (i = 0; i < 256; i++) DW(i * 0x010101);
    *(DWORD *)(avi + strl) = at - strl - 4;
    *(DWORD *)(avi + hdrl) = at - hdrl - 4;
    CC("LIST"); movi = at; DW(0); CC("movi");
    for (i = 0; i < frames; i++) {
        CC("00db"); DW(768);
        memset(avi + at, (int)(i * 16 + 32), 768);
        at += 768;
    }
    *(DWORD *)(avi + movi) = at - movi - 4;
    CC("idx1"); index = at; DW(16 * frames);
    for (i = 0; i < frames; i++) { CC("00db"); DW(0x10); DW(4 + i * 776); DW(768); }
    *(DWORD *)(avi + riff) = at - riff - 4;
    f = CreateFileA(name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    WriteFile(f, avi, cut ? cut : at, &n, NULL);
    CloseHandle(f);
}

static const char *is(HANDLE h) {
    return !h ? "no handle" : WaitForSingleObject(h, 0) == WAIT_OBJECT_0 ? "set" : "not set";
}

static void ask(IAMMultiMediaStream *mms, const char *when) {
    HANDLE end = (HANDLE)0x1234;
    HRESULT hr = mms->GetEndOfStreamEventHandle(&end);
    put("  %s: GetEndOfStreamEventHandle %08lx, %s", when, hr,
        end == (HANDLE)0x1234 ? "handle left alone" : end ? "a handle" : "null");
}

// The end event's handle, taken from a stopped stream and looked at while
// the stream runs, stops, opens `next` and runs again. `made`: a sample is
// made and updated.
static void held(const char *name, const WCHAR *file, const WCHAR *next, IDirectDraw *dd,
                 DWORD video, DWORD audio, DWORD made) {
    IAMMultiMediaStream *mms = NULL;
    IMediaStream *ms = NULL;
    IDirectDrawMediaStream *dms = NULL;
    IDirectDrawStreamSample *sample = NULL;
    STREAM_STATE state = (STREAM_STATE)-1;
    HANDLE end = NULL;
    HRESULT hr;
    DWORD round;
    put("%s", name);
    CoCreateInstance(CLSID_AMMultiMediaStream, NULL, CLSCTX_INPROC_SERVER,
                     __uuidof(IAMMultiMediaStream), (void **)&mms);
    if (!mms) return;
    mms->Initialize(STREAMTYPE_READ, 0, NULL);
    if (video) mms->AddMediaStream(dd, &MSPID_PrimaryVideo, 0, NULL);
    if (audio) mms->AddMediaStream(NULL, &MSPID_PrimaryAudio, AMMSF_ADDDEFAULTRENDERER, NULL);
    if (file) put("  OpenFile %08lx", mms->OpenFile(file, 0));
    if (made) {
        mms->GetMediaStream(MSPID_PrimaryVideo, &ms);
        ms->QueryInterface(__uuidof(IDirectDrawMediaStream), (void **)&dms);
        put("  CreateSample %08lx", dms->CreateSample(NULL, NULL, 0, &sample));
    }
    hr = mms->GetEndOfStreamEventHandle(&end);
    put("  new: %08lx, %s", hr, is(end));
    for (round = 0; round < 2; round++) {
        put("  SetState(run) %08lx", mms->SetState(STREAMSTATE_RUN));
        put("  running: %s", is(end));
        ask(mms, "running");
        if (sample) {
            update(sample, "running", 0);
            put("  after Update: %s", is(end));
        }
        Sleep(1500);
        put("  1.5 s later: %s, again %s", is(end), is(end));
        mms->GetState(&state);
        put("  state %d", (int)state);
        ask(mms, "still running");
        put("  SetState(stop) %08lx", mms->SetState(STREAMSTATE_STOP));
        put("  stopped: %s", is(end));
        ask(mms, "stopped");
        if (!round && next) {
            put("  OpenFile %08lx", mms->OpenFile(next, 0));
            put("  opened: %s", is(end));
        }
    }
    if (sample) sample->Release();
    if (dms) dms->Release();
    if (ms) ms->Release();
    put("  stream Release %lu", mms->Release());
}

static void describe(DDSURFACEDESC *desc, DWORD flags, DWORD w, DWORD h) {
    memset(desc, 0, sizeof *desc);
    desc->dwSize = sizeof *desc;
    desc->dwFlags = flags;
    desc->dwWidth = w;
    desc->dwHeight = h;
    desc->ddpfPixelFormat.dwSize = sizeof desc->ddpfPixelFormat;
    desc->ddpfPixelFormat.dwFlags = DDPF_RGB;
    desc->ddpfPixelFormat.dwRGBBitCount = 32;
    desc->ddpfPixelFormat.dwRBitMask = 0xFF0000;
    desc->ddpfPixelFormat.dwGBitMask = 0xFF00;
    desc->ddpfPixelFormat.dwBBitMask = 0xFF;
}

static void sample_of(IDirectDrawStreamSample *sample, const char *when) {
    IDirectDrawSurface *surface = NULL;
    DDSURFACEDESC desc;
    RECT rect = {-1, -1, -1, -1};
    sample->GetSurface(&surface, &rect);
    memset(&desc, 0, sizeof desc);
    desc.dwSize = sizeof desc;
    if (surface) surface->GetSurfaceDesc(&desc);
    put("  %s: rect %ld %ld, surface %lux%lux%lu", when, rect.right, rect.bottom, desc.dwWidth,
        desc.dwHeight, desc.ddpfPixelFormat.dwRGBBitCount);
    if (surface) surface->Release();
}

// A sample or a SetFormat before the film is opened.
#define SIZE (DDSD_WIDTH | DDSD_HEIGHT)
static void before(const char *name, IDirectDraw *dd, DWORD made, DWORD flags, DWORD w, DWORD h) {
    IAMMultiMediaStream *mms = NULL;
    IMediaStream *ms = NULL;
    IDirectDrawMediaStream *dms = NULL;
    IDirectDrawStreamSample *early = NULL, *sample = NULL;
    DDSURFACEDESC desc;
    HRESULT hr;
    put("%s", name);
    CoCreateInstance(CLSID_AMMultiMediaStream, NULL, CLSCTX_INPROC_SERVER,
                     __uuidof(IAMMultiMediaStream), (void **)&mms);
    if (!mms) return;
    mms->Initialize(STREAMTYPE_READ, 0, NULL);
    mms->AddMediaStream(dd, &MSPID_PrimaryVideo, 0, NULL);
    mms->GetMediaStream(MSPID_PrimaryVideo, &ms);
    ms->QueryInterface(__uuidof(IDirectDrawMediaStream), (void **)&dms);
    if (flags) {
        describe(&desc, flags, w, h);
        put("  SetFormat %08lx", dms->SetFormat(&desc, NULL));
    }
    if (made) {
        put("  CreateSample %08lx", dms->CreateSample(NULL, NULL, 0, &early));
        if (early) sample_of(early, "before");
    }
    put("  OpenFile %08lx", mms->OpenFile(L"C:\\PRB\\FILM.AVI", 0));
    formats(dms, mms);
    if (early) sample_of(early, "the early sample");
    hr = dms->CreateSample(NULL, NULL, 0, &sample);
    put("  CreateSample %08lx", hr);
    if (sample) sample_of(sample, "a new sample");
    put("  SetState(run) %08lx", mms->SetState(STREAMSTATE_RUN));
    if (early) update(early, "running, the early sample", 0);
    if (sample) update(sample, "running", 0);
    mms->SetState(STREAMSTATE_STOP);
    if (early) early->Release();
    if (sample) sample->Release();
    dms->Release();
    ms->Release();
    put("  stream Release %lu", mms->Release());
}

// SetFormat while there is a sample, and a new stream's answers before it
// has run, with `file` open or NULL.
static void live(const char *name, const WCHAR *file, IDirectDraw *dd) {
    IAMMultiMediaStream *mms = NULL;
    IMediaStream *ms = NULL;
    IDirectDrawMediaStream *dms = NULL;
    IDirectDrawStreamSample *sample = NULL;
    IStreamSample *any = NULL;
    DDSURFACEDESC desc;
    STREAM_TIME time = -1;
    HRESULT hr;
    put("%s", name);
    CoCreateInstance(CLSID_AMMultiMediaStream, NULL, CLSCTX_INPROC_SERVER,
                     __uuidof(IAMMultiMediaStream), (void **)&mms);
    if (!mms) return;
    mms->Initialize(STREAMTYPE_READ, 0, NULL);
    mms->AddMediaStream(dd, &MSPID_PrimaryVideo, 0, NULL);
    mms->AddMediaStream(NULL, &MSPID_PrimaryAudio, AMMSF_ADDDEFAULTRENDERER, NULL);
    if (file) put("  OpenFile %08lx", mms->OpenFile(file, 0));
    hr = mms->GetDuration(&time);
    put("  GetDuration, new %08lx, low %08lx", hr, (DWORD)time);
    put("  Seek(0), new %08lx", mms->Seek(0));
    mms->GetMediaStream(MSPID_PrimaryVideo, &ms);
    ms->QueryInterface(__uuidof(IDirectDrawMediaStream), (void **)&dms);
    hr = ms->AllocateSample(0, &any);
    put("  AllocateSample %08lx", hr);
    if (any) any->Release();
    describe(&desc, SIZE, 48, 0);
    put("  SetFormat, a width alone and height 0 %08lx", dms->SetFormat(&desc, NULL));
    describe(&desc, DDSD_WIDTH, 48, 0);
    put("  SetFormat, a width alone %08lx", dms->SetFormat(&desc, NULL));
    dms->CreateSample(NULL, NULL, 0, &sample);
    sample_of(sample, "a sample");
    put("  CompletionStatus, new %08lx", sample->CompletionStatus(0, 0));
    update(sample, "stopped", 0);
    put("  CompletionStatus after it %08lx", sample->CompletionStatus(0, 0));
    describe(&desc, DDSD_PIXELFORMAT, 0, 0);
    put("  with a sample, SetFormat, a pixel format %08lx", dms->SetFormat(&desc, NULL));
    describe(&desc, SIZE, 48, 24);
    put("  a size %08lx", dms->SetFormat(&desc, NULL));
    describe(&desc, SIZE | DDSD_PIXELFORMAT, 48, 24);
    put("  both %08lx", dms->SetFormat(&desc, NULL));
    put("  both again %08lx", dms->SetFormat(&desc, NULL));
    memset(&desc, 0, sizeof desc);
    desc.dwSize = sizeof desc;
    dms->GetFormat(&desc, NULL, NULL, NULL);
    put("  what GetFormat gave %08lx", dms->SetFormat(&desc, NULL));
    mms->SetState(STREAMSTATE_RUN);
    update(sample, "running", 0);
    mms->SetState(STREAMSTATE_STOP);
    update(sample, "stopped", 0);
    put("  CompletionStatus after it %08lx", sample->CompletionStatus(0, 0));
    hr = mms->GetDuration(&time);
    put("  GetDuration, stopped %08lx, low %08lx", hr, (DWORD)time);
    put("  Seek(0), stopped %08lx", mms->Seek(0));
    sample->Release();
    dms->Release();
    ms->Release();
    put("  stream Release %lu", mms->Release());
}

static void opens(const char *what, const WCHAR *file, IDirectDraw *dd) {
    IAMMultiMediaStream *mms = NULL;
    CoCreateInstance(CLSID_AMMultiMediaStream, NULL, CLSCTX_INPROC_SERVER,
                     __uuidof(IAMMultiMediaStream), (void **)&mms);
    if (!mms) return;
    mms->Initialize(STREAMTYPE_READ, 0, NULL);
    mms->AddMediaStream(dd, &MSPID_PrimaryVideo, 0, NULL);
    mms->AddMediaStream(NULL, &MSPID_PrimaryAudio, AMMSF_ADDDEFAULTRENDERER, NULL);
    put("OpenFile of %s %08lx", what, mms->OpenFile(file, 0));
    mms->Release();
}

static void round_three(IDirectDraw *dd) {
    static const WCHAR film[] = L"C:\\PRB\\FILM.AVI", none[] = L"C:\\PRB\\NONE.AVI";
    DWORD n;
    HANDLE f;
    write_avi("C:\\PRB\\FILM.AVI", 5, 0, 0);
    write_avi("C:\\PRB\\CUT.AVI", 5, 0, 300);
    write_avi("C:\\PRB\\CODEC.AVI", 5, 0x31585858, 0);
    f = CreateFileA("C:\\PRB\\EMPTY.AVI", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    CloseHandle(f);
    one("a film", film, dd, 0, 0);
    held("held, nothing opened, a sample", NULL, none, dd, 1, 1, 1);
    held("held, nothing opened, no sample", NULL, NULL, dd, 1, 0, 0);
    held("held, nothing opened, audio alone", NULL, NULL, dd, 0, 1, 0);
    held("held, no streams", NULL, NULL, dd, 0, 0, 0);
    held("held, a file that isn't there, then a film", none, film, dd, 1, 0, 0);
    held("held, a film", film, NULL, dd, 1, 0, 0);
    held("held, a film and a sample", film, NULL, dd, 1, 0, 1);
    before("a sample before the film", dd, 1, 0, 0, 0);
    before("the film's size before it", dd, 0, SIZE, 32, 24);
    before("another size before the film", dd, 0, SIZE, 48, 40);
    before("a pixel format before the film", dd, 0, DDSD_PIXELFORMAT, 0, 0);
    before("a pixel format and another size before the film", dd, 0, SIZE | DDSD_PIXELFORMAT, 48, 40);
    live("SetFormat with a sample, nothing opened", NULL, dd);
    live("SetFormat with a sample, a file of sound", L"C:\\PRB\\TONE.WAV", dd);
    live("SetFormat with a sample, a film", film, dd);
    opens("C:\\", L"C:\\", dd);
    opens("a dot", L".", dd);
    opens("a wildcard", L"C:\\PRB\\*.AVI", dd);
    opens("a name on no server", L"\\\\NONE\\NONE\\NONE.AVI", dd);
    opens("an empty file", L"C:\\PRB\\EMPTY.AVI", dd);
    opens("a film cut short", L"C:\\PRB\\CUT.AVI", dd);
    opens("a film of an unknown codec", L"C:\\PRB\\CODEC.AVI", dd);
    f = CreateFileA("C:\\PRB\\FILM.AVI", GENERIC_READ, 0, NULL, OPEN_EXISTING, 0, NULL);
    ReadFile(f, line, 1, &n, NULL);
    opens("a film held open", film, dd);
    CloseHandle(f);
}

extern "C" void start(void) {
    IDirectDraw *dd = NULL;
    HANDLE text;
    DWORD n;
    HRESULT hr;
    out = CreateFileA("C:\\PRB\\AMNOFILM.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                      CREATE_ALWAYS, 0, NULL);
    put("Windows %08lx", GetVersion());
    CoInitialize(NULL);
    hr = DirectDrawCreate(NULL, &dd, NULL);
    put("DirectDrawCreate %08lx", hr);
    put("SetCooperativeLevel %08lx",
        dd->SetCooperativeLevel(GetDesktopWindow(), DDSCL_NORMAL));
    one("a file that isn't there, with sound", L"C:\\PRB\\NONE.AVI", dd, 1, 0);
    one("a file that isn't there", L"C:\\PRB\\NONE.AVI", dd, 0, 0);
    one("a folder", L"C:\\PRB", dd, 1, 0);
    text = CreateFileA("C:\\PRB\\TEXT.AVI", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    WriteFile(text, "This isn't a film.", 18, &n, NULL);
    CloseHandle(text);
    one("a file that isn't a film", L"C:\\PRB\\TEXT.AVI", dd, 1, 0);
    one("a surface of the program's", L"C:\\PRB\\NONE.AVI", dd, 1, 1);
    one("nothing opened", NULL, dd, 1, 0);
    one("an empty name", L"", dd, 1, 0);
    one("a folder's name with a backslash", L"C:\\PRB\\", dd, 1, 0);
    one("a file in a folder that isn't there", L"C:\\NONE\\NONE.AVI", dd, 1, 0);
    write_wav();
    one("a file of sound", L"C:\\PRB\\TONE.WAV", dd, 1, 0);
    events("events, nothing opened", NULL, dd, 1);
    events("events, a file that isn't there", L"C:\\PRB\\NONE.AVI", dd, 1);
    events("events, a file of sound", L"C:\\PRB\\TONE.WAV", dd, 0);
    events("events, a file of sound, with a video stream", L"C:\\PRB\\TONE.WAV", dd, 1);
    sizes(dd);
    round_three(dd);
    put("done");
    ExitProcess(0);
}

extern "C" void *__cdecl memset(void *p, int c, size_t n);
#pragma function(memset)
void *__cdecl memset(void *p, int c, size_t n) {
    unsigned char *b = (unsigned char *)p;
    while (n--) *b++ = (unsigned char)c;
    return p;
}
