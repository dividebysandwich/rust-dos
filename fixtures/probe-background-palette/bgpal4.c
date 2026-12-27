/* bgpal4: palettes deleted while a DC has them, and what a palette in
   front does to those behind when it is realized again. See README.md.
   Writes C:\PRB\BGPAL4.TXT. */
#define BGPAL4
#include "bgpal3.c"

/* Delete the palette `a`, in front, while a DC has it, in one of these
   ways, and then make two palettes. */
static void selected(BYTE f)
{
    static const char *names[] = {
        "a memory DC has it, then DeleteDC",
        "a memory DC has it, then another is selected",
        "a window's DC has it, then another is selected",
        "a memory DC's saved state has it, then DeleteDC",
        "a memory DC has it, then DeleteDC, and DeleteObject again",
        "a memory DC of a 16-bit mode has it, then DeleteDC",
    };
    HPALETTE a, b, c, stock = GetStockObject(DEFAULT_PALETTE);
    HDC dc, win;
    int i;
    for (i = 0; i < 6; i++) {
        a = begin(names[i], 236, f);
        if (i == 5)
            mode(16, 640, 480);
        win = GetDC(other);
        dc = i == 2 ? win : CreateCompatibleDC(win);
        SelectPalette(dc, a, TRUE);
        if (i == 3) {
            SaveDC(dc);
            SelectPalette(dc, stock, TRUE);
        }
        say("DeleteObject", DeleteObject(a));
        say("its type", GetObjectType(a));
        if (i == 1 || i == 2)
            say("deselected", (UINT)SelectPalette(dc, stock, TRUE));
        say("its type", GetObjectType(a));
        if (i != 2)
            DeleteDC(dc);
        ReleaseDC(other, win);
        say("its type", GetObjectType(a));
        if (i == 4)
            say("DeleteObject again", DeleteObject(a));
        if (i == 5) {
            mode(8, 640, 480);
            front(dialog);
        }
        b = make(236, 0x77, f, 0);
        c = make(236, 0x33, f, 0);
        step("new, behind", 'w', owner, b, 236, 0);
        step("third, behind", 'w', owner, c, 236, 0);
        DeleteObject(a);
        DeleteObject(b);
        DeleteObject(c);
    }
}

/* What colours that aren't the palette's draw as in a DIB behind. */
static void statics(HWND w, HPALETTE p)
{
    static const COLORREF colors[8] = {0xffffff, 0x0000ff, 0x000000, 0xc0c0c0,
                                       0xfefefe, 0x0101fe, 0x5a7703, 0x5a3303};
    char buf[80];
    HDC dc = GetDC(w);
    HPALETTE old = SelectPalette(dc, p, TRUE);
    int i;
    fill_info(8);
    rgb_info.h = pal_info.h;
    for (i = 0; i < 8; i++) {
        rgb_info.color[i].rgbRed = GetRValue(colors[i]);
        rgb_info.color[i].rgbGreen = GetGValue(colors[i]);
        rgb_info.color[i].rgbBlue = GetBValue(colors[i]);
    }
    SetDIBitsToDevice(dc, 0, 0, 8, 1, 0, 0, 0, 1, line_bits,
                      (BITMAPINFO *)&rgb_info, DIB_RGB_COLORS);
    read_row(w, 8);
    put("  static colours");
    for (i = 0; i < 8; i++) {
        wsprintfA(buf, " %06lx@%d", colors[i], row[i]);
        put(buf);
    }
    put("\r\n");
    SelectPalette(dc, old, TRUE);
    ReleaseDC(w, dc);
}

static void again(BYTE f)
{
    HPALETTE a, b, c, d;
    int i;
    a = begin("the one in front realized again", 100, f);
    b = make(50, 0x77, f, 0);
    c = make(50, 0x33, f, 0);
    d = make(120, 0x44, f, 0);
    step("new, behind", 'w', owner, b, 50, 0);
    step("old, front again", 'w', dialog, a, 100, 0);
    step("third, behind", 'w', owner, c, 50, 0);
    for (i = 0; i < 50; i++)
        color(&lp.e[i], i, 0x99, f);
    say("AnimatePalette", AnimatePalette(b, 0, 50, lp.e));
    system_runs();
    step("new again", 'w', owner, b, 50, 0);
    statics(owner, b);
    UnrealizeObject(a);
    step("old unrealized, front", 'w', dialog, a, 100, 0);
    step("new again", 'w', owner, b, 50, 0);
    step("fourth, front", 'w', dialog, d, 120, 0);
    look("old, behind and not realized", owner, a, 100);
    statics(owner, a);
    DeleteObject(a);
    DeleteObject(b);
    DeleteObject(c);
    DeleteObject(d);
}

/* A palette behind goes, and the one in front is realized again without a
   change: are its entries free for the next one behind? */
