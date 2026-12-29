#include <windows.h>
#include <ole2.h>
#include <stdio.h>
#include <string.h>

typedef struct {
    IStreamVtbl FAR *methods;
    ULONG delivered;
    HRESULT result;
    BOOL report_count;
} ProbeStream;

static FILE *log_file;
static CLSID output;
static const unsigned char bytes[16] = {
    0x78, 0x56, 0x34, 0x12, 0xBC, 0x9A, 0xF0, 0xDE,
    0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88
};

static HRESULT STDMETHODCALLTYPE __loadds read_bytes(IStream FAR *self, void HUGEP *data,
                                           ULONG size, ULONG FAR *read)
{
    ProbeStream FAR *stream = (ProbeStream FAR *)self;
    ULONG i;
    int unchanged = TRUE;
    for (i = 0; i < sizeof(output); ++i)
        if (((unsigned char *)&output)[i] != 0xCC)
            unchanged = FALSE;
    fprintf(log_file, " read requested=%lu counted=%d same_output=%d unchanged=%d\n",
            size, read != NULL, data == (void FAR *)&output, unchanged);
    for (i = 0; i < stream->delivered && i < size; ++i)
        ((unsigned char FAR *)data)[i] = bytes[i];
    if (read && stream->report_count)
        *read = stream->delivered;
    return stream->result;
}

static HRESULT STDMETHODCALLTYPE __loadds query_stream(
    IStream FAR *self, REFIID iid, void FAR * FAR *out)
{
    fprintf(log_file, " query iid=%08lX\n", iid->Data1);
    if (iid->Data1 != 0 && iid->Data1 != 0xC) {
        *out = NULL;
        return (HRESULT)0x80004002UL;
    }
    *out = self;
    return S_OK;
}

static ULONG STDMETHODCALLTYPE __loadds retain_stream(IStream FAR *self)
{
    fputs(" addref\n", log_file);
    return 2;
}

static ULONG STDMETHODCALLTYPE __loadds release_stream(IStream FAR *self)
{
    fputs(" release\n", log_file);
    return 1;
}

#ifndef CUSTOM_ONLY
static void probe_memory(ULONG size)
{
    HGLOBAL memory = GlobalAlloc(GMEM_MOVEABLE, size);
    unsigned char FAR *buffer = GlobalLock(memory);
    IStream FAR *stream = NULL;
    HRESULT hr;
    ULONG i;
    for (i = 0; i < size; ++i)
        buffer[i] = bytes[i];
    GlobalUnlock(memory);
    hr = CreateStreamOnHGlobal(memory, TRUE, &stream);
    fprintf(log_file, "memory stream size=%lu created=%08lX\n", size, hr);
    if (stream) {
        ULARGE_INTEGER length;
        length.LowPart = size;
        length.HighPart = 0;
        fprintf(log_file, " setsize=%08lX\n", stream->lpVtbl->SetSize(stream, length));
        memset(&output, 0xCC, sizeof(output));
        hr = ReadClassStm(stream, &output);
        fprintf(log_file, " result=%08lX data=", hr);
        for (i = 0; i < sizeof(output); ++i)
            fprintf(log_file, "%02X", ((unsigned char *)&output)[i]);
        fputc('\n', log_file);
        stream->lpVtbl->Release(stream);
    } else {
        GlobalFree(memory);
    }
}

#endif

static IStreamVtbl methods = {
    query_stream, retain_stream, release_stream, read_bytes
};

static void probe(const char *label, ULONG delivered, HRESULT result,
                  BOOL report_count)
{
    static ProbeStream stream;
    HRESULT hr;
    unsigned int i;
    stream.methods = &methods;
    stream.delivered = delivered;
    stream.result = result;
    stream.report_count = report_count;
    memset(&output, 0xCC, sizeof(output));
    fprintf(log_file, "%s\n", label);
    hr = ReadClassStm((IStream FAR *)&stream, &output);
    fprintf(log_file, " result=%08lX data=", hr);
    for (i = 0; i < sizeof(output); ++i)
        fprintf(log_file, "%02X", ((unsigned char *)&output)[i]);
    fputc('\n', log_file);
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    IMessageFilter FAR *filter = NULL;
    log_file = fopen("C:\\PRB\\CLSSTM.TXT", "w");
    if (!log_file)
        return 1;
    probe("before COM initialize", 16, S_OK, TRUE);
    fprintf(log_file, "CoRegisterMessageFilter=%08lX\n", CoRegisterMessageFilter(NULL, &filter));
    probe("after setting message filter", 16, S_OK, TRUE);
    fprintf(log_file, "CoInitialize=%08lX\n", CoInitialize(NULL));
    CoUninitialize();
    probe("after initial teardown", 16, S_OK, TRUE);
    fprintf(log_file, "CoInitialize=%08lX\n", CoInitialize(NULL));
#ifndef CUSTOM_ONLY
    probe_memory(16);
    probe_memory(7);
#endif
    probe("full success", 16, S_OK, TRUE);
    probe("short success", 7, S_OK, TRUE);
    probe("short S_FALSE", 7, (HRESULT)S_FALSE, TRUE);
    probe("full S_FALSE", 16, (HRESULT)S_FALSE, TRUE);
    probe("read failure", 5, (HRESULT)0x80004005UL, TRUE);
    probe("stream E_NOTIMPL32", 5, (HRESULT)0x80004001UL, TRUE);
    probe("stream E_NOINTERFACE32", 5, (HRESULT)0x80004002UL, TRUE);
    probe("stream E_POINTER32", 5, (HRESULT)0x80004003UL, TRUE);
    probe("stream E_ABORT32", 5, (HRESULT)0x80004004UL, TRUE);
    probe("stream E_OUTOFMEMORY32", 5, (HRESULT)0x8007000EUL, TRUE);
    probe("stream E_INVALIDARG32", 5, (HRESULT)0x80070057UL, TRUE);
    probe("stream E_ACCESSDENIED32", 5, (HRESULT)0x80070005UL, TRUE);
    probe("stream E_HANDLE32", 5, (HRESULT)0x80070006UL, TRUE);
    probe("stream read fault", 5, (HRESULT)0x8003001EUL, TRUE);
    probe("stream invalid argument", 5, (HRESULT)0x80000003UL, TRUE);
    probe("arbitrary stream failure", 5, (HRESULT)0x81234567UL, TRUE);
    probe("unreported count", 16, S_OK, FALSE);
    probe("overreported count", 17, S_OK, TRUE);
    probe("unusual success", 16, (HRESULT)2, TRUE);
    probe("full failure", 16, (HRESULT)0x80004005UL, TRUE);
    probe("unexpected failure", 16, (HRESULT)0x8000FFFFUL, TRUE);
    memset(&output, 0xCC, sizeof(output));
    fprintf(log_file, "null stream result=%08lX", ReadClassStm(NULL, &output));
    fprintf(log_file, " output=%02X\n", ((unsigned char *)&output)[0]);
    methods.QueryInterface = NULL;
    probe("missing QueryInterface", 16, S_OK, TRUE);
    methods.QueryInterface = query_stream;
    CoUninitialize();
    probe("after COM uninitialize", 16, S_OK, TRUE);
    {
        static ProbeStream stream;
        stream.methods = &methods;
        stream.delivered = 16;
        stream.result = S_OK;
        stream.report_count = TRUE;
        fprintf(log_file, "null output result=%08lX\n",
                ReadClassStm((IStream FAR *)&stream, NULL));
    }
    fputs("done\n", log_file);
    fclose(log_file);
    return 0;
}
