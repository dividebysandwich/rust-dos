/* SATRUST.EXE: what Windows 98 SE's WINTRUST.DLL gives for
   WinVerifyTrust as DirectX 9.0c's DSETUP32.DLL calls it before it opens
   each of its cabinets (#2830): no window (INVALID_HANDLE_VALUE),
   WINTRUST_ACTION_GENERIC_VERIFY_V2, no UI, no revocation check, a file
   by its path. guest_probe.py puts two signed cabinets and a signed
   program of DirectX 9.0c's redistributable in C:\SATRUST (README.md);
   the probe makes copies of them with one byte changed and writes its
   own unsigned cabinet and a text file. Logs the result and the last
   error for each, for its own unsigned program, a file that isn't there
   and an unknown action, to C:\SATRUST\SATRUST.TXT. Built without the C
   runtime (build.cmd). */
#include <windows.h>
#include <wintrust.h>
#include <softpub.h>

static HANDLE log;

static void put(const char *fmt, ...)
{
    char line[1024];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    SetFilePointer(log, 0, 0, FILE_END);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static void zero(void *p, int n)
{
    char *c = p;
    while (n--)
        *c++ = 0;
}

/* A copy of `from` at `to` with the byte at `at` changed. */
static void changed_copy(const char *from, const char *to, DWORD at)
{
    BYTE b;
    DWORD n;
    HANDLE h;
    CopyFileA(from, to, FALSE);
    SetFileAttributesA(to, FILE_ATTRIBUTE_NORMAL);
    h = CreateFileA(to, GENERIC_READ | GENERIC_WRITE, 0, 0, OPEN_EXISTING, 0, 0);
    SetFilePointer(h, at, 0, FILE_BEGIN);
    ReadFile(h, &b, 1, &n, 0);
    b ^= 0x5A;
    SetFilePointer(h, at, 0, FILE_BEGIN);
    WriteFile(h, &b, 1, &n, 0);
    CloseHandle(h);
}

static void verify(const char *path, GUID *action)
{
    WCHAR wide[MAX_PATH];
    WINTRUST_FILE_INFO file;
    WINTRUST_DATA data;
    LONG r;
    MultiByteToWideChar(CP_ACP, 0, path, -1, wide, MAX_PATH);
    zero(&file, sizeof file);
    file.cbStruct = 0x10;
    file.pcwszFilePath = wide;
    zero(&data, sizeof data);
    data.cbStruct = 0x30;
    data.dwUIChoice = WTD_UI_NONE;
    data.fdwRevocationChecks = WTD_REVOKE_NONE;
    data.dwUnionChoice = WTD_CHOICE_FILE;
    data.pFile = &file;
    SetLastError(77);
    r = WinVerifyTrust(INVALID_HANDLE_VALUE, action, &data);
    put("%s: %08lx, error %lx\r\n", path, r, GetLastError());
}

/* A copy of `from` at `to` with `n` bytes of its own appended. */
static void appended_copy(const char *from, const char *to, DWORD n)
{
    DWORD w;
    HANDLE h;
    CopyFileA(from, to, FALSE);
    SetFileAttributesA(to, FILE_ATTRIBUTE_NORMAL);
    h = CreateFileA(to, GENERIC_WRITE, 0, 0, OPEN_EXISTING, 0, 0);
    SetFilePointer(h, 0, 0, FILE_END);
    WriteFile(h, "appended by the probe...", n, &w, 0);
    CloseHandle(h);
}

/* WinVerifyTrust with no data, or with a file choice and no file. */
static void verify_raw(const char *what, GUID *action, int data_too)
{
    WINTRUST_DATA data;
    LONG r;
    zero(&data, sizeof data);
    data.cbStruct = 0x30;
    data.dwUIChoice = WTD_UI_NONE;
    data.dwUnionChoice = WTD_CHOICE_FILE;
    SetLastError(77);
    r = WinVerifyTrust(INVALID_HANDLE_VALUE, action, data_too ? &data : 0);
    put("%s: %08lx, error %lx\r\n", what, r, GetLastError());
}

static void write_bytes(const char *path, const char *data, DWORD n)
{
    DWORD w;
    HANDLE h = CreateFileA(path, GENERIC_WRITE, 0, 0, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, 0);
    WriteFile(h, data, n, &w, 0);
    CloseHandle(h);
}

/* A cabinet without a signature: SMALL.TXT stored, made with makecab.exe
   from the probe's own text (probe-setupapi-cabinet's mkcab.py). */
static const unsigned char stored_cab[106] = {
    0x4d, 0x53, 0x43, 0x46, 0x00, 0x00, 0x00, 0x00, 0x6a, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x2c, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00,
    0xa7, 0x02, 0x00, 0x00, 0x46, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x1c, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x92, 0x5d, 0x12, 0x8b, 0x20, 0x00, 0x53, 0x4d, 0x41, 0x4c,
    0x4c, 0x2e, 0x54, 0x58, 0x54, 0x00, 0x0d, 0x2b, 0x01, 0x06, 0x1c, 0x00, 0x1c, 0x00, 0x41, 0x20,
    0x73, 0x6d, 0x61, 0x6c, 0x6c, 0x20, 0x66, 0x69, 0x6c, 0x65, 0x20, 0x69, 0x6e, 0x20, 0x61, 0x20,
    0x63, 0x61, 0x62, 0x69, 0x6e, 0x65, 0x74, 0x2e, 0x0d, 0x0a,
};

void start(void)
{
    static GUID v2 = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    static GUID unknown = {0x12345678, 0x1234, 0x1234, {1, 2, 3, 4, 5, 6, 7, 8}};
    log = CreateFileA("C:\\SATRUST\\SATRUST.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, 0);
    write_bytes("C:\\SATRUST\\PLAIN.CAB", (const char *)stored_cab, sizeof stored_cab);
    write_bytes("C:\\SATRUST\\TEXT.TXT", "text\r\n", 6);
    changed_copy("C:\\SATRUST\\SIGNED.CAB", "C:\\SATRUST\\BAD.CAB", 0x2000);
    changed_copy("C:\\SATRUST\\SIGNED.EXE", "C:\\SATRUST\\BAD.EXE", 0x1200);
    verify("C:\\SATRUST\\SIGNED.CAB", &v2);
    verify("C:\\SATRUST\\BIG.CAB", &v2);
    verify("C:\\SATRUST\\BAD.CAB", &v2);
    verify("C:\\SATRUST\\PLAIN.CAB", &v2);
    verify("C:\\SATRUST\\SIGNED.EXE", &v2);
    verify("C:\\SATRUST\\BAD.EXE", &v2);
    verify("C:\\SATRUST\\SATRUST.EXE", &v2);
    verify("C:\\SATRUST\\TEXT.TXT", &v2);
    verify("C:\\SATRUST\\MISSING.CAB", &v2);
    verify("C:\\SATRUST\\SIGNED.CAB", &unknown);

    /* Which parts of a cabinet and a program the digest covers: bytes of
       the cabinet's header (its first reserved field at 4, iCabinet at
       22h, cbCFHeader at 24h, a byte of the header's reserve area at
       38h), of the program's (its checksum, a byte of the PE header),
       and bytes appended after the signature. */
    changed_copy("C:\\SATRUST\\SIGNED.CAB", "C:\\SATRUST\\CAB04.CAB", 4);
    changed_copy("C:\\SATRUST\\SIGNED.CAB", "C:\\SATRUST\\CAB22.CAB", 0x22);
    changed_copy("C:\\SATRUST\\SIGNED.CAB", "C:\\SATRUST\\CAB24.CAB", 0x24);
    changed_copy("C:\\SATRUST\\SIGNED.CAB", "C:\\SATRUST\\CAB38.CAB", 0x38);
    appended_copy("C:\\SATRUST\\SIGNED.CAB", "C:\\SATRUST\\CABAPP.CAB", 16);
    {
        /* The PE header's offset, from the program's MZ header. */
        DWORD pe = 0, n;
        HANDLE h = CreateFileA("C:\\SATRUST\\SIGNED.EXE", GENERIC_READ, FILE_SHARE_READ, 0,
                               OPEN_EXISTING, 0, 0);
        SetFilePointer(h, 0x3C, 0, FILE_BEGIN);
        ReadFile(h, &pe, 4, &n, 0);
        CloseHandle(h);
        changed_copy("C:\\SATRUST\\SIGNED.EXE", "C:\\SATRUST\\EXESUM.EXE", pe + 0x58);
        changed_copy("C:\\SATRUST\\SIGNED.EXE", "C:\\SATRUST\\EXEHDR.EXE", pe + 0x08);
    }
    appended_copy("C:\\SATRUST\\SIGNED.EXE", "C:\\SATRUST\\EXEAPP.EXE", 16);
    verify("C:\\SATRUST\\CAB04.CAB", &v2);
    verify("C:\\SATRUST\\CAB22.CAB", &v2);
    verify("C:\\SATRUST\\CAB24.CAB", &v2);
    verify("C:\\SATRUST\\CAB38.CAB", &v2);
    verify("C:\\SATRUST\\CABAPP.CAB", &v2);
    verify("C:\\SATRUST\\EXESUM.EXE", &v2);
    verify("C:\\SATRUST\\EXEHDR.EXE", &v2);
    verify("C:\\SATRUST\\EXEAPP.EXE", &v2);

    /* Whether the name or the content decides the form: the signed
       cabinet under another name, text under a cabinet's name; a DOS
       program's header without a PE header, and an empty file. */
    CopyFileA("C:\\SATRUST\\SIGNED.CAB", "C:\\SATRUST\\SIGNED.DAT", FALSE);
    write_bytes("C:\\SATRUST\\TEXT.CAB", "text\r\n", 6);
    {
        char mz[64];
        zero(mz, sizeof mz);
        mz[0] = 'M';
        mz[1] = 'Z';
        write_bytes("C:\\SATRUST\\DOS.EXE", mz, sizeof mz);
    }
    write_bytes("C:\\SATRUST\\EMPTY.CAB", "", 0);
    verify("C:\\SATRUST\\SIGNED.DAT", &v2);
    verify("C:\\SATRUST\\TEXT.CAB", &v2);
    verify("C:\\SATRUST\\DOS.EXE", &v2);
    verify("C:\\SATRUST\\EMPTY.CAB", &v2);

    /* Paths that aren't a file: a folder that isn't there, a folder. */
    verify("C:\\NOPE\\SIGNED.CAB", &v2);
    verify("C:\\SATRUST", &v2);

    /* A file choice without a file. With no data at all, or no action,
       Windows 98 SE's WinVerifyTrust didn't return to the probe. */
    verify_raw("no file", &v2, 1);

    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
