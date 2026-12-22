/* RECT16.EXE and RECT32.EXE: what USER's and USER32's SubtractRect do.
   Each line has the two rectangles, the return value and the destination,
   which holds 7777h everywhere before the call. The 16-bit program
   starts the 32-bit one, which ends the log C:\RECT.LOG. */
#include <windows.h>

#ifdef __386__
#define BITS 32
#else
#define BITS 16
#endif

static HFILE log_file;

static void say(const char *text)
{
    _lwrite(log_file, text, lstrlen(text));
}

static const struct {
    const char *name;
    int a[4], b[4];
} cases[] = {
    {"no overlap", {10, 10, 50, 40}, {60, 10, 90, 40}},
    {"touching", {10, 10, 50, 40}, {50, 10, 90, 40}},
    {"equal", {10, 10, 50, 40}, {10, 10, 50, 40}},
    {"covered", {10, 10, 50, 40}, {0, 0, 90, 90}},
    {"left cut", {10, 10, 50, 40}, {0, 0, 20, 90}},
    {"right cut", {10, 10, 50, 40}, {30, 10, 90, 40}},
    {"top cut", {10, 10, 50, 40}, {10, 0, 50, 20}},
    {"bottom cut", {10, 10, 50, 40}, {0, 30, 90, 90}},
    {"all but a column", {10, 10, 50, 40}, {10, 10, 49, 40}},
    {"corner cut", {10, 10, 50, 40}, {0, 0, 20, 20}},
    {"side, not all of it", {10, 10, 50, 40}, {10, 20, 20, 30}},
    {"band across", {10, 10, 50, 40}, {20, 0, 30, 90}},
    {"band along", {10, 10, 50, 40}, {0, 20, 90, 30}},
    {"hole", {10, 10, 50, 40}, {20, 20, 30, 30}},
    {"second empty", {10, 10, 50, 40}, {0, 0, 0, 0}},
    {"second empty inside", {10, 10, 50, 40}, {20, 10, 20, 40}},
    {"second inverted", {10, 10, 50, 40}, {30, 40, 10, 10}},
    {"first empty", {10, 10, 10, 40}, {0, 0, 90, 90}},
    {"first empty, no overlap", {10, 10, 10, 40}, {60, 60, 90, 90}},
    {"first inverted", {50, 10, 10, 40}, {0, 0, 20, 90}},
    {"both empty", {10, 10, 10, 10}, {20, 20, 20, 20}},
    {"negative", {-50, -40, -10, -10}, {-90, -90, -30, 0}},
    {"widest", {-32768, -32768, 32767, 32767}, {-32768, -32768, 0, 32767}},
};

static void rect(RECT *r, const int *v)
{
    r->left = v[0];
    r->top = v[1];
    r->right = v[2];
    r->bottom = v[3];
}

/* `out`: 0 a third rectangle, 1 the first source, 2 the second. */
static void one(int i, int out)
{
    static const char *const to[] = {"", ", into the first", ", into the second"};
    static const int filled[4] = {0x7777, 0x7777, 0x7777, 0x7777};
    char line[200];
    RECT r[3];
    int ret;
    rect(&r[0], filled);
    rect(&r[1], cases[i].a);
    rect(&r[2], cases[i].b);
    ret = SubtractRect(&r[out], &r[1], &r[2]);
    wsprintf(line, "%d-bit %s%s: %d,%d,%d,%d less %d,%d,%d,%d -> ret=%d %d,%d,%d,%d\r\n", BITS,
             (LPSTR)cases[i].name, (LPSTR)to[out], cases[i].a[0], cases[i].a[1], cases[i].a[2],
             cases[i].a[3], cases[i].b[0], cases[i].b[1], cases[i].b[2], cases[i].b[3], ret,
             (int)r[out].left, (int)r[out].top, (int)r[out].right, (int)r[out].bottom);
    say(line);
}

int PASCAL WinMain(HINSTANCE self, HINSTANCE before, LPSTR args, int show)
{
    int i, out;
    log_file = BITS == 16 ? _lcreat("C:\\RECT.LOG", 0) : _lopen("C:\\RECT.LOG", OF_WRITE);
    _llseek(log_file, 0, 2);
    for (out = 0; out < 3; ++out)
        for (i = 0; i < sizeof(cases) / sizeof(cases[0]); ++i)
            one(i, out);
    if (BITS == 32)
        say("done\r\n");
    _lclose(log_file);
    if (BITS == 16)
        WinExec("C:\\RECT32.EXE", SW_SHOW);
    return 0;
}
