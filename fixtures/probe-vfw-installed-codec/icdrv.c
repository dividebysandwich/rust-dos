/* ICDRV.EXE: how MSVFW32, AVIFIL32, DrawDib and MCIAVI talk to a video
   codec that SYSTEM.INI's [drivers32] names, on Windows 98 SE. It copies
   PRBCODEC.DLL and PRBCODE2.DLL, which log each message (iccodec.c), to
   the system directory, adds their lines, runs each group of calls in a
   new process of its own, and takes the lines and files out again. Logs
   to C:\PRB\ICDRV.TXT. */
#include "iclog.h"

#define PRB1 mmioFOURCC('P', 'R', 'B', '1')
#define PRB2 mmioFOURCC('P', 'R', 'B', '2')
#define PRB9 mmioFOURCC('P', 'R', 'B', '9')
#define W 32
#define H 24

static BITMAPINFOHEADER in, out;
static BYTE frame[16], bits[W * H * 4];

static void set_mode(char c)
{
    DWORD w;
    HANDLE f = CreateFileA("C:\\PRB\\MODE.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    WriteFile(f, &c, 1, &w, 0);
    CloseHandle(f);
}

static void header(BITMAPINFOHEADER *b, DWORD compression, WORD depth)
{
    ZeroMemory(b, sizeof *b);
    b->biSize = sizeof *b;
    b->biWidth = W;
    b->biHeight = H;
    b->biPlanes = 1;
    b->biBitCount = depth;
    b->biCompression = compression;
    b->biSizeImage = compression ? sizeof frame : ((W * depth / 8 + 3) & ~3) * H;
}

static void closes(HIC h)
{
    if (h)
        put("  ICClose = %ld\r\n", (LONG)ICClose(h));
}

static HIC opens(DWORD type, DWORD handler, UINT mode)
{
    char x[8], y[8];
    HIC h;
    put("ICOpen(%s, %s, %u)\r\n", four(type, x), four(handler, y), mode);
    SetLastError(0);
    h = ICOpen(type, handler, mode);
    put("  = %s, last error %lu\r\n", h ? "a handle" : "0", GetLastError());
    return h;
}

static void group_open(void)
{
    static const UINT modes[] = {ICMODE_DECOMPRESS, ICMODE_FASTDECOMPRESS, ICMODE_QUERY,
                                 ICMODE_COMPRESS,   ICMODE_FASTCOMPRESS,   ICMODE_DRAW};
    ICINFO i;
    HIC h, g;
    LONG r;
    int n;
    for (n = 0; n < 6; n++)
        closes(opens(ICTYPE_VIDEO, PRB1, modes[n]));
    closes(opens(ICTYPE_VIDEO, mmioFOURCC('p', 'r', 'b', '1'), ICMODE_DECOMPRESS));
    closes(opens(mmioFOURCC('V', 'I', 'D', 'C'), PRB1, ICMODE_DECOMPRESS));
    closes(opens(0, PRB1, ICMODE_DECOMPRESS));
    put("two handles at once\r\n");
    h = opens(ICTYPE_VIDEO, PRB1, ICMODE_DECOMPRESS);
    g = opens(ICTYPE_VIDEO, PRB1, ICMODE_DECOMPRESS);
    ZeroMemory(&i, sizeof i);
    r = (LONG)ICGetInfo(h, &i, sizeof i);
    put("  ICGetInfo = %ld: size %lu flags %lX version %lX icm %lX driver %ls name %ls\r\n", r,
        i.dwSize, i.dwFlags, i.dwVersion, i.dwVersionICM, i.szDriver, i.szName);
    ZeroMemory(&i, sizeof i);
    r = (LONG)ICGetInfo(h, &i, 100);
    put("  ICGetInfo, cb 100 = %ld: size %lu driver %ls\r\n", r, i.dwSize, i.szDriver);
    ZeroMemory(&i, sizeof i);
    r = (LONG)ICSendMessage(h, ICM_GETINFO, (DWORD_PTR)&i, sizeof i);
    put("  ICM_GETINFO = %ld: size %lu driver %ls\r\n", r, i.dwSize, i.szDriver);
    put("  ICM_USER+7 = %ld\r\n", (LONG)ICSendMessage(h, ICM_USER + 7, 1, 2));
    put("  ICM_GETSTATE = %ld\r\n", (LONG)ICSendMessage(h, ICM_GETSTATE, 0, 0));
    put("  DRV_QUERYCONFIGURE = %ld\r\n", (LONG)ICSendMessage(h, DRV_QUERYCONFIGURE, 0, 0));
    header(&in, PRB1, 24);
    header(&out, BI_RGB, 24);
    frame[0] = 0x5A;
    put("  QUERY = %ld\r\n", (LONG)ICDecompressQuery(h, &in, &out));
    put("  BEGIN = %ld\r\n", (LONG)ICDecompressBegin(h, &in, &out));
    r = (LONG)ICDecompress(h, 0, &in, frame, &out, bits);
    put("  ICDecompress = %ld, first byte %02X\r\n", r, bits[0]);
    r = (LONG)ICDecompress(h, ICDECOMPRESS_NOTKEYFRAME, &in, frame, &out, bits);
    put("  ICDecompress, NOTKEYFRAME = %ld\r\n", r);
    put("  END = %ld\r\n", (LONG)ICDecompressEnd(h));
    closes(h);
    closes(g);
    put("  ICSendMessage to the closed handle = %ld\r\n", (LONG)ICSendMessage(h, ICM_GETINFO, 0, 0));
    put("  ICClose of it = %ld\r\n", (LONG)ICClose(h));
}

static void locates(const char *what, DWORD handler, DWORD compression, BITMAPINFOHEADER *to, UINT mode)
{
    ICINFO i;
    HIC h;
    char x[8];
    header(&in, compression, 24);
    put("ICLocate: %s\r\n", what);
    h = ICLocate(ICTYPE_VIDEO, handler, &in, to, (WORD)mode);
    put("  = %s\r\n", h ? "a handle" : "0");
    if (h) {
        ZeroMemory(&i, sizeof i);
        ICGetInfo(h, &i, sizeof i);
        put("  of %s\r\n", four(i.fccHandler, x));
    }
    closes(h);
}

static void group_locate(void)
{
    header(&out, BI_RGB, 24);
    locates("handler PRB1, frames PRB1, to 24 bits", PRB1, PRB1, &out, ICMODE_DECOMPRESS);
    locates("no output", PRB1, PRB1, 0, ICMODE_DECOMPRESS);
    locates("handler PRB2, frames PRB1", PRB2, PRB1, &out, ICMODE_DECOMPRESS);
    locates("handler PRB9 (none), frames PRB2", PRB9, PRB2, &out, ICMODE_DECOMPRESS);
    locates("handler 0, frames PRB2", 0, PRB2, &out, ICMODE_FASTDECOMPRESS);
    locates("handler PRB9, frames PRB9: nobody's", PRB9, PRB9, &out, ICMODE_DECOMPRESS);
    header(&out, BI_RGB, 8);
    locates("to 8 bits, which it refuses", PRB1, PRB1, &out, ICMODE_DECOMPRESS);
    header(&out, BI_RGB, 24);
    locates("ICMODE_QUERY", PRB1, PRB1, &out, ICMODE_QUERY);
    locates("ICMODE_COMPRESS", PRB1, PRB1, &out, ICMODE_COMPRESS);
    locates("ICMODE_FASTCOMPRESS", PRB1, PRB1, &out, ICMODE_FASTCOMPRESS);
    locates("ICMODE_DRAW", PRB1, PRB1, &out, ICMODE_DRAW);
}

static void group_refuse(void)
{
    static const char how[] = "LEOV";
    int n;
    for (n = 0; n < 4; n++) {
        put("the driver refuses: %c\r\n", how[n]);
        set_mode(how[n]);
        closes(opens(ICTYPE_VIDEO, PRB1, ICMODE_DECOMPRESS));
        header(&out, BI_RGB, 24);
        locates("the same", PRB1, PRB1, &out, ICMODE_DECOMPRESS);
    }
    set_mode(0);
    put("a file that isn't there\r\n");
    closes(opens(ICTYPE_VIDEO, mmioFOURCC('P', 'R', 'B', '3'), ICMODE_DECOMPRESS));
    put("a DLL with no DriverProc\r\n");
    closes(opens(ICTYPE_VIDEO, mmioFOURCC('P', 'R', 'B', '4'), ICMODE_DECOMPRESS));
}

static void frames_of(const char *what, BITMAPINFOHEADER *wanted)
{
    static const LONG order[] = {0, 1, 3, 2, 2};
    PAVISTREAM s = 0;
    PGETFRAME g;
    int n;
    put("AVIStreamGetFrameOpen: %s\r\n", what);
    if (AVIStreamOpenFromFileA(&s, "C:\\PRB\\T.AVI", streamtypeVIDEO, 0, OF_READ, 0)) {
        put("  no stream\r\n");
        return;
    }
    g = AVIStreamGetFrameOpen(s, wanted);
    put("  = %s\r\n", g ? "set" : "0");
    if (g) {
        for (n = 0; n < 5; n++) {
            BITMAPINFOHEADER *b;
            put("  AVIStreamGetFrame(%ld)\r\n", order[n]);
            b = AVIStreamGetFrame(g, order[n]);
            if (b)
                put("    = %ldx%ld %u bits, first byte %02X\r\n", b->biWidth, b->biHeight,
                    b->biBitCount, *((BYTE *)b + b->biSize));
            else
                put("    = 0\r\n");
        }
        put("  AVIStreamGetFrameClose = %ld\r\n", (LONG)AVIStreamGetFrameClose(g));
    }
    put("  AVIStreamRelease\r\n");
    AVIStreamRelease(s);
}

static void group_avifile(void)
{
    AVIFileInit();
    frames_of("no format", 0);
    frames_of("AVIGETFRAMEF_BESTDISPLAYFMT", (BITMAPINFOHEADER *)AVIGETFRAMEF_BESTDISPLAYFMT);
    header(&out, BI_RGB, 24);
    frames_of("24 bits", &out);
    header(&out, BI_RGB, 16);
    frames_of("16 bits", &out);
    set_mode('B');
    frames_of("no format, and BEGIN fails", 0);
    set_mode(0);
    AVIFileExit();
}

static void group_drawdib(HWND window)
{
    HDC dc = GetDC(window);
    HDRAWDIB d = DrawDibOpen();
    int n;
    header(&in, PRB1, 24);
    put("DrawDibBegin\r\n");
    put("  = %d\r\n", DrawDibBegin(d, dc, W, H, &in, W, H, 0));
    for (n = 0; n < 2; n++) {
        frame[0] = (BYTE)(0x40 + 0x40 * n);
        put("DrawDibDraw\r\n");
        put("  = %d\r\n", DrawDibDraw(d, dc, 0, 0, W, H, &in, frame, 0, 0, W, H, n ? DDF_SAME_DRAW : 0));
        put("  pixel %06lX\r\n", GetPixel(dc, 5, 5));
    }
    put("DrawDibDraw twice the size\r\n");
    put("  = %d\r\n", DrawDibDraw(d, dc, 0, 0, 2 * W, 2 * H, &in, frame, 0, 0, W, H, 0));
    put("  pixel %06lX\r\n", GetPixel(dc, 40, 40));
    put("DrawDibDraw, DDF_UPDATE\r\n");
    put("  = %d\r\n", DrawDibDraw(d, dc, 0, 0, W, H, &in, 0, 0, 0, W, H, DDF_UPDATE));
    put("DrawDibEnd\r\n");
    put("  = %d\r\n", DrawDibEnd(d));
    put("DrawDibDraw without a begin\r\n");
    put("  = %d\r\n", DrawDibDraw(d, dc, 0, 0, W, H, &in, frame, 0, 0, W, H, 0));
    put("DrawDibClose\r\n");
    put("  = %d\r\n", DrawDibClose(d));
    ReleaseDC(window, dc);
}

static void pump(void)
{
    MSG msg;
    while (PeekMessageA(&msg, 0, 0, 0, PM_REMOVE)) {
        TranslateMessage(&msg);
        DispatchMessageA(&msg);
    }
}

static void mci(const char *command)
{
    char ret[256] = "";
    MCIERROR e;
    put("'%s'\r\n", command);
    e = mciSendStringA(command, ret, sizeof ret, 0);
    put("  = %lu '%s'\r\n", e, ret);
    pump();
}

static void group_mci(HWND window)
{
    char command[160];
    HDC dc;
    wsprintfA(command, "open C:\\PRB\\T.AVI type avivideo alias v parent %lu style child wait",
              (DWORD)window);
    mci(command);
    mci("status v length");
    mci("put v window at 0 0 32 24 wait");
    mci("play v wait");
    dc = GetDC(window);
    put("  pixel %06lX\r\n", GetPixel(dc, 5, 5));
    mci("seek v to start wait");
    put("  pixel %06lX\r\n", GetPixel(dc, 5, 5));
    ReleaseDC(window, dc);
    mci("put v window at 0 0 64 48 wait");
    mci("play v wait");
    mci("close v wait");
    set_mode('Q');
    put("the codec refuses ICM_DECOMPRESS_QUERY\r\n");
    mci(command);
    mci("play v wait");
    mci("close v wait");
    set_mode(0);
}

static void line(const char *key, const char *file)
{
    WritePrivateProfileStringA("drivers32", key, file, "system.ini");
}

static void run(char group)
{
    char me[MAX_PATH], command[MAX_PATH + 8];
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    GetModuleFileNameA(0, me, sizeof me);
    wsprintfA(command, "%s %c", me, group);
    ZeroMemory(&si, sizeof si);
    si.cb = sizeof si;
    put("==== group %c\r\n", group);
    if (!CreateProcessA(0, command, 0, 0, 0, 0, 0, 0, &si, &pi))
        return;
    if (WaitForSingleObject(pi.hProcess, 60000) == WAIT_TIMEOUT)
        put("==== group %c still runs after 60 s\r\n", group);
    CloseHandle(pi.hProcess);
    CloseHandle(pi.hThread);
}

void start(void)
{
    const char *c = GetCommandLineA();
    char group = c[lstrlenA(c) - 1], system[MAX_PATH], a[MAX_PATH], b[MAX_PATH], d[MAX_PATH];
    const char *g;
    HWND window;
    if (group >= '1' && group <= '6' && c[lstrlenA(c) - 2] == ' ') {
        window = CreateWindowExA(0, "STATIC", "icdrv", WS_POPUP | WS_VISIBLE, 0, 0, 320, 240, 0, 0,
                                 GetModuleHandleA(0), 0);
        pump();
        if (group == '1') group_open();
        if (group == '2') group_locate();
        if (group == '3') group_refuse();
        if (group == '4') group_avifile();
        if (group == '5') group_drawdib(window);
        if (group == '6') group_mci(window);
        put("group done\r\n");
        ExitProcess(0);
    }
    DeleteFileA("C:\\PRB\\ICDRV.TXT");
    set_mode(0);
    GetSystemDirectoryA(system, sizeof system);
    wsprintfA(a, "%s\\PRBCODEC.DLL", system);
    wsprintfA(b, "%s\\PRBCODE2.DLL", system);
    wsprintfA(d, "%s\\PRBNONE.DLL", system);
    CopyFileA("C:\\PRB\\PRBCODEC.DLL", a, FALSE);
    CopyFileA("C:\\PRB\\PRBCODEC.DLL", b, FALSE);
    CopyFileA("C:\\PRB\\PRBNONE.DLL", d, FALSE);
    line("VIDC.PRB1", "prbcodec.dll with words");
    line("VIDC.PRB2", "prbcode2.dll");
    line("VIDC.PRB3", "prbcode3.dll");
    line("VIDC.PRB4", "prbnone.dll");
    for (g = "123456"; *g; g++)
        run(*g);
    line("VIDC.PRB1", 0);
    line("VIDC.PRB2", 0);
    line("VIDC.PRB3", 0);
    line("VIDC.PRB4", 0);
    DeleteFileA(a);
    DeleteFileA(b);
    DeleteFileA(d);
    DeleteFileA("C:\\PRB\\MODE.TXT");
    put("done\r\n");
    ExitProcess(0);
}
