/* DPMOUSE.EXE: INT 33h from a DPMI client in protected mode. A 16-bit
 * client, or a 32-bit one with the argument 32, gives the mouse driver
 * pointers by selector: an event handler (AX=000Ch, 0014h, 0018h), the
 * cursor's shape (0009h) and a state buffer (0016h, 0017h). It logs the
 * registers the handler gets for real mouse events, which MOVER.EXE
 * makes, and the handler that the driver gives real mode, with AX=0014h
 * through INT 31h AX=0300h. The 16-bit client writes C:\PRB\DPMOUSE.TXT,
 * and the 32-bit one adds to it. */
#include <dos.h>
#include <fcntl.h>
#include <i86.h>
#include <string.h>

typedef unsigned short W;
typedef unsigned long D;

static int bits32;
static int out;

/* What the handler got. */
volatile W calls, h_ax, h_bx, h_cx, h_dx, h_si, h_di, h_ds, h_es, h_ss, h_cs, h_fl;
volatile W h_fs, h_gs, h_vi;
/* Whether the handler asks for the virtual interrupt state. */
W ask_vi;
static W data_sel, code_sel;
/* Another selector of the data segment, which `wait` runs with. */
static W data_alias;

/* DOS takes EDX and ECX from a 32-bit client. */
static void write(int file, const char *s, W n);
#pragma aux write = \
    ".386" \
    "movzx edx, dx" \
    "movzx ecx, cx" \
    "mov ah, 40h" \
    "int 21h" \
    parm [bx] [dx] [cx] modify [ax cx dx];

static void put(const char *s)
{
    write(out, s, strlen(s));
}

static void lseek_end(int file);
#pragma aux lseek_end = \
    "xor cx, cx" \
    "xor dx, dx" \
    "mov ax, 4202h" \
    "int 21h" \
    parm [bx] modify [ax cx dx];

/* DOS closes the log. The C library's own exit loads a segment. */
static void end(void);
#pragma aux end = "mov ax, 4C00h" "int 21h" aborts;

static void hex(W v)
{
    static const char d[] = "0123456789ABCDEF";
    char b[5];
    b[0] = d[v >> 12];
    b[1] = d[v >> 8 & 15];
    b[2] = d[v >> 4 & 15];
    b[3] = d[v & 15];
    b[4] = 0;
    put(b);
}

static void item(const char *name, W v)
{
    put(name);
    put("=");
    hex(v);
    put(" ");
}

static void line(void)
{
    put("\r\n");
    _dos_commit(out);
}

/* The registers of INT 33h, called with ES:(E)DX. */
static W r_ax, r_bx, r_cx, r_dx, r_es, r_cf;
static D r_edx;

extern void int33(void);
#pragma aux int33 = \
    "push es" \
    "mov es, r_es" \
    ".386" \
    "mov edx, r_edx" \
    "mov ax, r_ax" \
    "mov bx, r_bx" \
    "mov cx, r_cx" \
    "int 33h" \
    "mov r_ax, ax" \
    "mov r_bx, bx" \
    "mov r_cx, cx" \
    "mov r_edx, edx" \
    "mov r_dx, dx" \
    "mov r_es, es" \
    "pop es" \
    modify [ax bx cx dx];

/* INT 31h's real-mode call structure. */
static struct {
    D edi, esi, ebp, zero, ebx, edx, ecx, eax;
    W fl, es, ds, fs, gs, ip, cs, sp, ss;
} rm;

static W call_31(W fn, W bl);
#pragma aux call_31 = \
    ".386" \
    "push es" \
    "push ds" \
    "pop es" \
    "xor cx, cx" \
    "mov edi, offset rm" \
    "and edi, 0ffffh" \
    "int 31h" \
    "sbb ax, ax" \
    "pop es" \
    parm [ax] [bx] value [ax] modify [bx cx dx di];

/* The event handlers (handler.asm). */
extern void handler(void);
extern void handler32(void);
extern void set_ds(W alias, W ds);

static W cs_now(void);
#pragma aux cs_now = "mov ax, cs" value [ax];
static W ds_now(void);
#pragma aux ds_now = "mov ax, ds" value [ax];
static W ss_now(void);
#pragma aux ss_now = "mov ax, ss" value [ax];

