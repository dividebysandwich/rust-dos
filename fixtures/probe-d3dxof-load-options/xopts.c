/* D3DXOF probe (C2): which bits of IDirectXFile::CreateEnumObject's load
 * options Windows 98 SE's D3DXOF reads. Each source (a file, a resource
 * of this program, memory) is opened with its own option, with the bits
 * above the low 4 set, and with other sources' bits added. A windowed
 * program with no window, no C runtime; its log is C:\XOPTS\XOPTS.TXT,
 * flushed after each line, ending with "done". */
#define COBJMACROS
#include <windows.h>
#include <initguid.h>
#include <dxfile.h>
#include <stdarg.h>

static HANDLE out;

void *memset(void *d, int c, unsigned n)
{
    char *p = d;
    while (n--)
        *p++ = (char)c;
    return d;
}

static void say(const char *text, ...)
{
    char line[512];
    va_list args;
    DWORD n;

    va_start(args, text);
    n = wvsprintfA(line, text, args);
    va_end(args);
    line[n++] = '\r';
    line[n++] = '\n';
    WriteFile(out, line, n, &n, NULL);
    FlushFileBuffers(out);
}

static char templates[] = "xof 0302txt 0064\n"
                          "template ProbeLeaf {\n"
                          "<5B3F7C2E-1D44-4A8B-9E21-6C0D3A5F8B11>\n"
                          "DWORD value;\n"
                          "}\n";
static char model[] = "xof 0302txt 0064\nProbeLeaf FromMemory { 3; }\n";

/* Opens the source with the options and reads its first object's name. */
static void open_with(IDirectXFile *x, const char *what, void *source, DWORD options)
{
    IDirectXFileEnumObject *e = (IDirectXFileEnumObject *)1;
    IDirectXFileData *data = NULL;
    char name[64];
    DWORD size = sizeof name;
    HRESULT hr;

    hr = IDirectXFile_CreateEnumObject(x, source, options, &e);
    if (FAILED(hr)) {
        say("  %s, options %08lX: %08lX, enumerator %s", what, options, hr,
            e == NULL ? "NULL" : e == (void *)1 ? "untouched" : "set");
        return;
    }
    hr = IDirectXFileEnumObject_GetNextDataObject(e, &data);
    name[0] = 0;
    if (SUCCEEDED(hr) && data) {
        IDirectXFileData_GetName(data, name, &size);
        IDirectXFileData_Release(data);
    }
    say("  %s, options %08lX: 0, first object %08lX \"%s\"", what, options, hr, name);
    IDirectXFileEnumObject_Release(e);
}

void start(void)
{
    HRESULT(WINAPI * create)(IDirectXFile **);
    IDirectXFile *x = NULL;
    DXFILELOADMEMORY memory;
    DXFILELOADRESOURCE resource;
    HMODULE dll;
    HANDLE f;
    DWORD n;
    static char file_text[] = "xof 0302txt 0064\nProbeLeaf FromFile { 3; }\n";
    static const DWORD high = 0xFFFFFFF0;

    CreateDirectoryA("C:\\XOPTS", NULL);
    out = CreateFileA("C:\\XOPTS\\XOPTS.TXT", GENERIC_WRITE, FILE_SHARE_READ, NULL,
                      CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (out == INVALID_HANDLE_VALUE)
        ExitProcess(1);
    f = CreateFileA("C:\\XOPTS\\PROBE.X", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS,
                    FILE_ATTRIBUTE_NORMAL, NULL);
    WriteFile(f, file_text, sizeof file_text - 1, &n, NULL);
    CloseHandle(f);

    dll = LoadLibraryA("d3dxof.dll");
    create = dll ? (void *)GetProcAddress(dll, "DirectXFileCreate") : NULL;
    if (!create || FAILED(create(&x)) || !x) {
        say("no DirectXFileCreate");
        goto end;
    }
    say("RegisterTemplates: %08lX",
        IDirectXFile_RegisterTemplates(x, templates, sizeof templates - 1));

    memory.lpMemory = model;
    memory.dSize = sizeof model - 1;
    resource.hModule = GetModuleHandleA(NULL);
    resource.lpName = MAKEINTRESOURCEA(300);
    resource.lpType = (LPCSTR)RT_RCDATA;

    say("From a file (C:\\XOPTS\\PROBE.X):");
    open_with(x, "file", "C:\\XOPTS\\PROBE.X", DXFILELOAD_FROMFILE);
    open_with(x, "file", "C:\\XOPTS\\PROBE.X", high | DXFILELOAD_FROMFILE);
    open_with(x, "file", "C:\\XOPTS\\PROBE.X", 0x10);
    say("From a resource of this program (RCDATA 300):");
    open_with(x, "resource", &resource, DXFILELOAD_FROMRESOURCE);
    open_with(x, "resource", &resource, high | DXFILELOAD_FROMRESOURCE);
    open_with(x, "resource", &resource, 0x10 | DXFILELOAD_FROMRESOURCE);
    open_with(x, "resource", &resource, DXFILELOAD_FROMRESOURCE | DXFILELOAD_FROMMEMORY);
    say("From memory:");
    open_with(x, "memory", &memory, DXFILELOAD_FROMMEMORY);
    open_with(x, "memory", &memory, high | DXFILELOAD_FROMMEMORY);
    open_with(x, "memory", &memory, 0x10 | DXFILELOAD_FROMMEMORY);
    open_with(x, "memory", &memory, DXFILELOAD_FROMMEMORY | DXFILELOAD_FROMRESOURCE);
    open_with(x, "memory", &memory, DXFILELOAD_FROMMEMORY | DXFILELOAD_FROMSTREAM);
    open_with(x, "memory", &memory, 0x7);
    IDirectXFile_Release(x);
end:
    say("done");
    CloseHandle(out);
    ExitProcess(0);
}
