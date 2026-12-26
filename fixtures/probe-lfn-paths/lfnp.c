/* LFNP.EXE: what the long name calls of INT 21h answer in a DOS box on
   Windows 98 SE for paths with "...", "..", wildcards and characters that
   no name has: 7139h, 713Ah, 713Bh, 7143h, 714Eh, 7160h (CL 0, 1 and 2),
   716Ch, 7141h (SI 0 and 1) and 7156h, and 7147h after 713Bh. Then 7156h
   with odd new names, and 7143h with BL 1, 2, 4 and 6. Run from C:\, writes
   C:\PRB\LFNP.TXT.
   Built with OpenWatcom: wcl -zq -bt=dos -ms lfnp.c */
#include <dos.h>
#include <stdio.h>
#include <string.h>
#include <direct.h>

static FILE *log_;
static char find[400], out[400];

/* The error, or -1. CF is set first, for a system without the call. */
static int call(union REGS *r, struct SREGS *s)
{
    segread(s);
    s->es = s->ds;
    r->x.cflag = 1;
    intdosx(r, r, s);
    return r->x.cflag ? r->x.ax : -1;
}
static int path_call(unsigned ax, const char *p, unsigned bx, unsigned cx)
{
    union REGS r;
    struct SREGS s;
    memset(&r, 0, sizeof r);
    r.x.ax = ax; r.x.dx = (unsigned)p; r.x.bx = bx; r.x.cx = cx;
    return call(&r, &s);
}
static int true_name(const char *p, unsigned cl)
{
    union REGS r;
    struct SREGS s;
    memset(&r, 0, sizeof r);
    memset(out, 0, sizeof out);
    r.x.ax = 0x7160; r.x.cx = cl; r.x.si = (unsigned)p; r.x.di = (unsigned)out;
    return call(&r, &s);
}
static int here(void)
{
    union REGS r;
    struct SREGS s;
    memset(&r, 0, sizeof r);
    memset(out, 0, sizeof out);
    r.x.ax = 0x7147; r.x.si = (unsigned)out;
    return call(&r, &s);
}
static int first(const char *p)
{
    union REGS r;
    struct SREGS s;
    int e;
    memset(&r, 0, sizeof r);
    memset(find, 0, sizeof find);
    r.x.ax = 0x714E; r.x.cx = 0x37; r.x.si = 1; r.x.dx = (unsigned)p; r.x.di = (unsigned)find;
    e = call(&r, &s);
    if (e == -1) {
        union REGS c;
        memset(&c, 0, sizeof c);
        c.x.ax = 0x71A1; c.x.bx = r.x.ax;
        call(&c, &s);
    }
    return e;
}
static int open_(const char *p, unsigned action)
{
    union REGS r;
    struct SREGS s;
    int e;
    memset(&r, 0, sizeof r);
    r.x.ax = 0x716C; r.x.bx = action == 1 ? 0 : 2; r.x.dx = action; r.x.si = (unsigned)p;
    e = call(&r, &s);
    if (e == -1) _dos_close(r.x.ax);
    return e;
}
static int there(const char *p)
{
    return path_call(0x7143, p, 0, 0);
}
static void file_f(void)
{
    FILE *f = fopen("C:\\WP\\DIR\\F.TXT", "w");
    fputs("x", f);
    fclose(f);
}
/* 7141h with a wildcard (SI=1) or without. */
static int erase(const char *p, unsigned wild)
{
    union REGS r;
    struct SREGS s;
    memset(&r, 0, sizeof r);
    r.x.ax = 0x7141; r.x.dx = (unsigned)p; r.x.si = wild; r.x.cx = 0x27;
    return call(&r, &s);
}
static int rename_(const char *p, const char *to)
{
    union REGS r;
    struct SREGS s;
    memset(&r, 0, sizeof r);
    r.x.ax = 0x7156; r.x.dx = (unsigned)p; r.x.di = (unsigned)to;
    return call(&r, &s);
}
static void one(const char *p)
{
    int e;
    fprintf(log_, "path %s\n", p);
    fprintf(log_, "  attributes %d\n", path_call(0x7143, p, 0, 0));
    e = first(p);
    fprintf(log_, "  find %d %s\n", e, find + 0x2C);
    for (e = 0; e < 3; e++) {
        int t = true_name(p, e);
        fprintf(log_, "  name %d: %d %s\n", e, t, t == -1 ? out : "");
    }
    fprintf(log_, "  open %d\n", open_(p, 1));
    e = open_(p, 0x10);
    fprintf(log_, "  create %d, C:\\WP\\DIR\\N %d\n", e, path_call(0x7143, "C:\\WP\\DIR\\N", 0, 0));
    path_call(0x7141, "C:\\WP\\DIR\\N", 0, 0);
    e = path_call(0x7139, p, 0, 0);
    fprintf(log_, "  mkdir %d, C:\\WP\\DIR\\N %d\n", e, path_call(0x7143, "C:\\WP\\DIR\\N", 0, 0));
    fprintf(log_, "  rmdir %d\n", path_call(0x713A, p, 0, 0));
    path_call(0x713A, "C:\\WP\\DIR\\N", 0, 0);
    path_call(0x713B, "C:\\WP\\DIR\\SUB", 0, 0);
    e = path_call(0x713B, p, 0, 0);
    here();
    fprintf(log_, "  chdir %d, now %s\n", e, out);
    path_call(0x713B, "C:\\", 0, 0);
    for (e = 0; e < 2; e++) {
        int d = erase(p, e);
        fprintf(log_, "  delete %d: %d, C:\\WP\\DIR\\F.TXT %d\n", e, d, there("C:\\WP\\DIR\\F.TXT"));
        file_f();
    }
    if (strcmp(p, "C:\\WP\\DIR") && strcmp(p, "C:\\WP\\DIR\\NONE\\..") && !strstr(p, "...")) {
        e = rename_(p, "C:\\WP\\DIR\\N");
        fprintf(log_, "  rename %d, C:\\WP\\DIR\\N %d\n", e, there("C:\\WP\\DIR\\N"));
        path_call(0x7141, "C:\\WP\\DIR\\N", 0, 0);
        file_f();
        e = rename_("C:\\WP\\DIR\\F.TXT", p);
        fprintf(log_, "  rename to %d, C:\\WP\\DIR\\F.TXT %d\n", e, there("C:\\WP\\DIR\\F.TXT"));
        path_call(0x7141, "C:\\WP\\DIR\\N", 0, 0);
        path_call(0x7141, "C:\\WP\\DIR\\NONE.TXT", 0, 0);
        file_f();
    }
    fflush(log_);
}
/* 7143h with BL 1 (CX 20h), 2, 4 and 6. */
static void values(const char *p)
{
    static const unsigned what[] = {1, 2, 4, 6};
    int i;
    fprintf(log_, "values %s:", p);
    for (i = 0; i < 4; i++) fprintf(log_, " %d", path_call(0x7143, p, what[i], 0x20));
    fputs("\n", log_);
}
static void pair(const char *p, const char *to)
{
    int e = rename_(p, to);
    fprintf(log_, "pair %s, %s: %d, C:\\WP\\DIR\\F.TXT %d\n", p, to, e, there("C:\\WP\\DIR\\F.TXT"));
    path_call(0x7141, "C:\\WP\\DIR\\N", 0, 0);
    file_f();
    fflush(log_);
}
int main(void)
{
    static const char *const paths[] = {
        "C:\\WP\\DIR\\F.TXT", "C:\\WP\\DIR", "C:\\WP\\DIR\\N", "C:\\WP\\NONE\\F.TXT", "C:\\WP\\DIR\\NONE.TXT",
        "C:\\WP\\DIR\\SUB\\...\\DIR\\F.TXT", "C:\\WP\\DIR\\SUB\\...\\DIR", "C:\\WP\\DIR\\SUB\\...\\DIR\\N",
        "C:\\WP\\DIR\\SUB\\...", "C:\\WP\\DIR\\SUB\\....", "C:\\WP\\NONE\\X\\...\\DIR", "C:\\WP\\...\\...\\WP",
        "C:\\WP\\DIR\\NONE\\..", "C:\\WP\\DIR\\*.*\\..", "C:\\WP\\DIR\\*.*\\..\\F.TXT", "C:\\WP\\DIR\\*.*\\..\\N",
        "C:\\WP\\DIR\\*.*", "C:\\WP\\DI*", "C:\\WP\\DI*\\F.TXT", "C:\\WP\\NONE\\*.*", "C:\\WP\\DIR\\N|X",
        "C:\\WP\\DIR\\N<X", "C:\\WP\\NONE\\N|X", "C:\\WP\\DIR\\A|B\\..\\F.TXT", "C:\\WP\\DIR\\A|B\\..", "Q:\\N|X", "Q:\\*.*",
        "Q:\\F.TXT", "", "WP\\DIR\\F.TXT", "C:WP\\DIR\\F.TXT", "C:/WP/DIR/F.TXT", "C:\\WP\\DI?\\F.TXT",
        "C:\\WP\\DIR\\N?", "C:\\WP\\DIR\\A<B\\..\\F.TXT", "C:\\WP\\DIR\\N>X", "C:\\..\\WP\\DIR\\F.TXT",
        "C:\\WP\\..\\..\\WP\\DIR\\F.TXT", "..\\WP\\DIR\\F.TXT", "WP\\*.*\\..\\DIR\\F.TXT", "WP\\DIR\\N|X",
        "\\\\SERVER\\SHARE\\F.TXT", "\\\\SERVER"};
    static const char *const froms[] = {"C:\\WP\\DIR\\F.TXT", "C:\\WP\\DIR\\MISSING", "C:\\WP\\NONE\\F.TXT"};
    static const char *const tos[] = {
        "C:\\WP\\DIR\\N*", "C:\\WP\\DIR\\A|B\\..\\N", "C:\\WP\\DIR\\*.*\\..\\N", "Q:\\N", "C:\\WP\\NONE\\N", "",
        "C:\\WP\\DIR\\SUB\\...", "C:\\WP\\DIR\\SUB\\...\\DIR\\N", "C:\\WP\\DIR\\SUB\\..", "C:\\WP\\...\\...\\N"};
    static const char *const odd[] = {
        "C:\\WP\\DIR\\F.TXT", "C:\\WP\\NONE\\F.TXT", "C:\\WP\\DIR\\*.*\\..\\F.TXT", "C:\\WP\\DIR\\N|X",
        "C:\\WP\\DIR\\A|B\\..\\F.TXT", "C:\\WP\\DI*\\F.TXT", "C:\\WP\\DI*", "C:\\WP\\DIR\\F*", "Q:\\F.TXT", "Q:\\*.*", "",
        "C:\\WP\\DIR\\SUB\\...\\DIR\\F.TXT", "C:\\WP\\...\\...\\WP"};
    FILE *f;
    int i, k;
    mkdir("C:\\PRB");
    log_ = fopen("C:\\PRB\\LFNP.TXT", "w");
    mkdir("C:\\WP"); mkdir("C:\\WP\\DIR"); mkdir("C:\\WP\\DIR\\SUB");
    f = fopen("C:\\WP\\DIR\\F.TXT", "w"); fputs("x", f); fclose(f);
    for (i = 0; i < sizeof paths / sizeof *paths; i++) one(paths[i]);
    for (i = 0; i < sizeof froms / sizeof *froms; i++)
        for (k = 0; k < sizeof tos / sizeof *tos; k++) pair(froms[i], tos[k]);
    for (i = 0; i < sizeof odd / sizeof *odd; i++) values(odd[i]);
    fputs("done\n", log_);
    fclose(log_);
    return 0;
}