static W alias_of(W sel);
#pragma aux alias_of = "mov ax, 0Ah" "int 31h" parm [bx] value [ax];

static void (__far *entry)(void);
static W host_seg;
static W switch_modes(W flags);
#pragma aux switch_modes = \
    "push es" \
    "mov es, host_seg" \
    "call dword ptr entry" \
    "sbb ax, ax" \
    "pop cx" \
    parm [ax] value [ax] modify [bx cx dx si di es];

/* A selector as what it is. */
static void selector(const char *name, W v)
{
    put(name);
    put(v == 0 ? "=0 " : (v | 3) == (code_sel | 3) ? "=code " : (v | 3) == (data_sel | 3) ? "=data "
        : data_alias && (v | 3) == (data_alias | 3) ? "=alias " : "=other ");
}

static void result(const char *what)
{
    put(what);
    put(": ");
    item("ax", r_ax);
    item("bx", r_bx);
    item("cx", r_cx);
    line();
}

/* INT 33h in real mode: the handler the driver has, which it loses. */
static W real_mask, real_seg, real_off;
static void real_handler(void)
{
    memset(&rm, 0, sizeof rm);
    rm.eax = 0x14;
    put("  real mode's AX=0014h: ");
    item("cf", call_31(0x300, 0x33) & 1);
    real_mask = (W)rm.ecx;
    real_seg = rm.es;
    real_off = (W)rm.edx;
    item("mask", real_mask);
    put(real_seg | real_off ? "a handler " : "no handler ");
    put(real_seg == code_sel || real_seg == data_sel ? "by selector" : "");
    line();
}

/* Wait for the driver to call the handler: for `mask` events until it has
 * come `n` times, 30 seconds at most. MOVER.EXE moves the mouse and
 * clicks. The first call's registers are logged. */
static void events(W n)
{
    W __far *ticks = MK_FP(0x40, 0x6C);
    W start = *ticks;
    while (calls < n && (W)(*ticks - start) < 546)
        ;
    put("  events: ");
    put(calls >= n ? "called " : calls ? "called too rarely " : "never called ");
    if (calls) {
        item("ax", h_ax);
        item("bx", h_bx);
        put(h_cx < 640 && h_dx < 480 ? "a position in cx, dx " : "no position in cx, dx ");
        selector("ds", h_ds);
        selector("es", h_es);
        selector("ss", h_ss);
        selector("caller", h_cs);
        item("if", h_fl >> 9 & 1);
        item("cpl", h_cs & 3);
    }
    line();
}

/* Wait for a call of the handler with the alias in DS, ES, FS and GS. */
static void wait(void);
#pragma aux wait = \
    ".386" \
    "push ds" "push es" "push fs" "push gs" \
    "mov ax, data_alias" \
    "mov ds, ax" "mov es, ax" "mov fs, ax" "mov gs, ax" \
    "mov calls, 0" \
    "mov ecx, 40000000h" \
    "again: cmp calls, 0" \
    "jne over" \
    "dec ecx" \
    "jnz again" \
    "over: pop gs" "pop fs" "pop es" "pop ds" \
    modify [ax cx];

/* The same with interrupts off (CLI), and AX=0003h asked all the time, for
 * about `n` thousand times. */
static void wait_off(W n);
#pragma aux wait_off = \
    ".386" \
    "movzx esi, si" \
    "shl esi, 10" \
    "cli" \
    "again: mov ax, 3" \
    "int 33h" \
    "cmp calls, 0" \
    "jne over" \
    "dec esi" \
    "jnz again" \
    "over: sti" \
    parm [si] modify [ax bx cx dx si];

/* What the last call of the handler had, apart from its event. */
static void rest(void)
{
    put(calls ? "  called " : "  not called ");
    if (calls) {
        selector("ds", h_ds);
        selector("es", h_es);
        selector("fs", h_fs);
        selector("gs", h_gs);
        item("if", h_fl >> 9 & 1);
        item("virtual if", h_vi);
    }
    line();
}

static void old_one(void)
{
    put("  the old one: ");
    item("mask", r_cx);
    selector("es", r_es);
    item("es", r_es < 0x2000 && r_es != 0x1234 ? 0 : r_es);
    put(r_dx == (W)handler ? "handler A" : r_dx == (W)handler32 ? "handler B" : r_dx ? "" : "offset 0");
    if (r_dx == 0x5678)
        put("5678h");
    line();
}