static void gone(BYTE f)
{
    HPALETTE a, b, filler;
    int i;
    a = begin("deleted behind, the one in front realized again", 100, f);
    for (i = 0; i < 4; i++) {
        b = make(50, 0x44 + 0x11 * i, f, 0);
        step("new, behind", 'w', owner, b, 50, 0);
        DeleteObject(b);
        filler = make(8, 0x22, f, 0);
        step("old, front again", 'w', dialog, a, 100, 0);
        DeleteObject(filler);
    }
    DeleteObject(a);
}

/* Two palettes behind have the same colours, and the first one goes. */
static void shared(void)
{
    HPALETTE a, b, c, d;
    a = begin("two behind with the same colours, the first deleted", 100, 0);
    b = make(50, 0x77, 0, 0);
    c = make(50, 0x77, 0, 0);
    d = make(120, 0x33, 0, 0);
    step("first, behind", 'w', owner, b, 50, 0);
    step("second, behind", 'w', other, c, 50, 0);
    DeleteObject(b);
    step("old, front again", 'w', dialog, a, 100, 0);
    step("third, behind", 'w', owner, d, 120, 0);
    look("second", other, c, 50);
    step("second again", 'w', other, c, 50, 0);
    DeleteObject(a);
    DeleteObject(c);
    DeleteObject(d);
}

/* A palette behind that took its entries goes, and another one behind has
   them only as the nearest colours, or names them with PC_EXPLICIT: does it
   keep them? */
static void unshared(int explicits)
{
    HPALETTE a, b, c, d;
    int i, n = explicits ? 256 : 100;
    a = begin(explicits ? "explicit entries beside a deleted one"
                        : "nearest colours beside a deleted one", 100, 0);
    b = make(136, 0x77, 0, 0);
    d = make(136, 0x33, 0, 0);
    lp.n = (WORD)n;
    for (i = 0; i < n; i++) {
        color(&lp.e[i], i, 0x77, 0);
        lp.e[i].peBlue++;
        if (explicits) {
            lp.e[i].peRed = (BYTE)i;
            lp.e[i].peGreen = lp.e[i].peBlue = 0;
            lp.e[i].peFlags = PC_EXPLICIT;
        }
    }
    c = CreatePalette((LOGPALETTE *)&lp);
    step("first, behind", 'w', owner, b, 136, 0);
    step("second, behind", 'w', other, c, n, 0);
    look("second", other, c, n);
    DeleteObject(b);
    step("old, front again", 'w', dialog, a, 100, 0);
    step("third, behind", 'w', owner, d, 136, 0);
    DeleteObject(a);
    DeleteObject(c);
    DeleteObject(d);
}

/* Two behind, and the last one realized goes: does the first one keep its
   entries when the one in front is realized again? In front only the first
   `reserved` entries are PC_RESERVED. */
static void last_goes(BYTE f, int reserved)
{
    char buf[80];
    HPALETTE a, b, c, d;
    int i;
    wsprintfA(buf, "two behind, the last one deleted, %d reserved in front,",
              reserved);
    a = begin(buf, 100, f);
    if (reserved) {
        DeleteObject(a);
        lp.n = 100;
        for (i = 0; i < 100; i++)
            color(&lp.e[i], i, 0x11, i < reserved ? PC_RESERVED : 0);
        a = CreatePalette((LOGPALETTE *)&lp);
        step("mixed, front", 'w', dialog, a, 100, 0);
    }
    b = make(50, 0x77, f, 0);
    c = make(50, 0x55, f, 0);
    d = make(60, 0x33, f, 0);
    step("first, behind", 'w', owner, b, 50, 0);
    step("second, behind", 'w', other, c, 50, 0);
    DeleteObject(c);
    step("old, front again", 'w', dialog, a, 100, 0);
    step("third, behind", 'w', other, d, 60, 0);
    look("first", owner, b, 50);
    step("first again", 'w', owner, b, 50, 0);
    DeleteObject(a);
    DeleteObject(b);
    DeleteObject(d);
}

/* One picture after another behind: the last palette realized goes, the
   next one is realized behind, and only then the one in front again. Or the
   last one realized stays, and is unrealized or gets new colours. */
static void next_picture(int how)
{
    static const char *names[] = {"deleted, the next behind, then front",
                                  "last one unrealized, then front",
                                  "last one with new colours, then front"};
    HPALETTE a, b, c;
    int i;
    a = begin(names[how], 100, 0);
    b = make(50, 0x44, 0, 0);
    step("first, behind", 'w', owner, b, 50, 0);
    for (i = 0; i < 3; i++) {
        if (how == 0) {
            DeleteObject(b);
            b = make(50, 0x55 + 0x11 * i, 0, 0);
            step("next, behind", 'w', owner, b, 50, 0);
        } else if (how == 1) {
            UnrealizeObject(b);
        } else {
            int k;
            for (k = 0; k < 50; k++)
                color(&lp.e[k], k, 0x55 + 0x11 * i, 0);
            SetPaletteEntries(b, 0, 50, lp.e);
        }
        step("old, front again", 'w', dialog, a, 100, 0);
        if (how)
            step("again, behind", 'w', owner, b, 50, 0);
    }
    c = make(60, 0x33, 0, 0);
    step("last, behind", 'w', other, c, 60, 0);
    DeleteObject(a);
    DeleteObject(b);
    DeleteObject(c);
}

