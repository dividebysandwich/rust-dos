/* What ChangeDisplaySettingsA does on Windows 98 with a DEVMODEA whose
   dmFields name the width and height but whose dmPelsWidth and
   dmPelsHeight are 0, as Edmark's Trudy's Time & Place House sends it
   when it quits to put the desktop's mode back. Each call is made with
   CDS_TEST, then for real, and the screen's size and depth are logged
   after it. The log is C:\CDS0\CDS0.TXT; its last line is "done". */
#include <windows.h>

static void put(const char *s)
{
    DWORD n;
    HANDLE out = CreateFileA("C:\\CDS0\\CDS0.TXT", GENERIC_WRITE, 0, NULL,
                             OPEN_ALWAYS, 0, NULL);
    SetFilePointer(out, 0, NULL, FILE_END);
    WriteFile(out, s, lstrlenA(s), &n, NULL);
    CloseHandle(out);
}

static void zero(void *p, UINT n)
{
    BYTE *b = p;
    while (n--)
        *b++ = 0;
}

/* The screen's size and depth now. */
static void screen(const char *when)
{
    char line[200];
    HDC dc = GetDC(NULL);
    wsprintfA(line, "%s: screen %dx%d, %d bits\r\n", when,
              GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN),
              GetDeviceCaps(dc, BITSPIXEL));
    ReleaseDC(NULL, dc);
    put(line);
}

/* ChangeDisplaySettingsA with dmFields `fields`, the given sizes and
   depth, and `flags`; first with CDS_TEST, then with `flags`. */
static void change(const char *what, DWORD fields, DWORD w, DWORD h,
                   DWORD bpp, DWORD flags)
{
    char line[200];
    DEVMODEA dm;
    LONG test, real;
    zero(&dm, sizeof dm);
    dm.dmSize = 0x94;
    dm.dmFields = fields;
    dm.dmPelsWidth = w;
    dm.dmPelsHeight = h;
    dm.dmBitsPerPel = bpp;
    test = ChangeDisplaySettingsA(&dm, CDS_TEST);
    real = ChangeDisplaySettingsA(&dm, flags);
    wsprintfA(line, "%s: fields %08lX %lux%lu %lu bits, flags %lu: "
              "CDS_TEST %ld, call %ld\r\n",
              what, fields, w, h, bpp, flags, test, real);
    put(line);
    screen(what);
}

void start(void)
{
    const DWORD WH = DM_PELSWIDTH | DM_PELSHEIGHT;
    const DWORD WHB = WH | DM_BITSPERPEL;
    screen("start");
    /* What the game does: 640x480 full screen, then 0x0 to go back. */
    change("640x480", WH, 640, 480, 0, CDS_FULLSCREEN);
    change("0x0", WH, 0, 0, 0, 0);
    change("800x600", WH, 800, 600, 0, CDS_FULLSCREEN);
    change("0x0 again", WH, 0, 0, 0, 0);
    /* One of the two sizes 0, then the depth 0 with its field alone and
       beside sizes that aren't 0, then no fields; each from 800x600. */
    change("800x600 b", WH, 800, 600, 0, CDS_FULLSCREEN);
    change("0x600", WH, 0, 600, 0, 0);
    change("800x600 c", WH, 800, 600, 0, CDS_FULLSCREEN);
    change("800x0", WH, 800, 0, 0, 0);
    change("800x600 d", WH, 800, 600, 0, CDS_FULLSCREEN);
    change("bpp 0", DM_BITSPERPEL, 0, 0, 0, 0);
    change("800x600 e", WH, 800, 600, 0, CDS_FULLSCREEN);
    change("800x600 0 bits", WH | DM_BITSPERPEL, 800, 600, 0, 0);
    change("800x600 f", WH, 800, 600, 0, CDS_FULLSCREEN);
    change("no fields", 0, 0, 0, 0, 0);
    /* From 800x600 at 16 bits, where the screen's depth isn't the
       desktop's: whether a depth of 0, and a field left out, take the
       desktop's value or the screen's. */
    change("800x600x16", WHB, 800, 600, 16, CDS_FULLSCREEN);
    change("800x600 0 bits b", WHB, 800, 600, 0, 0);
    change("800x600x16 b", WHB, 800, 600, 16, CDS_FULLSCREEN);
    change("640x480 no depth", WH, 640, 480, 0, 0);
    change("800x600x16 c", WHB, 800, 600, 16, CDS_FULLSCREEN);
    change("640 wide x16", DM_PELSWIDTH | DM_BITSPERPEL, 640, 0, 16, 0);
    change("800x600x16 d", WHB, 800, 600, 16, CDS_FULLSCREEN);
    change("600 high x16", DM_PELSHEIGHT | DM_BITSPERPEL, 0, 600, 16, 0);
    change("800x600x16 e", WHB, 800, 600, 16, CDS_FULLSCREEN);
    change("no fields b", 0, 0, 0, 0, 0);
    ChangeDisplaySettingsA(NULL, 0);
    screen("NULL");
    put("done\r\n");
    ExitProcess(0);
}