static unsigned char state[1024];
static W shape[32];

static void set(W fn, W cx, W es, W dx)
{
    r_ax = fn;
    r_bx = 0;
    r_cx = cx;
    r_es = es;
    r_edx = 0x00000000UL | dx;
    int33();
}

static W screen_sel;
static W segment_sel(W seg);
#pragma aux segment_sel = "mov ax, 2" "int 31h" parm [bx] value [ax];
static void mode(W ax);
#pragma aux mode = "int 10h" parm [ax] modify [bx cx dx si di];

/* Show the cursor and count the pixels that aren't black: the most of 40
 * looks, since the mouse moves meanwhile. */
static void drawn(const char *what)
{
    unsigned char __far *p = MK_FP(screen_sel, 0);
    W i, j, n, most = 0;

    set(1, 0, 0, 0);
    r_ax = 4;
    r_cx = 320;
    r_edx = 100;
    int33();
    for (j = 0; j < 40; ++j) {
        for (i = n = 0; i < 64000; ++i)
            n += p[i] != 0;
        if (n > most)
            most = n;
    }
    set(2, 0, 0, 0);
    put(what);
    put(": ");
    item("pixels", most);
    line();
}

static W handler_offset(void)
{
    return bits32 ? (W)handler32 : (W)handler;
}

