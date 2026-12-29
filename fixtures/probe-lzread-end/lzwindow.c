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

#ifdef PROBE_WIN32
#define STREAM_SIZE 40000
#define OUTPUT_SIZE 35000
#else
#define STREAM_SIZE 5000
#define OUTPUT_SIZE 3500
#endif

static char stream[STREAM_SIZE], output[OUTPUT_SIZE], expected[OUTPUT_SIZE];
static int next_offset, available;

static void read_case(HFILE log, int file, ReadLz read_lz, SeekLz seek_lz,
                      int request)
{
    char line[120];
    int i, got, position, written = 0, exact = 1;
    unsigned checksum = 0;
    for (i = 0; i < sizeof(output); ++i)
        output[i] = 'Z';
    got = read_lz(file, output, request);
    position = (int)seek_lz(file, 0L, 1);
    for (i = 0; i < sizeof(output); ++i) {
        if (output[i] != 'Z') {
            ++written;
            checksum = (checksum + (unsigned char)output[i]) & 0x7fff;
        }
    }
    for (i = 0; i < sizeof(output); ++i) {
        if (i < written) {
            if (next_offset + i >= available ||
                output[i] != expected[next_offset + i])
                exact = 0;
        } else if (output[i] != 'Z')
            exact = 0;
    }
    next_offset = position;
    i = wsprintf(line, "ask=%d got=%d pos=%d wrote=%d sum=%u exact=%d\r\n",
                 request, got, position, written, checksum, exact);
    _lwrite(log, line, i);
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
    static const int units_for_case[] = {
        3, 1008, 1009, 1010, 2018, 2019, 500, 140, 130, 120,
        7, 120, 183, 270,
#ifdef PROBE_WIN32
        32400, 28671, 28672,
#endif
    };
    static const int token_for_case[] = {
        1, 1, 1, 1, 1, 1, 3, 16, 17, 18, 0, 0, 0, 0,
#ifdef PROBE_WIN32
        1, 1, 1,
#endif
    };
    static const int mixed[] = {1, 18, 3, 1, 17, 16, 1, 8, 1, 1, 6};
    int file, j, units, count, size, expanded, offset, report;
    unsigned i;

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


    for (j = 0; j < sizeof(units_for_case) / sizeof(units_for_case[0]); ++j) {
        int flag_at = 0, token, byte;
        units = units_for_case[j];
        expanded = 0;
        for (i = 0; i < 14; ++i)
            stream[i] = packed[i];
        size = 14;
        for (i = 0; i < units; ++i) {
            token = token_for_case[j];
            if (token == 0)
                token = mixed[(i + j - 10) % (sizeof(mixed) / sizeof(mixed[0]))];
            if (i % 8 == 0) {
                flag_at = size;
                stream[size++] = 0;
            }
            if (token == 1) {
                stream[flag_at] |= 1 << (i % 8);
                expected[expanded++] = (char)('a' + i % 24);
                stream[size++] = expected[expanded - 1];
            } else {
                /* The reference starts at 3072, beyond every write
                   in the mixed or reference-only test streams. */
                stream[size++] = 0;
                stream[size++] = (char)(0xc0 | (token - 3));
                for (byte = 0; byte < token; ++byte)
                    expected[expanded++] = ' ';
            }
        }
        available = expanded;
        stream[10] = (char)(expanded + 2);
        stream[11] = (char)((expanded + 2) >> 8);
        out = _lcreat("C:\\PRB\\SHORT.DAT", 0);
        if (out == HFILE_ERROR)
            return 6;
        _lwrite(out, stream, size);
        _lclose(out);
        for (report = 0; report < 6; ++report) {
            char line[100];
            static const int offsets[] = {0, 1, 17, 0, 1007, 1024};
            offset = offsets[report];
            if (offset > expanded || (j >= 15 && report != 0))
                continue;
            count = wsprintf(line, "case=%d available=%d offset=%d split=%d\r\n",
                             j, expanded, offset, report == 3);
            _lwrite(log, line, count);
            file = open_lz("C:\\PRB\\SHORT.DAT", &info, OF_READ);
            if (file < 0)
                return 7;
            if (seek_lz(file, (long)offset, 0) < 0) {
                _lwrite(log, "seek failed\r\n", 13);
                close_lz(file);
                continue;
            }
            next_offset = offset;
            if (report == 3)
                read_case(log, file, read_lz, seek_lz, 2);
            read_case(log, file, read_lz, seek_lz, expanded + (j >= 15 ? 1 : 2));
            read_case(log, file, read_lz, seek_lz, 1);
            close_lz(file);
        }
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
