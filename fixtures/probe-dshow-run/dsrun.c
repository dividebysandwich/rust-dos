/* DSRUN.EXE: what IMediaControl's Run, Pause, Stop and GetState answer on
   Windows, for graphs of a film, a film with sound, a sound and nothing.
   Logs C:\DSRUN.LOG. The files' writers are probe-dshow-seeking's. */
#define COBJMACROS
#include <windows.h>
#include <ole2.h>
#include <stdio.h>
#include <string.h>

#define zero(p, n) memset(p, 0, n)
#define fill(p, n, v) memset(p, v, n)

static FILE *out;

/* Synthetic AVI and WAV generators */
static void put32le(BYTE *b, DWORD v) {
    b[0] = (BYTE)v; b[1] = (BYTE)(v >> 8);
    b[2] = (BYTE)(v >> 16); b[3] = (BYTE)(v >> 24);
}
static void put16le(BYTE *b, WORD v) {
    b[0] = (BYTE)v; b[1] = (BYTE)(v >> 8);
}

typedef struct {
    BYTE *buf;
    DWORD len;
    DWORD cap;
} Buf;

static void buf_append(Buf *b, const void *data, DWORD n) {
    if (b->len + n > b->cap) return;
    memcpy(b->buf + b->len, data, n);
    b->len += n;
}
static void buf_u32(Buf *b, DWORD v) {
    BYTE t[4];
    put32le(t, v);
    buf_append(b, t, 4);
}
static void buf_chunk(Buf *b, const char *id, const void *data, DWORD n) {
    buf_append(b, id, 4);
    buf_u32(b, n);
    buf_append(b, data, n);
    if (n & 1) { BYTE z = 0; buf_append(b, &z, 1); }
}