void main(int argc, char **argv)
{
    union REGS r;
    struct SREGS s;
    void __near *host;
    W i, n;

    bits32 = argc > 1;
    if (!bits32)
        _dos_creat("C:\\PRB\\DPMOUSE.TXT", 0, &out);
    else if (!_dos_open("C:\\PRB\\DPMOUSE.TXT", 1, &out))
        lseek_end(out);
    r.x.ax = 0x1687;
    int86x(0x2F, &r, &r, &s);
    if (r.x.ax) {
        put("no DPMI host\r\ndone\r\n");
        end();
    }
    entry = (void (__far *)(void))MK_FP(s.es, r.x.di);
    if (r.x.si && _dos_allocmem(r.x.si, &host)) {
        put("no memory for the host\r\ndone\r\n");
        end();
    }
    host_seg = (W)host;
    if (switch_modes(bits32)) {
        put("the switch failed\r\ndone\r\n");
        end();
    }
    code_sel = cs_now();
    data_sel = ds_now();
    set_ds(alias_of(code_sel), data_sel);
    put(bits32 ? "a 32-bit client\r\n" : "a 16-bit client\r\n");

    set(0, 0, 0, 0);
    result("AX=0000h");
    real_handler();
    set(0x0C, 0x1F, code_sel, handler_offset());
    put("AX=000Ch with a handler by selector");
    line();
    real_handler();
    calls = 0;
    set(0x0C, 0x01, code_sel, handler_offset());
    put("AX=000Ch for motion");
    line();
    events(1);
    calls = 0;
    set(0x0C, 0x02, code_sel, handler_offset());
    put("AX=000Ch for the left button");
    line();
    events(3);

    set(0x0C, 0x0A, code_sel, handler_offset());
    set(0x14, 0x15, code_sel, handler_offset());
    result("AX=0014h in its place");
    put("  the old one: ");
    selector("es", r_es);
    put(r_dx == handler_offset() ? "the offset given" : r_dx ? "another offset" : "offset 0");
    line();
    set(0x14, 0, 0, 0);
    result("AX=0014h with no handler");
    put("  the old one: ");
    selector("es", r_es);
    put(r_dx == handler_offset() ? "the offset given" : r_dx ? "another offset" : "offset 0");
    line();
    real_handler();

    set(0x0C, 0x1F, code_sel, handler_offset());
    set(0x0C, 0, 0, 0);
    put("AX=000Ch with mask 0 and a null handler");
    line();
    real_handler();
    set(0x0C, 0x1F, code_sel, handler_offset());
    set(0, 0, 0, 0);
    put("a reset after AX=000Ch");
    line();
    real_handler();

    set(0x18, 0x21, code_sel, handler_offset());
    result("AX=0018h, a handler for a key");
    r_ax = 0x19;
    r_cx = 0x21;
    r_bx = 0;
    r_es = 0;
    r_edx = 0;
    int33();
    result("AX=0019h");
    put("  BX:DX or ES:DX: ");
    selector("bx", r_bx);
    selector("es", r_es);
    put(r_dx == handler_offset() ? "the offset given" : r_dx ? "another offset" : "offset 0");
    line();

    for (i = 0; i < 32; ++i)
        shape[i] = i < 16 ? 0xFFFF : 0;
    set(0x09, 0, data_sel, (W)shape);
    put("AX=0009h with a shape by selector: back");
    line();

    set(0x15, 0, 0, 0);
    n = r_bx;
    put("AX=0015h: ");
    put(n && n <= sizeof state ? "a size that fits" : "no size, or a large one");
    line();
    if (n && n <= sizeof state) {
        for (i = 0; i < sizeof state; ++i)
            state[i] = 0xC5;
        r_ax = 4; /* the cursor to 50, 40, which the state holds */
        r_cx = 0x50;
        r_edx = 0x40;
        int33();
        r_ax = 0x16;
        r_bx = n;
        r_es = data_sel;
        r_edx = (W)state;
        int33();
        for (i = 0; i < sizeof state && state[i] == 0xC5; ++i)
            ;
        put("AX=0016h into a buffer by selector: ");
        put(i < n ? "written" : "not written");
        line();
        r_ax = 4;
        r_cx = 0x10;
        r_edx = 0x18;
        int33();
        r_ax = 0x17;
        r_bx = n;
        r_es = data_sel;
        r_edx = (W)state;
        int33();
        set(3, 0, 0, 0);
        put("AX=0017h, then the position: ");
        item("cx", r_cx);
        item("dx", r_dx);
        line();
        /* Handlers for the middle button, which never comes. */
        set(0x0C, 0x40, code_sel, (W)handler);
        result("AX=000Ch with handler A, mask 40h");
        r_ax = 0x16;
        r_bx = n;
        r_es = data_sel;
        r_edx = (W)state;
        int33();
        result("AX=0016h");
        set(0x0C, 0x20, code_sel, (W)handler32);
        r_ax = 0x17;
        r_bx = n;
        r_es = data_sel;
        r_edx = (W)state;
        int33();
        result("handler B with mask 20h, then AX=0017h");
        set(0x14, 0, 0, 0);
        old_one();
    }
    r_ax = 9;
    r_bx = 3;
    r_cx = 5;
    r_es = data_sel;
    r_edx = (W)shape;
    int33();
    result("AX=0009h with the hot spot 3, 5");
    r_ax = 0x2A;
    r_bx = r_cx = 0;
    int33();
    result("AX=002Ah");
    set(0x0C, 0x40, code_sel, (W)handler);
    set(0, 0, 0, 0);
    set(0x14, 0, 0, 0);
    put("handler A, AX=0000h, then AX=0014h");
    line();
    old_one();
    memset(&rm, 0, sizeof rm);
    rm.eax = 0x0C;
    rm.ecx = 0x40;
    rm.edx = 0x5678;
    rm.es = 0x1234;
    call_31(0x300, 0x33);
    set(0x14, 0, 0, 0);
    put("real mode's AX=000Ch with 1234:5678, then AX=0014h");
    line();
    old_one();

    /* What the cursor draws in mode 13h: the default one, and a shape by
     * selector that is a block. */
    mode(0x13);
    screen_sel = segment_sel(0xA000);
    set(0, 0, 0, 0);
    drawn("the default cursor in mode 13h");
    for (i = 0; i < 32; ++i)
        shape[i] = i < 16 ? 0 : i < 20 ? 0xFFFF : 0;
    set(0x09, 0, data_sel, (W)shape);
    drawn("AX=0009h with 4 full rows by selector");
    set(0, 0, 0, 0);
    mode(3);

    data_alias = alias_of(data_sel);
    ask_vi = 1;
    calls = 0;
    set(0x0C, 0x01, code_sel, handler_offset());
    put("motion with another selector in DS, ES, FS and GS");
    line();
    wait();
    rest();
    set(0x0C, 0, 0, 0);
    calls = 0;
    set(0x0C, 0x01, code_sel, handler_offset());
    put("motion with interrupts off and AX=0003h");
    line();
    wait_off(400);
    rest();
    set(0x0C, 0, 0, 0);
    put(bits32 ? "done\r\n" : "\r\n");
    end();
}
