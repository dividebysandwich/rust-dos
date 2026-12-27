/* ABSRW.EXE: DOS's absolute disk read and write, INT 25h and 26h,
 * called by a Win16 program on Windows 98 SE, with the buffer
 * addressed by selector. Air Command 1.2's setup reads the boot sector
 * of C: this way and drops the flags that INT 25h leaves on the stack
 * with ADD SP,2. For each call this logs CF and AX after it, how far SP
 * moved, the word left on top of the stack, and the start of the
 * buffer, which is filled with CCh before. Writes C:\PRB\ABSRW.TXT.
 * absdisk is __cdecl so that its parameters are on the stack, which
 * its assembly reads before it changes the registers.
 */
#include <windows.h>

static void put(const char *fmt, ...)
{
    char line[256];
    int n = wvsprintf(line, fmt, (LPSTR)(&fmt + 1));
    HFILE out = _lopen("C:\\PRB\\ABSRW.TXT", OF_WRITE);
    _llseek(out, 0, 2);
    _lwrite(out, line, n);
    _lclose(out);
}

static BYTE buf[1024];
static struct {
    DWORD start;
    WORD count;
    WORD off;
    WORD seg;
} packet;

/* SP before the INT, kept in memory: DOS's INT 25h and 26h may change
 * every register but the segment registers. In the small model SS is
 * DGROUP. */
static WORD g_sp;
static WORD g_ax, g_flags, g_moved, g_top;

/* INT 25h (or 26h with `write`) with AL = drive, CX, DX and DS:BX =
 * sel:off. Keeps the results in the g_ variables. */
static void __cdecl absdisk(int write, BYTE drive, WORD cx_in, WORD dx_in,
                    WORD sel, WORD off)
{
    _asm {
        push bp
        push si
        push di
        push ds
        mov ax, write
        mov di, ax
        mov al, drive
        mov cx, cx_in
        mov dx, dx_in
        mov bx, off
        mov si, sel
        mov ds, si
        or di, di
        mov word ptr ss:g_sp, sp
        jnz do_write
        int 25h
        jmp done
    do_write:
        int 26h
    done:
        pushf
        pop si
        mov cx, sp
        mov bx, sp
        mov bx, ss:[bx]
        mov dx, word ptr ss:g_sp
        sub dx, cx
        mov sp, word ptr ss:g_sp
        pop ds
        mov g_ax, ax
        mov g_flags, si
        mov g_moved, dx
        mov g_top, bx
        pop di
        pop si
        pop bp
    }
}

static void report(const char *what)
{
    int i;
    put("%s: CF=%d AX=%04X SP moved by %d, top word %04X\r\n", (LPSTR)what,
        g_flags & 1, g_ax, g_moved, g_top);
    put("  buf 00-0F:");
    for (i = 0; i < 16; i++)
        put(" %02X", buf[i]);
    put("\r\n  buf 10-17:");
    for (i = 16; i < 24; i++)
        put(" %02X", buf[i]);
    put("  1FE: %02X %02X  200: %02X\r\n", buf[0x1FE], buf[0x1FF], buf[0x200]);
}

static void clear(void)
{
    int i;
    for (i = 0; i < sizeof buf; i++)
        buf[i] = 0xCC;
}

static void count_form(int write, BYTE drive, const char *what)
{
    clear();
    absdisk(write, drive, 1, 0, SELECTOROF((BYTE _far *)buf),
            OFFSETOF((BYTE _far *)buf));
    report(what);
}

static void packet_form(BYTE drive, const char *what)
{
    clear();
    packet.start = 0;
    packet.count = 1;
    packet.off = OFFSETOF((BYTE _far *)buf);
    packet.seg = SELECTOROF((BYTE _far *)buf);
    absdisk(0, drive, 0xFFFF, 0, SELECTOROF((BYTE _far *)&packet),
            OFFSETOF((BYTE _far *)&packet));
    report(what);
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    int i;
    _lclose(_lcreat("C:\\PRB\\ABSRW.TXT", 0));
    put("ABSRW: DS=%04X SS=%04X buf at %04X:%04X\r\n", SELECTOROF((void _far *)&i),
        SELECTOROF((void _far *)&i), SELECTOROF((BYTE _far *)buf),
        OFFSETOF((BYTE _far *)buf));
    count_form(0, 3, "INT 25h D: count form");
    packet_form(3, "INT 25h D: packet form");
    count_form(0, 2, "INT 25h C: count form");
    packet_form(2, "INT 25h C: packet form");
    /* No drive Z: on the probe machine. On Windows 98 SE the INT 26h
     * after this read doesn't return, so it comes last. */
    count_form(0, 25, "INT 25h Z: count form");
    clear();
    absdisk(1, 25, 1, 0, SELECTOROF((BYTE _far *)buf),
            OFFSETOF((BYTE _far *)buf));
    report("INT 26h Z: count form");
    put("done\r\n");
    return 0;
}
