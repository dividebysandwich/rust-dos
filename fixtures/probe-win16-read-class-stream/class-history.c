#include <windows.h>
#include <ole2.h>
#include <stdio.h>
#include <string.h>

static const unsigned char marker[16] = {
    0x78, 0x56, 0x34, 0x12, 0xBC, 0x9A, 0xF0, 0xDE,
    0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88
};
static CLSID output;
static BOOL output_unchanged_after_write;

static HRESULT STDMETHODCALLTYPE __loadds query(
    IStream FAR *self, REFIID iid, void FAR * FAR *out)
{
    (void)iid;
    *out = self;
    return S_OK;
}

static ULONG STDMETHODCALLTYPE retain(IStream FAR *self)
{
    (void)self;
    return 2;
}

static ULONG STDMETHODCALLTYPE release(IStream FAR *self)
{
    (void)self;
    return 1;
}

static HRESULT STDMETHODCALLTYPE __loadds read_bytes(
    IStream FAR *self, void HUGEP *data, ULONG size, ULONG FAR *read)
{
    const unsigned char *caller = (const unsigned char *)&output;
    unsigned i;
    (void)self;
    if (size != 16 || read == NULL)
        return (HRESULT)0x80000003UL;
    for (i = 0; i < sizeof(marker); ++i)
        ((unsigned char FAR *)data)[i] = marker[i];
    output_unchanged_after_write = TRUE;
    for (i = 0; i < sizeof(output); ++i) {
        if (caller[i] != 0xCC)
            output_unchanged_after_write = FALSE;
    }
    *read = size;
    return S_OK;
}

static IStreamVtbl methods = {query, retain, release, read_bytes};
static IStream stream = {&methods};

static void record(const char *label, HRESULT hr, BOOL wrote)
{
    FILE *log = fopen("C:\\CLSHIST.TXT", "a");
    if (log) {
        fprintf(log, "%s hr=%08lX data=%d unchanged_after_write=%d\n",
                label, hr, wrote, output_unchanged_after_write);
        fclose(log);
    }
}

static void probe(const char *label, IStream FAR *in, CLSID FAR *out)
{
    static const unsigned char zero[16] = {0};
    HRESULT hr;
    BOOL wrote;
    memset(&output, 0xCC, sizeof(output));
    output_unchanged_after_write = FALSE;
    hr = ReadClassStm(in, out);
    wrote = memcmp(&output, in ? marker : zero, sizeof(output)) == 0;
    record(label, hr, wrote);
}

int PASCAL WinMain(HINSTANCE owner, HINSTANCE previous, LPSTR cmd, int show)
{
    MSG message;
    (void)owner;
    (void)previous;
    (void)show;
    if (strncmp(cmd, "child", 5) == 0) {
        probe("child before initialization", &stream, &output);
        record("child OleInitialize", OleInitialize(NULL), FALSE);
        probe("child null stream", NULL, &output);
        OleUninitialize();
        probe("child after OleUninitialize", &stream, &output);
        record("done", S_OK, FALSE);
        return 0;
    }
    probe("owner before initialization", &stream, &output);
    probe("owner null output before initialization", &stream, NULL);
    record("owner OleInitialize", OleInitialize(NULL), FALSE);
    probe("owner after OleInitialize", &stream, &output);
    OleUninitialize();
    probe("owner after OleUninitialize", &stream, &output);
    if (WinExec("D:\\CLSCHILD.EXE child", SW_SHOWNORMAL) < 32)
        return 2;
    while (GetMessage(&message, NULL, 0, 0)) {
        TranslateMessage(&message);
        DispatchMessage(&message);
    }
    return 0;
}
