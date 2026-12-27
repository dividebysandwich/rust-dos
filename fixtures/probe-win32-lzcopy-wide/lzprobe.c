/* Probe the copy result and its file bytes on each side of the DOS
   write boundary. The source bytes and SZDD wrapper are synthetic. */
#include <windows.h>
#include <lzexpand.h>

#define SRC "C:\\LZPROBE\\SOURCE.DA_"
#define DST "C:\\LZPROBE\\RESULT.DAT"
#define LOG "C:\\LZPROBE\\RESULTS.TXT"

typedef LONG (WINAPI *copy_fn)(HFILE, HFILE);
typedef HFILE (WINAPI *lz_open_fn)(LPSTR, LPOFSTRUCT, WORD);
typedef void (WINAPI *lz_close_fn)(HFILE);
typedef LONG (WINAPI *lz_seek_fn)(HFILE, LONG, int);

static HANDLE log_file;
static unsigned char block[1152];

static unsigned char pattern(DWORD pos)
{
    return (unsigned char)(pos ^ (pos >> 7) ^ (pos >> 15));
}

static void put(const char *text, int len)
{
    DWORD written;
    WriteFile(log_file, text, len, &written, 0);
    FlushFileBuffers(log_file);
}

static int input(DWORD size, BOOL packed)
{
    static const char magic[] = "SZDD\x88\xf0\x27\x33" "At";
    DWORD pos = 0;
    HFILE out = _lcreat(SRC, 0);
    if (out == HFILE_ERROR)
        return 0;
    if (packed) {
        if (_lwrite(out, magic, 10) != 10 ||
            _lwrite(out, (const char *)&size, 4) != 4)
            return 0;
    }
    while (pos < size) {
        UINT used = 0;
        UINT i, n = size - pos < 1024 ? (UINT)(size - pos) : 1024;
        for (i = 0; i < n; ++i) {
            if (packed && i % 8 == 0)
                block[used++] = 0xff;
            block[used++] = pattern(pos++);
        }
        if (_lwrite(out, (const char *)block, used) != used)
            return 0;
    }
    return _lclose(out) != HFILE_ERROR;
}

static void verify(DWORD *size, int *correct)
{
    HANDLE f = CreateFileA(DST, GENERIC_READ, FILE_SHARE_READ, 0,
                           OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, 0);
    DWORD i, n, pos = 0;
    *size = (DWORD)-1;
    *correct = 0;
    if (f == INVALID_HANDLE_VALUE)
        return;
    *size = GetFileSize(f, 0);
    while (ReadFile(f, block, sizeof block, &n, 0) && n) {
        for (i = 0; i < n; ++i) {
            if (block[i] != pattern(pos++))
                goto close;
        }
    }
    *correct = pos == *size;
close:
    CloseHandle(f);
}

static void probe(HMODULE dll, const char *dll_name, const char *name)
{
    static const DWORD sizes[] = {0, 1, 65535, 65536, 65537};
    copy_fn copy = (copy_fn)GetProcAddress(dll, name);
    lz_open_fn lz_open = (lz_open_fn)GetProcAddress(dll, "LZOpenFileA");
    lz_close_fn lz_close = (lz_close_fn)GetProcAddress(dll, "LZClose");
    lz_seek_fn lz_seek = (lz_seek_fn)GetProcAddress(dll, "LZSeek");
    char line[162];
    DWORD size, out_size;
    int packed, valid, i, correct, len;
    HFILE src, dest;
    OFSTRUCT info;
    LONG result, source_pos;

    if (!copy || !lz_open || !lz_close || !lz_seek) {
        len = wsprintfA(line, "%s.%s unavailable\r\n", dll_name, name);
        put(line, len);
        return;
    }
    for (packed = 0; packed <= 1; ++packed) {
        for (i = 0; i < sizeof sizes / sizeof sizes[0]; ++i) {
            size = sizes[i];
            for (valid = size > 1; valid <= 1; ++valid) {
                if (!input(size, packed))
                    ExitProcess(2);
                src = lz_open(SRC, &info, OF_READ | OF_SHARE_DENY_NONE);
                dest = _lcreat(DST, 0);
                if (src < 0 || dest < 0)
                    ExitProcess(3);
                if (size == 65537)
                    lz_seek(src, 7, FILE_BEGIN);
                result = copy(src, valid ? dest : (HFILE)0x7fffffff);
                source_pos = lz_seek(src, 0, FILE_CURRENT);
                _lclose(dest);
                lz_close(src);
                verify(&out_size, &correct);
                len = wsprintfA(line,
                        "%s.%s packed=%u input=%u valid=%u "
                        "return=%d source=%d size=%u bytes=%d\r\n",
                        dll_name, name, packed, size, valid, result, source_pos,
                        out_size, correct);
                put(line, len);
            }
        }
    }
}

