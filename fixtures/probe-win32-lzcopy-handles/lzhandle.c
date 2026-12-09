/* What LZCopy does with a raw file handle of a compressed file: whether
   the caller's handle is still open after a copy that works and after
   one that fails, whether failed copies use up LZ handles, and what
   LZInit and LZCopy give when every LZ handle is taken. The
   source bytes and SZDD wrapper are synthetic. */
#include <windows.h>
#include <lzexpand.h>

#define SRC "C:\\LZHANDLE\\SOURCE.DA_"
#define DST "C:\\LZHANDLE\\RESULT.DAT"
#define LOG "C:\\LZHANDLE\\RESULTS.TXT"
#define SIZE 40000
#define REPEAT 20
#define MAX_OPEN 40

typedef LONG (WINAPI *copy_fn)(HFILE, HFILE);
typedef HFILE (WINAPI *lz_open_fn)(LPSTR, LPOFSTRUCT, WORD);
typedef void (WINAPI *lz_close_fn)(HFILE);
typedef HFILE (WINAPI *lz_init_fn)(HFILE);

static HANDLE log_file;
static unsigned char block[1152];
static lz_open_fn lz_open;
static lz_close_fn lz_close;

static void put(const char *text, int len)
{
    DWORD written;
    WriteFile(log_file, text, len, &written, 0);
    FlushFileBuffers(log_file);
}

static int input(void)
{
    static const char magic[] = "SZDD\x88\xf0\x27\x33" "At";
    DWORD pos = 0, size = SIZE;
    HFILE out = _lcreat(SRC, 0);
    if (out == HFILE_ERROR)
        return 0;
    if (_lwrite(out, magic, 10) != 10 ||
        _lwrite(out, (const char *)&size, 4) != 4)
        return 0;
    while (pos < size) {
        UINT used = 0;
        UINT i, n = size - pos < 1024 ? (UINT)(size - pos) : 1024;
        for (i = 0; i < n; ++i) {
            if (i % 8 == 0)
                block[used++] = 0xff;
            block[used++] = (unsigned char)(pos ^ (pos >> 7));
            ++pos;
        }
        if (_lwrite(out, (const char *)block, used) != used)
            return 0;
    }
    return _lclose(out) != HFILE_ERROR;
}

/* How many LZ handles LZOpenFile gives before it fails, and the
   failure's value. All are closed again. */
static int free_handles(LONG *error)
{
    HFILE open[MAX_OPEN];
    OFSTRUCT info;
    int n = 0, i;
    *error = 0;
    while (n < MAX_OPEN) {
        HFILE h = lz_open(SRC, &info, OF_READ | OF_SHARE_DENY_NONE);
        if (h < 0) {
            *error = h;
            break;
        }
        open[n++] = h;
    }
    for (i = 0; i < n; ++i)
        lz_close(open[i]);
    return n;
}

static void log_free(const char *when)
{
    char line[120];
    LONG error;
    int n = free_handles(&error);
    put(line, wsprintfA(line, "%s: lz handles=%d error=%d\r\n", when, n,
                        error));
}

/* One copy from a raw handle of the compressed file. dest_kind 0: a
   new file; 1: a file with its first byte locked by another handle;
   2: the current process pseudo-handle. Logs the result, whether the
   raw handle can still seek and whether closing it works, when
   `quiet` is 0. */