static void write_file_bytes(const char *path, const void *data, DWORD n) {
    HANDLE h = CreateFileA(path, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (h != INVALID_HANDLE_VALUE) {
        DWORD w = 0;
        WriteFile(h, data, n, &w, NULL);
        CloseHandle(h);
    }
}

/* Write a tiny uncompressed 16x16 24-bit AVI with `nframes` at `fps` fps, optionally with 22050Hz 8-bit mono PCM. */
static void make_avi(const char *path, DWORD fps, DWORD nframes, BOOL with_audio) {
    static BYTE storage[65536];
    static BYTE hdrl[1024];
    static BYTE movi[32768];
    static BYTE idx1[1024];
    Buf b = {storage, 0, sizeof(storage)};
    Buf hb = {hdrl, 0, sizeof(hdrl)};
    Buf mb = {movi, 0, sizeof(movi)};
    Buf ib = {idx1, 0, sizeof(idx1)};
    BYTE avih[56];
    BYTE strh_v[56];
    BYTE bih[40];
    static BYTE strl_v[256];
    Buf sv = {strl_v, 0, sizeof(strl_v)};
    BYTE frame[16 * 16 * 3];
    DWORD i;

    zero(avih, sizeof(avih));
    put32le(avih + 0, 1000000 / fps); /* dwMicroSecPerFrame */
    put32le(avih + 12, 0x10);         /* AVIF_HASINDEX */
    put32le(avih + 16, nframes);      /* dwTotalFrames */
    put32le(avih + 24, with_audio ? 2 : 1); /* dwStreams */
    put32le(avih + 32, 16);           /* dwWidth */
    put32le(avih + 36, 16);           /* dwHeight */

    zero(strh_v, sizeof(strh_v));
    memcpy(strh_v + 0, "vids", 4);
    put32le(strh_v + 20, 1);          /* dwScale */
    put32le(strh_v + 24, fps);        /* dwRate */
    put32le(strh_v + 32, nframes);    /* dwLength */
    put32le(strh_v + 36, sizeof(frame));

    zero(bih, sizeof(bih));
    put32le(bih + 0, 40);
    put32le(bih + 4, 16);
    put32le(bih + 8, 16);
    put16le(bih + 12, 1);
    put16le(bih + 14, 24);
    put32le(bih + 20, sizeof(frame));

    buf_append(&sv, "strl", 4);
    buf_chunk(&sv, "strh", strh_v, sizeof(strh_v));
    buf_chunk(&sv, "strf", bih, sizeof(bih));

    buf_append(&hb, "hdrl", 4);
    buf_chunk(&hb, "avih", avih, sizeof(avih));
    buf_chunk(&hb, "LIST", sv.buf, sv.len);

    if (with_audio) {
        BYTE strh_a[56];
        BYTE wfx[18];
        static BYTE strl_a[256];
        Buf sa = {strl_a, 0, sizeof(strl_a)};
        DWORD aud_bytes = (22050 * nframes) / fps;
        zero(strh_a, sizeof(strh_a));
        memcpy(strh_a + 0, "auds", 4);
        put32le(strh_a + 20, 1);      /* dwScale */
        put32le(strh_a + 24, 22050);  /* dwRate */
        put32le(strh_a + 32, aud_bytes);
        put32le(strh_a + 44, 1);      /* dwSampleSize */

        zero(wfx, sizeof(wfx));
        put16le(wfx + 0, 1);          /* PCM */
        put16le(wfx + 2, 1);          /* mono */
        put32le(wfx + 4, 22050);      /* nSamplesPerSec */
        put32le(wfx + 8, 22050);      /* nAvgBytesPerSec */
        put16le(wfx + 12, 1);         /* nBlockAlign */
        put16le(wfx + 14, 8);         /* wBitsPerSample */

        buf_append(&sa, "strl", 4);
        buf_chunk(&sa, "strh", strh_a, sizeof(strh_a));
        buf_chunk(&sa, "strf", wfx, sizeof(wfx));
        buf_chunk(&hb, "LIST", sa.buf, sa.len);
    }

    buf_append(&mb, "movi", 4);
    fill(frame, sizeof(frame), 0x80);
    for (i = 0; i < nframes; i++) {
        DWORD off = mb.len;
        buf_chunk(&mb, "00db", frame, sizeof(frame));
        buf_append(&ib, "00db", 4);
        buf_u32(&ib, 0x10);
        buf_u32(&ib, off);
        buf_u32(&ib, sizeof(frame));
    }
    if (with_audio) {
        static BYTE pcm[12000];
        DWORD aud_bytes = (22050 * nframes) / fps;
        DWORD off = mb.len;
        fill(pcm, aud_bytes, 0x80);
        buf_chunk(&mb, "01wb", pcm, aud_bytes);
        buf_append(&ib, "01wb", 4);
        buf_u32(&ib, 0x10);
        buf_u32(&ib, off);
        buf_u32(&ib, aud_bytes);
    }

    buf_append(&b, "RIFF", 4);
    buf_u32(&b, 0); /* patched below */
    buf_append(&b, "AVI ", 4);
    buf_chunk(&b, "LIST", hb.buf, hb.len);
    buf_chunk(&b, "LIST", mb.buf, mb.len);
    buf_chunk(&b, "idx1", ib.buf, ib.len);
    put32le(b.buf + 4, b.len - 8);
    write_file_bytes(path, b.buf, b.len);
}

static void make_wav(const char *path) {
    static BYTE wav[12000];
    DWORD data_len = 11025; /* 0.5 s at 22050 Hz 8-bit mono */
    Buf b = {wav, 0, sizeof(wav)};
    BYTE fmt[16];
    static BYTE pcm[11025];
    zero(fmt, sizeof(fmt));
    put16le(fmt + 0, 1);
    put16le(fmt + 2, 1);
    put32le(fmt + 4, 22050);
    put32le(fmt + 8, 22050);
    put16le(fmt + 12, 1);
    put16le(fmt + 14, 8);
    fill(pcm, data_len, 0x80);
    buf_append(&b, "RIFF", 4);
    buf_u32(&b, 0);
    buf_append(&b, "WAVE", 4);
    buf_chunk(&b, "fmt ", fmt, sizeof(fmt));
    buf_chunk(&b, "data", pcm, data_len);
    put32le(b.buf + 4, b.len - 8);
    write_file_bytes(path, b.buf, b.len);
}

typedef struct Control Control;
typedef struct {
    HRESULT(WINAPI *QueryInterface)(Control *, const GUID *, void **);
    ULONG(WINAPI *AddRef)(Control *);
    ULONG(WINAPI *Release)(Control *);
    void *dispatch[4];
    HRESULT(WINAPI *Run)(Control *);
    HRESULT(WINAPI *Pause)(Control *);
    HRESULT(WINAPI *Stop)(Control *);
    HRESULT(WINAPI *GetState)(Control *, LONG, LONG *);
    HRESULT(WINAPI *RenderFile)(Control *, BSTR);
    void *more[3];
    HRESULT(WINAPI *StopWhenReady)(Control *);
} ControlVtbl;
struct Control {
    ControlVtbl *v;
};

typedef struct Event Event;
typedef struct {
    void *unknown[3];
    void *dispatch[4];
    void *GetEventHandle;
    HRESULT(WINAPI *GetEvent)(Event *, LONG *, LONG *, LONG *, LONG);
    HRESULT(WINAPI *WaitForCompletion)(Event *, LONG, LONG *);
} EventVtbl;
struct Event {
    EventVtbl *v;
};

static const GUID graph_id = {0xe436ebb3, 0x524f, 0x11ce, {0x9f, 0x53, 0, 0x20, 0xaf, 0x0b, 0xa7, 0x70}};
static const GUID control_id = {0x56a868b1, 0x0ad4, 0x11ce, {0xb0, 0x3a, 0, 0x20, 0xaf, 0x0b, 0xa7, 0x70}};
static const GUID event_id = {0x56a868b6, 0x0ad4, 0x11ce, {0xb0, 0x3a, 0, 0x20, 0xaf, 0x0b, 0xa7, 0x70}};

static const GUID position_id = {0x56a868b2, 0x0ad4, 0x11ce, {0xb0, 0x3a, 0, 0x20, 0xaf, 0x0b, 0xa7, 0x70}};

/* IMediaPosition, up to what the probe calls. */
typedef struct Position Position;
typedef struct {
    HRESULT(STDMETHODCALLTYPE *QueryInterface)(Position *, REFIID, void **);
    ULONG(STDMETHODCALLTYPE *AddRef)(Position *);
    ULONG(STDMETHODCALLTYPE *Release)(Position *);
    void *dispatch[4];
    HRESULT(STDMETHODCALLTYPE *get_Duration)(Position *, double *);
    HRESULT(STDMETHODCALLTYPE *put_CurrentPosition)(Position *, double);
} PositionVtbl;
struct Position {
    PositionVtbl *v;
};

static Control *c;
static Event *e;

static void pump(DWORD ms)
{
    DWORD start = GetTickCount();
    MSG m;
    do {
        while (PeekMessage(&m, 0, 0, 0, PM_REMOVE))
            DispatchMessage(&m);
        Sleep(5);
    } while (GetTickCount() - start < ms);
}

/* Each step: R run, P pause, S stop, W stop when ready, 0 the state now,
   2 the state after up to 2 seconds, 1 after up to a millisecond, i when
   it is over, however long that takes, p half a second of messages, s
   half a second of sleep, m, n and u 1, 10 and 40 ms of it, e the position set to the end, c waits for the
   end, E runs to 5 events. A state with a wait has the milliseconds that
   the call took. */
static void steps(const char *name, const char *file, const char *what)
{
    WCHAR w[64];
    BSTR b;
    HRESULT hr = CoCreateInstance(&graph_id, 0, CLSCTX_INPROC_SERVER, &control_id, (void **)&c);
    if (!hr)
        hr = c->v->QueryInterface(c, &event_id, (void **)&e);
    fprintf(out, "%s: graph %08lX", name, hr);
    if (hr)
        return;
    if (file) {
        MultiByteToWideChar(CP_ACP, 0, file, -1, w, 64);
        b = SysAllocString(w);
        fprintf(out, ", file %08lX", c->v->RenderFile(c, b));
        SysFreeString(b);
    }
    for (; *what; ++what) {
        LONG state = -1, code = -1, p1, p2;
        switch (*what) {
        case 'R': fprintf(out, ", run %08lX", c->v->Run(c)); break;
        case 'P': fprintf(out, ", pause %08lX", c->v->Pause(c)); break;
        case 'S': fprintf(out, ", stop %08lX", c->v->Stop(c)); break;
        case 'W': fprintf(out, ", stop when ready %08lX", c->v->StopWhenReady(c)); break;
        case 'p': pump(500); fprintf(out, ", 0.5 s"); break;
        case 's': Sleep(500); fprintf(out, ", slept"); break;
        case 'm': case 'n': case 'u':
            p1 = GetTickCount();
            Sleep(*what == 'm' ? 1 : *what == 'n' ? 10 : 40);
            fprintf(out, ", slept %ld ms", GetTickCount() - p1);
            break;
        case 'e': {
            Position *p;
            double d = 0;
            hr = c->v->QueryInterface(c, &position_id, (void **)&p);
            if (!hr) {
                p->v->get_Duration(p, &d);
                hr = p->v->put_CurrentPosition(p, d);
                p->v->Release(p);
            }
            fprintf(out, ", to the end %08lX", hr);
            break;
        }
        case 'c':
            hr = e->v->WaitForCompletion(e, 8000, &code);
            fprintf(out, ", end %08lX %ld", hr, code);
            break;
        case 'E':
            while (!(hr = e->v->GetEvent(e, &code, &p1, &p2, 200)))
                fprintf(out, ", event %lX", code);
            fprintf(out, ", no event %08lX", hr);
            break;
        default:
            p1 = GetTickCount();
            hr = c->v->GetState(c, *what == '0' ? 0 : *what == '1' ? 1 : *what == 'i' ? INFINITE : 2000,
                                &state);
            p2 = GetTickCount();
            fprintf(out, ", state %08lX %ld", hr, state);
            if (*what != '0')
                fprintf(out, " (%ld ms)", p2 - p1);
        }
        fflush(out);
    }
    fprintf(out, "\n");
    c->v->Stop(c);
    ((IUnknown *)e)->lpVtbl->Release((IUnknown *)e);
    c->v->Release(c);
    pump(100);
}

/* Ends the program if a call never comes back. */
static DWORD WINAPI watch(void *arg)
{
    Sleep(240000);
    fprintf(out, ", hung\ndone\n");
    fclose(out);
    ExitProcess(1);
    return 0;
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR line, int show)
{
    static const char *plans[] = {
        "0R0", "0R2", "0R2R", "0R2p0P0P2R0", "0P0", "0P2P0R0", "0P2pR0S0", "0P2R2S0R0", "0PR0", "0RP0",
        "0RS0", "0PS02", "0W0", "0R2pW0", "0R2c0R0", "0R2c0P0R0", "0RE", "0R2cS0R0", "0PpR", "0Pp0R",
        "RR0", "PP0", "PW0", "RW0", "WW0", "P1", "R1", "P2W0", "P0PP0PP0PP2", "Pi0", "Ri0",
        "Rs0P0", "Ps0R0", "R2P0", "R20P0", "R1R0", "W20", "W1", "Wp0", "WR0", "RsR0", "eR0E", "eR0pP0",
        "0P2R2S0R0", "0P2R2S0R0", "0R2cS0R0", "0R2cS0R0",
        "R0R0", "R0P0", "RmR0", "RnR0", "RuR0", "RmP0", "RnP0", "RuP0", "PmP0", "PnP0", "PuP0", "PmR0", "PnR0",
        "Rm0", "Rn0", "Ru0", "Pm0", "Pn0", "Pu0", "R2W0", "RnW0", "eRc0R0", "eRcE0", "P2S0R0R0", "R2S0RnR0"};
    static const char *files[][2] = {{"film", "C:\\FILM.AVI"}, {"film with sound", "C:\\SOUNDFLM.AVI"},
                                     {"sound", "C:\\TONE.WAV"}, {"no file", 0}};
    DWORD f;
    int i;
    char name[60];
    out = fopen("C:\\DSRUN.LOG", "w");
    CoInitialize(0);
    CreateThread(0, 0, watch, 0, 0, &f);
    make_avi("C:\\FILM.AVI", 10, 30, FALSE);
    make_avi("C:\\SOUNDFLM.AVI", 10, 5, TRUE);
    make_wav("C:\\TONE.WAV");
    for (f = 0; f < 4; ++f)
        for (i = 0; i < sizeof plans / sizeof *plans; ++i) {
            if (!files[f][1] && strpbrk(plans[i], "ceE"))
                continue;
            sprintf(name, "%s %s", files[f][0], plans[i]);
            steps(name, files[f][1], plans[i]);
        }
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
