#include <windows.h>

#ifdef PROBE_WIN32
#define LIBRARY "LZ32.DLL"
#define OPEN_LZ "LZOpenFileA"
#define READ_LZ "LZRead"
#define SEEK_LZ "LZSeek"
#define CLOSE_LZ "LZClose"
#define INIT_LZ "LZInit"
#define COPY_LZ "LZCopy"
#define COPY_FILE "CopyLZFile"
#else
#define LIBRARY "LZEXPAND.DLL"
#define OPEN_LZ "LZOPENFILE"
#define READ_LZ "LZREAD"
#define SEEK_LZ "LZSEEK"
#define CLOSE_LZ "LZCLOSE"
#define INIT_LZ "LZINIT"
#define COPY_LZ "LZCOPY"
#define COPY_FILE "COPYLZFILE"
#endif

typedef int (FAR PASCAL *OpenLz)(LPSTR, LPOFSTRUCT, UINT);
typedef int (FAR PASCAL *ReadLz)(int, LPSTR, int);
typedef LONG (FAR PASCAL *SeekLz)(int, LONG, int);
typedef void (FAR PASCAL *CloseLz)(int);
typedef int (FAR PASCAL *InitLz)(int);
typedef LONG (FAR PASCAL *CopyLz)(int, int);

static HFILE log_file;
static OpenLz open_lz;
static ReadLz read_lz;
static SeekLz seek_lz;
static CloseLz close_lz;
static InitLz init_lz;

static char image[] = {
    'S', 'Z', 'D', 'D', (char)0x88, (char)0xf0, 0x27, 0x33,
    'A', 'T', 5, 0, 0, 0, (char)0xff, 'a', 'b', 'c'
};
static const char input_name[] = "C:\\PRB\\INPUT.DAT";
static const char output_name[] = "C:\\PRB\\OUTPUT.DAT";

static void line(const char *text)
{
    _lwrite(log_file, text, lstrlen(text));
}

static int reset_input(int length, char flags, int payload)
{
    HFILE out = _lcreat(input_name, 0);
    if (out == HFILE_ERROR)
        return 0;
    image[10] = (char)length;
    image[14] = flags;
    _lwrite(out, image, 14 + payload);
    _lclose(out);
    return 1;
}

static int open_input(void)
{
    OFSTRUCT info;
    return open_lz((char *)input_name, &info, OF_READ);
}

static void read_case(const char *label, int file, int count)
{
    char text[160], data[8];
    int i, got, position;
#ifdef PROBE_WIN32
    int error;
#endif
    for (i = 0; i < sizeof(data); ++i)
        data[i] = 'Z';
#ifdef PROBE_WIN32
    SetLastError(48879);
#endif
    got = read_lz(file, data, count);
#ifdef PROBE_WIN32
    error = (int)GetLastError();
#endif
    position = -1;
    if (file >= 0 && lstrcmp(label, "unused")
        && lstrcmp(label, "unused negative count") && lstrcmp(label, "closed")
        && lstrcmp(label, "out-of-range negative count"))
        position = (int)seek_lz(file, 0, 1);
    line(label);
    wsprintf(text, " got=%d pos=%d data=%c%c%c%c%c%c%c%c\r\n",
             got, position, data[0], data[1], data[2], data[3],
             data[4], data[5], data[6], data[7]);
    line(text);
#ifdef PROBE_WIN32
    wsprintf(text, "last-error=%d\r\n", error);
    line(text);
#endif
}

#ifndef PROBE_COLD
static void copy_case(const char *label, CopyLz copy, int lz_owned)
{
    char text[160], data[8];
    int source, destination, i;
    LONG got, position, length;
    for (i = 0; i < sizeof(data); ++i)
        data[i] = 'Z';
    source = _lopen(input_name, OF_READ);
    destination = _lcreat(output_name, 0);
    if (lz_owned) {
        source = init_lz(source);
        seek_lz(source, 1, 0);
    }
    got = copy(source, destination);
    position = lz_owned ? seek_lz(source, 0, 1) : _llseek(source, 0, 1);
    length = _llseek(destination, 0, 2);
    _lclose(destination);
    destination = _lopen(output_name, OF_READ);
    _lread(destination, data, sizeof(data));
    _lclose(destination);
    if (lz_owned)
        close_lz(source);
    else
        _lclose(source);
    line(label);
    wsprintf(text, " got=%ld pos=%ld length=%ld data=%c%c%c%c%c%c%c%c\r\n",
             got, position, length, data[0], data[1], data[2],
             data[3], data[4], data[5], data[6], data[7]);
    line(text);
}

#endif