/* One goes that was behind: with which flags do the windows hear of it when
   the one in front is realized again? With `before`, that one is realized
   once more before the deletion, so it is the last one realized. */
static void told(BYTE front_flags, BYTE behind_flags, int before)
{
    char buf[80];
    HPALETTE a, b, c;
    wsprintfA(buf, "%s behind with flags %d", before ? "last in front," : "gone,",
              behind_flags);
    a = begin(buf, 100, front_flags);
    b = make(50, 0x77, behind_flags, 0);
    c = make(50, 0x33, behind_flags, 0);
    step("new, behind", 'w', owner, b, 50, 0);
    if (before)
        step("old, front again", 'w', dialog, a, 100, 0);
    DeleteObject(b);
    step("old, front again", 'w', dialog, a, 100, 0);
    step("third, behind", 'w', owner, c, 50, 0);
    DeleteObject(a);
    DeleteObject(c);
}

/* Entries with PC_EXPLICIT, in front and behind: the colours of a DIB. */
static void explicits(void)
{
    HPALETTE a, b;
    int i;
    a = begin("explicit entries", 100, 0);
    lp.n = 256;
    for (i = 0; i < 256; i++) {
        lp.e[i].peRed = (BYTE)i;
        lp.e[i].peGreen = lp.e[i].peBlue = 0;
        lp.e[i].peFlags = PC_EXPLICIT;
    }
    b = CreatePalette((LOGPALETTE *)&lp);
    step("explicit, behind", 'w', owner, b, 256, 0);
    statics(owner, b);
    step("explicit, front", 'w', dialog, b, 256, 0);
    statics(dialog, b);
    for (i = 0; i < 100; i++)
        color(&lp.e[i], i, 0x77, 0);
    lp.n = 200;
    DeleteObject(b);
    b = CreatePalette((LOGPALETTE *)&lp);
    step("old, front again", 'w', dialog, a, 100, 0);
    step("half explicit, behind", 'w', owner, b, 200, 0);
    statics(owner, b);
    DeleteObject(a);
    DeleteObject(b);
}

/* After a mode of 16 bits, make palettes until one has the deleted one's
   handle, and realize that behind. */
static void deep(BYTE f)
{
    HPALETTE a, p[64];
    int i, n;
    a = begin("deleted, 16 bits and back, until its handle comes", 236, f);
    DeleteObject(a);
    mode(16, 640, 480);
    mode(8, 640, 480);
    front(dialog);
    for (n = 0; n < 64; n++) {
        p[n] = make(236, 0x77, f, 0);
        if (p[n] == a)
            break;
    }
    say("palettes made", n);
    if (n < 64)
        step("the one with the handle", 'w', owner, p[n], 236, 0);
    for (i = 0; i <= n && i < 64; i++)
        DeleteObject(p[i]);
}

void __stdcall start(void)
{
    WNDCLASSA wc;
    char buf[80];

    memset(&wc, 0, sizeof(wc));
    wc.lpfnWndProc = proc;
    wc.hInstance = GetModuleHandleA(NULL);
    wc.hbrBackground = GetStockObject(BLACK_BRUSH);
    wc.lpszClassName = "bgpal";
    RegisterClassA(&wc);
    out = CreateFileA("C:\\PRB\\BGPAL4.TXT", GENERIC_WRITE, FILE_SHARE_READ,
                      NULL, CREATE_ALWAYS, 0, NULL);
    wsprintfA(buf, "Windows %08lx\r\n", GetVersion());
    put(buf);
    mode(8, 640, 480);
    other = CreateWindowA("bgpal", "other", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                          20, 310, 400, 100, NULL, NULL, wc.hInstance, NULL);
    owner = CreateWindowA("bgpal", "owner", WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                          20, 20, 400, 130, NULL, NULL, wc.hInstance, NULL);
    dialog = CreateWindowA("bgpal", "dialog", WS_POPUP | WS_CAPTION | WS_VISIBLE,
                           20, 160, 400, 130, owner, NULL, wc.hInstance, NULL);
    pump();
    selected(5);
    selected(0);
    again(5);
    again(0);
    gone(5);
    gone(0);
    shared();
    unshared(0);
    unshared(1);
    last_goes(0, 0);
    last_goes(5, 0);
    last_goes(0, 10);
    next_picture(0);
    next_picture(1);
    next_picture(2);
    told(0, 1, 0);
    told(1, 0, 0);
    told(0, 4, 0);
    told(4, 4, 0);
    told(1, 1, 0);
    told(0, 0, 1);
    told(5, 5, 1);
    explicits();
    deep(5);
    deep(0);
    put("done\r\n");
    CloseHandle(out);
    ExitProcess(0);
}