static void copy_raw(copy_fn copy, const char *name, int dest_kind,
                     int quiet)
{
    HANDLE dest = INVALID_HANDLE_VALUE, lock = INVALID_HANDLE_VALUE;
    char line[200];
    LONG result, seek, closed;
    HFILE src = _lopen(SRC, OF_READ | OF_SHARE_DENY_NONE);
    if (src == HFILE_ERROR)
        ExitProcess(3);
    if (dest_kind != 2) {
        dest = CreateFileA(DST, GENERIC_READ | GENERIC_WRITE,
                           FILE_SHARE_READ | FILE_SHARE_WRITE, 0,
                           CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, 0);
        if (dest == INVALID_HANDLE_VALUE)
            ExitProcess(4);
    }
    if (dest_kind == 1) {
        lock = CreateFileA(DST, GENERIC_READ | GENERIC_WRITE,
                           FILE_SHARE_READ | FILE_SHARE_WRITE, 0,
                           OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, 0);
        if (lock == INVALID_HANDLE_VALUE || !LockFile(lock, 0, 0, 1, 0))
            ExitProcess(5);
    }
    result = copy(src, dest_kind == 2 ? (HFILE)0x7fffffff : (HFILE)dest);
    seek = _llseek(src, 0, FILE_CURRENT);
    closed = _lclose(src);
    if (lock != INVALID_HANDLE_VALUE)
        CloseHandle(lock);
    if (dest != INVALID_HANDLE_VALUE)
        CloseHandle(dest);
    if (!quiet)
        put(line, wsprintfA(line,
                            "%s dest=%d return=%d raw seek=%d raw close=%d\r\n",
                            name, dest_kind, result, seek, closed));
}

/* With every LZ handle taken: what LZInit gives for a raw handle of the
   compressed file whose pointer is at 3 (its error, or 1 for the raw
   handle itself, 0 for an LZ handle) and where it leaves the pointer,
   and what LZCopy gives for a raw handle. */
static void full(lz_init_fn lz_init, copy_fn copy)
{
    HFILE open[MAX_OPEN];
    OFSTRUCT info;
    char line[160];
    LONG init, result, init_seek, same;
    HFILE raw, dest;
    int n = 0, i;
    while (n < MAX_OPEN) {
        HFILE h = lz_open(SRC, &info, OF_READ | OF_SHARE_DENY_NONE);
        if (h < 0)
            break;
        open[n++] = h;
    }
    raw = _lopen(SRC, OF_READ | OF_SHARE_DENY_NONE);
    _llseek(raw, 3, FILE_BEGIN);
    init = lz_init(raw);
    init_seek = _llseek(raw, 0, FILE_CURRENT);
    same = init < 0 ? init : init == raw;
    if (init >= 0 && init != raw)
        lz_close(init);
    else
        _lclose(raw);
    raw = _lopen(SRC, OF_READ | OF_SHARE_DENY_NONE);
    dest = _lcreat(DST, 0);
    result = copy(raw, dest);
    put(line, wsprintfA(line,
                        "full: open=%d LZInit=%d seek=%d LZCopy=%d raw seek=%d\r\n",
                        n, same, init_seek, result,
                        _llseek(raw, 0, FILE_CURRENT)));
    _lclose(dest);
    _lclose(raw);
    for (i = 0; i < n; ++i)
        lz_close(open[i]);
}

static void probe(HMODULE dll, const char *name)
{
    copy_fn copy = (copy_fn)GetProcAddress(dll, name);
    char line[120];
    int kind, i;
    if (!copy)
        return;
    for (kind = 0; kind <= 2; ++kind)
        copy_raw(copy, name, kind, 0);
    for (kind = 1; kind <= 2; ++kind) {
        for (i = 0; i < REPEAT; ++i)
            copy_raw(copy, name, kind, 1);
        wsprintfA(line, "%s after %d copies to dest=%d", name, REPEAT, kind);
        log_free(line);
    }
}

void __cdecl start(void)
{
    HMODULE lz = LoadLibraryA("LZ32.DLL");
    char intro[45];
    log_file = CreateFileA(LOG, GENERIC_WRITE, FILE_SHARE_READ, 0,
                           CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, 0);
    if (log_file == INVALID_HANDLE_VALUE)
        ExitProcess(1);
    put(intro, wsprintfA(intro, "Windows version=%08X\r\n", GetVersion()));
    lz_open = (lz_open_fn)GetProcAddress(lz, "LZOpenFileA");
    lz_close = (lz_close_fn)GetProcAddress(lz, "LZClose");
    if (!lz_open || !lz_close || !input())
        ExitProcess(2);
    log_free("start");
    probe(lz, "LZCopy");
    probe(lz, "CopyLZFile");
    full((lz_init_fn)GetProcAddress(lz, "LZInit"),
         (copy_fn)GetProcAddress(lz, "LZCopy"));
    log_free("end");
    put("done\r\n", 6);
    CloseHandle(log_file);
    ExitProcess(0);
}