int PASCAL WinMain(HINSTANCE current, HINSTANCE previous, LPSTR cmd, int show)
{
    HMODULE lz;
    CopyLz copy_lz, copy_file;
    int file;
    (void)current; (void)previous; (void)cmd; (void)show;
    log_file = _lcreat("C:\\PRB\\LZEDGE.TXT", 0);
    if (log_file == HFILE_ERROR)
        return 1;
    lz = LoadLibrary(LIBRARY);
    if ((unsigned long)lz < 32)
        return 2;
    open_lz = (OpenLz)GetProcAddress(lz, OPEN_LZ);
    read_lz = (ReadLz)GetProcAddress(lz, READ_LZ);
    seek_lz = (SeekLz)GetProcAddress(lz, SEEK_LZ);
    close_lz = (CloseLz)GetProcAddress(lz, CLOSE_LZ);
    init_lz = (InitLz)GetProcAddress(lz, INIT_LZ);
    copy_lz = (CopyLz)GetProcAddress(lz, COPY_LZ);
    copy_file = (CopyLz)GetProcAddress(lz, COPY_FILE);
    if (!open_lz || !read_lz || !seek_lz || !close_lz || !init_lz || !copy_lz)
        return 3;
#ifdef PROBE_COLD
    if (!reset_input(5, (char)0xff, 4))
        return 4;
    file = open_input();
#ifdef PROBE_WIN32
    read_case("fresh negative count with low word zero", file, -65536);
#else
    seek_lz(file, 1, 0);
    read_case("fresh zero count at offset 1", file, 0);
#endif
    read_case("fresh cross after zero count", file, 8);
    close_lz(file);
#else
    read_case("unused", 0x400, 1);
    read_case("unused negative count", 0x400, -1);

    if (!reset_input(5, (char)0xff, 4))
        return 4;
    file = open_input();
    seek_lz(file, 0, 2);
    read_case("cold declared end", file, 8);
    close_lz(file);

    file = init_lz(_lopen(input_name, OF_READ));
    read_case("zero count at start", file, 0);
    read_case("cross after zero count", file, 8);
    close_lz(file);

    file = init_lz(_lopen(input_name, OF_READ));
    read_case("negative count", file, -1);
    read_case("cross incomplete data", file, 8);
    read_case("retry one byte", file, 1);
    seek_lz(file, 0, 0);
    read_case("rewind after failure", file, 1);
    seek_lz(file, 2, 0);
    read_case("seek forward after rewind", file, 1);
    seek_lz(file, 1, 0);
    read_case("seek within old window", file, 1);
    close_lz(file);
    read_case("closed", file, 1);

    file = open_input();
    read_case("cross before zero-count rewind", file, 8);
    seek_lz(file, 0, 0);
    read_case("zero count after rewind", file, 0);
    read_case("cross after zero-count rewind", file, 8);
    close_lz(file);

#ifdef PROBE_COUNTS
    file = open_input();
    seek_lz(file, 1, 0);
    read_case("zero count at cold offset 1", file, 0);
    read_case("cross after zero count at offset 1", file, 8);
    close_lz(file);
#ifdef PROBE_WIN32
    file = open_input();
    read_case("negative count with low word 1", file, -65535);
    close_lz(file);
    file = open_input();
    read_case("negative count with low word 0", file, -65536);
    read_case("cross after low word 0", file, 8);
    close_lz(file);
#else
    file = _lopen(input_name, OF_READ);
    read_case("raw negative count", file, -1);
    _lclose(file);
    read_case("out-of-range negative count", 0x410, -1);
#endif
#endif

    copy_case("LZCopy raw", copy_lz, 0);
    copy_case("LZCopy LZ handle offset 1", copy_lz, 1);
    if (copy_file) {
        copy_case("CopyLZFile raw", copy_file, 0);
        copy_case("CopyLZFile LZ handle offset 1", copy_file, 1);
    }

    if (!reset_input(5, 1, 3))
        return 5;
    file = open_input();
    read_case("reference missing second byte", file, 8);
    close_lz(file);

    if (!reset_input(5, 1, 0))
        return 6;
    file = open_input();
    read_case("positive length without payload", file, 8);
    close_lz(file);

    if (!reset_input(0, 1, 0))
        return 7;
    file = open_input();
    read_case("zero declared length", file, 8);
    close_lz(file);
#endif
    line("done\r\n");
    _lclose(log_file);
    FreeLibrary(lz);
    return 0;
}

#ifdef PROBE_WIN32
void start(void)
{
    ExitProcess(WinMain(GetModuleHandleA(NULL), NULL, NULL, 0));
}
#endif