static void probe_lock(HMODULE dll, const char *dll_name, const char *name)
{
    copy_fn copy = (copy_fn)GetProcAddress(dll, name);
    lz_open_fn lz_open = (lz_open_fn)GetProcAddress(dll, "LZOpenFileA");
    lz_close_fn lz_close = (lz_close_fn)GetProcAddress(dll, "LZClose");
    lz_seek_fn lz_seek = (lz_seek_fn)GetProcAddress(dll, "LZSeek");
    HANDLE dest, lock;
    DWORD out_size, pos, lock_error;
    char line[162];
    int packed, mode, len, correct;
    BOOL locked;
    HFILE src;
    OFSTRUCT info;
    LONG result, source_pos;

    if (!copy || !lz_open || !lz_close || !lz_seek)
        return;
    for (packed = 0; packed <= 1; ++packed)
      for (mode = 0; mode <= 1; ++mode) {
        if (!input(65537, packed))
            ExitProcess(4);
        src = lz_open(SRC, &info, OF_READ | OF_SHARE_DENY_NONE);
        dest = CreateFileA(DST, GENERIC_READ | GENERIC_WRITE,
                           FILE_SHARE_READ | FILE_SHARE_WRITE, 0,
                           CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, 0);
        lock = CreateFileA(DST, GENERIC_READ | GENERIC_WRITE,
                           FILE_SHARE_READ | FILE_SHARE_WRITE, 0,
                           OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, 0);
        if (src < 0 || dest == INVALID_HANDLE_VALUE ||
            lock == INVALID_HANDLE_VALUE)
            ExitProcess(5);
        SetLastError(0);
        locked = !mode || LockFile(lock, 49152, 0, 1, 0);
        lock_error = GetLastError();
        result = locked ? copy(src, (HFILE)dest) : 0;
        source_pos = lz_seek(src, 0, FILE_CURRENT);
        pos = SetFilePointer(dest, 0, 0, FILE_CURRENT);
        CloseHandle(lock);
        CloseHandle(dest);
        lz_close(src);
        verify(&out_size, &correct);
        len = wsprintfA(line,
                        "%s.%s packed=%u mode=%d lock=%d lock_error=%u "
                        "return=%d source=%d offset=%u size=%u bytes=%d\r\n",
                        dll_name, name, packed, mode, locked, lock_error,
                        result, source_pos, pos, out_size, correct);
        put(line, len);
    }
}

void __cdecl start(void)
{
    HMODULE lz = LoadLibraryA("LZ32.DLL");
    HMODULE kernel = GetModuleHandleA("KERNEL32.DLL");
    char intro[45];
    int len;
    log_file = CreateFileA(LOG, GENERIC_WRITE, FILE_SHARE_READ, 0,
                            CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, 0);
    if (log_file == INVALID_HANDLE_VALUE)
        ExitProcess(1);
    len = wsprintfA(intro, "Windows version=%08X\r\n", GetVersion());
    put(intro, len);
    probe(lz, "LZ32", "LZCopy");
    probe(lz, "LZ32", "CopyLZFile");
    probe(kernel, "KERNEL32", "LZCopy");
    probe(kernel, "KERNEL32", "CopyLZFile");
    probe_lock(lz, "LZ32", "LZCopy");
    probe_lock(lz, "LZ32", "CopyLZFile");
    probe_lock(kernel, "KERNEL32", "LZCopy");
    probe_lock(kernel, "KERNEL32", "CopyLZFile");
    CloseHandle(log_file);
    if (GetFileAttributesA("C:\\LZPROBE\\POWEROFF") != (DWORD)-1)
        ExitWindowsEx(EWX_POWEROFF, 0);
    ExitProcess(0);
}
