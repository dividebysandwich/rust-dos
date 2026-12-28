#include <windows.h>

#ifdef PROBE_WIN32
#define LIBRARY "LZ32.DLL"
#define OPEN_LZ "LZOpenFileA"
#define READ_LZ "LZRead"
#define SEEK_LZ "LZSeek"
#define CLOSE_LZ "LZClose"
#else
#define LIBRARY "LZEXPAND.DLL"
#define OPEN_LZ "LZOPENFILE"
#define READ_LZ "LZREAD"
#define SEEK_LZ "LZSEEK"
#define CLOSE_LZ "LZCLOSE"
#endif

typedef int (FAR PASCAL *OpenLz)(LPSTR, LPOFSTRUCT, UINT);
typedef int (FAR PASCAL *ReadLz)(int, LPSTR, int);
typedef LONG (FAR PASCAL *SeekLz)(int, LONG, int);
typedef void (FAR PASCAL *CloseLz)(int);

static const char packed[] = {
    'S', 'Z', 'D', 'D', (char)0x88, (char)0xf0, 0x27, 0x33,
    'A', 'T', 5, 0, 0, 0, (char)0xff, 'a', 'b', 'c', 'd', 'e'
};

static void result(HFILE log, const char *label, int value)
{
    char line[80];
    int length = wsprintf(line, "=%d\r\n", value);
    _lwrite(log, label, lstrlen(label));
    _lwrite(log, line, length);
}

static int untouched(const char *data, unsigned size)
{
    unsigned i;
    for (i = 0; i < size; ++i) {
        if (data[i] != 'Z')
            return 0;
    }
    return 1;
}

int PASCAL WinMain(HINSTANCE current, HINSTANCE previous, LPSTR cmd, int show)
{
    HFILE log, out;
    HMODULE lz;
    OpenLz open_lz;
    ReadLz read_lz;
    SeekLz seek_lz;
    CloseLz close_lz;
    OFSTRUCT info;
    int file;
    unsigned i;
    char data[8];

    (void)current;
    (void)previous;
    (void)cmd;
    (void)show;

    log = _lcreat("C:\\PRB\\LZEOF.TXT", 0);
    if (log == HFILE_ERROR)
        return 1;

    lz = LoadLibrary(LIBRARY);
    if ((unsigned long)lz < 32)
        return 2;
    open_lz = (OpenLz)GetProcAddress(lz, OPEN_LZ);
    read_lz = (ReadLz)GetProcAddress(lz, READ_LZ);
    seek_lz = (SeekLz)GetProcAddress(lz, SEEK_LZ);
    close_lz = (CloseLz)GetProcAddress(lz, CLOSE_LZ);
    if (!open_lz || !read_lz || !seek_lz || !close_lz)
        return 3;

    result(log, "read unused compressed slot", read_lz(0x400, data, 1));
    result(log, "read last compressed slot", read_lz(0x40f, data, 1));
    result(log, "read outside compressed slots", read_lz(0x410, data, 1));
    result(log, "read invalid raw handle", read_lz(-1, data, 1));

    out = _lcreat("C:\\PRB\\PACKED.DAT", 0);
    if (out == HFILE_ERROR)
        return 4;
    _lwrite(out, packed, sizeof(packed));
    _lclose(out);
    file = open_lz("C:\\PRB\\PACKED.DAT", &info, OF_READ);
    if (file < 0)
        return 5;

    result(log, "short read", read_lz(file, data, sizeof(data)));
    result(log, "position after short read", (int)seek_lz(file, 0L, 1));
    for (i = 0; i < sizeof(data); ++i)
        data[i] = 'Z';
    result(log, "read at EOF", read_lz(file, data, sizeof(data)));
    result(log, "buffer unchanged", untouched(data, sizeof(data)));
    result(log, "repeated read at EOF", read_lz(file, data, sizeof(data)));
    result(log, "buffer unchanged again", untouched(data, sizeof(data)));
    result(log, "zero count at EOF", read_lz(file, data, 0));
    result(log, "seek to EOF", (int)seek_lz(file, 0L, 2));
    result(log, "read after seek to EOF", read_lz(file, data, sizeof(data)));
    result(log, "buffer unchanged after seek", untouched(data, sizeof(data)));
    result(log, "seek to start", (int)seek_lz(file, 0L, 0));
    result(log, "read after rewind", read_lz(file, data, 1));
    close_lz(file);
    result(log, "read after close", read_lz(file, data, 1));
    out = _lcreat("C:\\PRB\\SHORT.DAT", 0);
    if (out == HFILE_ERROR)
        return 6;
    _lwrite(out, packed, sizeof(packed) - 2);
    _lclose(out);
    file = open_lz("C:\\PRB\\SHORT.DAT", &info, OF_READ);
    result(log, "truncated open succeeded", file >= 0);
    if (file >= 0) {
        result(log, "truncated prefix read", read_lz(file, data, 2));
        result(log, "truncated rewind", (int)seek_lz(file, 0L, 0));
        for (i = 0; i < sizeof(data); ++i)
            data[i] = 'Z';
        result(log, "truncated first read", read_lz(file, data, sizeof(data)));
        result(log, "truncated first byte", (unsigned char)data[0]);
        result(log, "truncated buffer tail unchanged",
               untouched(data + 1, sizeof(data) - 1));
        result(log, "truncated position after error", (int)seek_lz(file, 0L, 1));
        result(log, "truncated second read", read_lz(file, data, sizeof(data)));
        result(log, "truncated seek to declared EOF",
               (int)seek_lz(file, 0L, 2));
        result(log, "truncated read at declared EOF",
               read_lz(file, data, sizeof(data)));
        close_lz(file);
    }
    _lwrite(log, "done\r\n", 6);
    _lclose(log);
    FreeLibrary(lz);
    return 0;
}

#ifdef PROBE_WIN32
void start(void)
{
    ExitProcess(WinMain(GetModuleHandleA(NULL), NULL, NULL, 0));
}
#endif
