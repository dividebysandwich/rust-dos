/* DSWITCH.EXE: what Windows 98 SE shows after a Win16 program sets
 * VGA mode 13h itself between INT 2Fh AX=4001h and AX=4002h (issue
 * 3664). The Magic School Bus Explores the Human Body's setup plays its
 * animation test that way: INT 2Fh AX=4001h, mode 13h through INT 10h
 * with the BIOS data area's equipment bits changed through selector
 * 0040h, the animation drawn at A000h, then INT 2Fh AX=4002h and
 * AX=4006h and InvalidateRect(0) twice, with no INT 10h to set a mode
 * again. Writes C:\PRB\DSWITCH.TXT; the screen at the end shows whether
 * the desktop came back.
 */
#include <windows.h>

/* Windows 4.0's message, which Windows 3.1's headers lack. */
#define WM_DISPLAYCHANGE 0x007E

static HFILE out;
static int display_changes;

static void put(const char *fmt, ...)
{
    char line[256];
    int n = wvsprintf(line, fmt, (LPSTR)(&fmt + 1));
    _lwrite(out, line, n);
}

static void wait_ms(DWORD ms)
{
    DWORD end = GetTickCount() + ms;
    MSG m;
    while (GetTickCount() < end) {
        while (PeekMessage(&m, 0, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessage(&m);
        }
    }
}

static WORD call2f(WORD fn)
{
    WORD r;
    _asm {
        mov ax, fn
        int 2Fh
        mov r, ax
    }
    return r;
}

/* The game's mode set: equipment bits for colour, INT 10h, bits back. */
static void set_mode(WORD mode)
{
    _asm {
        push es
        mov ax, mode
        mov cx, 40h
        mov es, cx
        mov cl, es:[10h]
        and byte ptr es:[10h], 0CFh
        and ah, 30h
        or es:[10h], ah
        xor ah, ah
        int 10h
        mov es:[10h], cl
        pop es
    }
}

static BYTE inb(WORD io_port)
{
    BYTE v;
    _asm {
        mov dx, io_port
        in al, dx
        mov v, al
    }
    return v;
}

static void outb(WORD io_port, BYTE v)
{
    _asm {
        mov dx, io_port
        mov al, v
        out dx, al
    }
}

/* The DAC's 768 bytes, through ports 3C7h and 3C9h. */
static void read_dac(BYTE *dac)
{
    WORD i;
    outb(0x3C7, 0);
    for (i = 0; i < 768; i++)
        dac[i] = inb(0x3C9);
}

/* A palette of 16 new colours, realized in the foreground on the
 * screen: how many DAC bytes that changes. */
static WORD realize_changes(HWND w)
{
    static BYTE before[768], after[768];
    struct {
        WORD version, count;
        PALETTEENTRY e[16];
    } lp;
    HPALETTE pal, old;
    HDC dc;
    WORD i, n = 0;

    lp.version = 0x300;
    lp.count = 16;
    for (i = 0; i < 16; i++) {
        lp.e[i].peRed = (BYTE)(7 + i * 13);
        lp.e[i].peGreen = (BYTE)(250 - i * 11);
        lp.e[i].peBlue = (BYTE)(3 + i * 5);
        lp.e[i].peFlags = PC_NOCOLLAPSE;
    }
    pal = CreatePalette((LOGPALETTE *)&lp);
    read_dac(before);
    dc = GetDC(w);
    old = SelectPalette(dc, pal, FALSE);
    RealizePalette(dc);
    read_dac(after);
    SelectPalette(dc, old, FALSE);
    ReleaseDC(w, dc);
    DeleteObject(pal);
    for (i = 0; i < 768; i++)
        if (before[i] != after[i])
            n++;
    return n;
}

static BYTE bios_mode(void)
{
    BYTE m;
    _asm {
        mov ah, 0Fh
        int 10h
        mov m, al
    }
    return m;
}

long FAR PASCAL proc(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    if (msg == WM_DISPLAYCHANGE)
        display_changes++;
    if (msg == WM_PAINT) {
        PAINTSTRUCT ps;
        HDC dc = BeginPaint(w, &ps);
        TextOut(dc, 10, 10, "DSWITCH: the desktop is back", 28);
        EndPaint(w, &ps);
        return 0;
    }
    return DefWindowProc(w, msg, wp, lp);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    WNDCLASS wc;
    HWND w;
    BYTE _far *screen;
    WORD i;

    out = _lcreat("C:\\PRB\\DSWITCH.TXT", 0);
    wc.style = 0;
    wc.lpfnWndProc = proc;
    wc.cbClsExtra = wc.cbWndExtra = 0;
    wc.hInstance = inst;
    wc.hIcon = 0;
    wc.hCursor = LoadCursor(0, IDC_ARROW);
    wc.hbrBackground = GetStockObject(WHITE_BRUSH);
    wc.lpszMenuName = 0;
    wc.lpszClassName = "DSwitch";
    RegisterClass(&wc);
    w = CreateWindow("DSwitch", "DSWITCH", WS_OVERLAPPEDWINDOW, 100, 100,
                     400, 200, 0, 0, inst, 0);
    ShowWindow(w, SW_SHOW);
    UpdateWindow(w);
    wait_ms(1000);
    put("mode before %02X\r\n", bios_mode());

    put("4001h gives %04X\r\n", call2f(0x4001));
    set_mode(0x2013);
    put("mode in the test %02X\r\n", bios_mode());
    put("screen in the test %d by %d\r\n", GetSystemMetrics(SM_CXSCREEN),
        GetSystemMetrics(SM_CYSCREEN));
    put("RealizePalette in the test changes %u DAC bytes\r\n",
        realize_changes(w));
    screen = (BYTE _far *)MAKELP(LOWORD((DWORD)GetProcAddress(
                 GetModuleHandle("KERNEL"), "__A000H")), 0);
    for (i = 0; i < 64000u; i++)
        screen[i] = (BYTE)(i / 320);
    wait_ms(1500);
    put("4002h gives %04X\r\n", call2f(0x4002));
    put("4006h gives %04X\r\n", call2f(0x4006));
    InvalidateRect(0, 0, 0);
    InvalidateRect(0, 0, 0);
    wait_ms(3000);
    put("mode after %02X\r\n", bios_mode());
    put("WM_DISPLAYCHANGE %d times\r\n", display_changes);
    put("RealizePalette after changes %u DAC bytes\r\n", realize_changes(w));
    put("done\r\n");
    _lclose(out);
    wait_ms(60000);
    return 0;
}
