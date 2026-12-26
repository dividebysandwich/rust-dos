/* What SwitchStackTo and SwitchStackBack change on Windows 98 (issue
 * 2520). Adds its results to STKPRB.TXT, in its own folder. ../PLAN.md
 * describes the cases and the log.
 *
 * stkrec.asm makes the calls and takes the snapshots. This file fills the
 * block with a pattern, starts each case, and logs every register and
 * every word that differs between two snapshots, with no limit. It looks
 * for no particular change.
 */
#include <windows.h>

#define LOG_NAME "STKPRB.TXT"

#define BLOCK_SIZE 0x6000U
#define SNAP_SIZE 0xA000U
#define REGISTERS 14
#define HEAD_AT 16              /* in words: registers come first */
#define HEAD_WORDS 8
#define WINDOW_AT (HEAD_AT + HEAD_WORDS)
#define READS 9

#define V_FAR 1
#define V_OUTSIDE 2
#define V_WRITE 4

/* The start of PROBE_DATA in stkrec.asm, in the same order. */
struct rec {
    UINT blk_sel, blk_words, arg_ptr, arg_top, variant, with_calls;
    UINT snap[4];
    UINT status, old_sel, stk_top, stk_bot, win_lo, win_words;
    UINT case_sp, case_bp;
    UINT read0_ok, read0[READS];
    UINT read1_ok, read1[READS];
    UINT write_ok;
};

extern struct rec __far * __far __pascal GETREC(void);
extern void __far __pascal RUNCASE(void);

static const char *const register_names[REGISTERS] = {
    "AX", "BX", "CX", "DX", "SI", "DI", "BP",
    "SP", "FL", "CS", "DS", "ES", "SS", "GS"
};

#define R_SP 7
#define R_SS 12

struct test {
    const char *name;
    UINT variant, with_calls, pointer, top;
};

/* A control comes before and after the cases that it's for. A fault ends
 * the run, so the cases more likely to fault come last. */
static const struct test tests[] = {
    { "C1 control, plain frame", 0, 0, 0x2000, 0x1000 },
    { "T1 plain frame, top below pointer", 0, 1, 0x2000, 0x1000 },
    { "T2 plain frame, top equal to pointer", 0, 1, 0x2200, 0x2200 },
    { "T3 plain frame, top above pointer", 0, 1, 0x1E00, 0x3000 },
    { "C2 control, plain frame", 0, 0, 0x2000, 0x1000 },
    { "C5 control, far frame", V_FAR, 0, 0x2000, 0x1000 },
    { "T7 far frame", V_FAR, 1, 0x2000, 0x1000 },
    { "C6 control, far frame", V_FAR, 0, 0x2000, 0x1000 },
    { "C3 control, BP outside a frame", V_OUTSIDE, 0, 0x2000, 0x1000 },
    { "T4 BP outside, top below pointer", V_OUTSIDE, 1, 0x2000, 0x1000 },
    { "T5 BP outside, top equal to pointer", V_OUTSIDE, 1, 0x2200, 0x2200 },
    { "T6 BP outside, top above pointer", V_OUTSIDE, 1, 0x1E00, 0x3000 },
    { "C4 control, BP outside a frame", V_OUTSIDE, 0, 0x2000, 0x1000 },
    { "C7 control, writes", V_WRITE, 0, 0x2000, 0x1000 },
    { "T8 writes while switched", V_WRITE, 1, 0x2000, 0x1000 },
    { "C8 control, writes", V_WRITE, 0, 0x2000, 0x1000 },
};

#define TESTS (sizeof tests / sizeof tests[0])

static char log_path[300];
static char text[300];
static HFILE log_file = HFILE_ERROR;
static UINT lines;
static UINT failures;

/* The log, next to the program. The file is made here and only here, so
 * a failed open later can't empty it. */
static BOOL make_log(HINSTANCE instance)
{
    HFILE file;
    int n = GetModuleFileName(instance, log_path, 260);

    while (n > 0 && log_path[n - 1] != '\\')
        n--;
    lstrcpy(log_path + n, LOG_NAME);
    file = _lopen(log_path, OF_READ);
    if (file == HFILE_ERROR)
        file = _lcreat(log_path, 0);
    if (file == HFILE_ERROR)
        return FALSE;
    return _lclose(file) != HFILE_ERROR;
}

static void open_log(void)
{
    log_file = _lopen(log_path, OF_WRITE);
    if (log_file == HFILE_ERROR || _llseek(log_file, 0L, 2) == -1L)
        failures++;
}

static void close_log(void)
{
    if (log_file == HFILE_ERROR || _lclose(log_file) == HFILE_ERROR)
        failures++;
    log_file = HFILE_ERROR;
}

/* Adds `text` as a line. The log has to be open. */
static void say(void)
{
    UINT length;

    lstrcat(text, "\r\n");
    length = lstrlen(text);
    lines++;
    if (log_file == HFILE_ERROR
        || _lwrite(log_file, text, length) != length)
        failures++;
}

static UINT __far *snapshot(struct rec __far *rec, int n)
{
    return (UINT __far *)MAKELP(rec->snap[n], 0);
}

/* The pattern of the block's word number `i`, different for each word. */
static UINT pattern(UINT i)
{
    return i ^ 0xA55A;
}

static void log_registers(struct rec __far *rec, int n)
{
    UINT __far *s = snapshot(rec, n);
    int i, at;

    at = wsprintf(text, "regs S%d:", n);
    for (i = 0; i < REGISTERS; i++)
        at += wsprintf(text + at, " %s=%04X",
                       (LPCSTR)register_names[i], s[i]);
    say();
}

/* Logs each word of one part that differs, and gives their number. */
static UINT log_words(struct rec __far *rec, int a, int b, LPCSTR part,
                      UINT at, UINT words, UINT first_offset)
{
    UINT __far *sa = snapshot(rec, a);
    UINT __far *sb = snapshot(rec, b);
    UINT i, changed = 0;

    for (i = 0; i < words; i++) {
        if (sa[at + i] == sb[at + i])
            continue;
        changed++;
        wsprintf(text, "word S%d-S%d %s %04X: %04X -> %04X", a, b, part,
                 first_offset + 2 * i, sa[at + i], sb[at + i]);
        say();
    }
    return changed;
}

/* Logs everything that differs between snapshots `a` and `b`. */
static void log_changes(struct rec __far *rec, int a, int b)
{
    UINT __far *sa = snapshot(rec, a);
    UINT __far *sb = snapshot(rec, b);
    UINT head, stack, block, registers = 0;
    int i;

    for (i = 0; i < REGISTERS; i++) {
        if (sa[i] == sb[i])
            continue;
        registers++;
        wsprintf(text, "reg S%d-S%d %s: %04X -> %04X", a, b,
                 (LPCSTR)register_names[i], sa[i], sb[i]);
        say();
    }
    head = log_words(rec, a, b, "old-head", HEAD_AT, HEAD_WORDS, 0);
    stack = log_words(rec, a, b, "old-stack", WINDOW_AT, rec->win_words,
                      rec->win_lo);
    block = log_words(rec, a, b, "block", WINDOW_AT + rec->win_words,
                      rec->blk_words, 0);
    wsprintf(text, "changed S%d-S%d: registers %u, old-head %u, "
             "old-stack %u, block %u", a, b, registers, head, stack, block);
    say();
}

/* The words from BP-6 to BP+10, as read through SS. */
static void log_reads(LPCSTR when, UINT ok, UINT __far *words)
{
    int i, at;

    at = wsprintf(text, "BP-6..BP+10 %s:", when);
    if (!ok)
        wsprintf(text + at, " not read");
    else
        for (i = 0; i < READS; i++)
            at += wsprintf(text + at, " %04X", words[i]);
    say();
}

/* Runs one case. FALSE: no other case may run. */
static BOOL run_test(struct rec __far *rec, const struct test *test)
{
    UINT __far *block = (UINT __far *)MAKELP(rec->blk_sel, 0);
    UINT __far *first;
    UINT __far *last;
    BOOL restored;
    UINT i;

    open_log();
    wsprintf(text, "== try %s: pointer %04X, top %04X, tick %lu",
             (LPCSTR)test->name, test->pointer, test->top, GetTickCount());
    say();
    close_log();

    for (i = 0; i < rec->blk_words; i++)
        block[i] = pattern(i);
    rec->arg_ptr = test->pointer;
    rec->arg_top = test->top;
    rec->variant = test->variant;
    rec->with_calls = test->with_calls;
    RUNCASE();

    open_log();
    wsprintf(text, "status %u, old segment %04X, its 0Ah %04X and 0Eh "
             "%04X, block %04X", rec->status, rec->old_sel, rec->stk_top,
             rec->stk_bot, rec->blk_sel);
    say();
    if (rec->status != 0) {
        lstrcpy(text, "STOP: not enough room on the stack, nothing called");
        say();
        close_log();
        return FALSE;
    }
    wsprintf(text, "case SP %04X, BP %04X, old-stack part %04X, %04X words",
             rec->case_sp, rec->case_bp, rec->win_lo, rec->win_words);
    say();
    for (i = 0; i < 4; i++)
        log_registers(rec, i);
    log_changes(rec, 0, 1);
    log_reads("before", rec->read0_ok, rec->read0);
    log_reads("between the calls", rec->read1_ok, rec->read1);
    wsprintf(text, "writes done: %u", rec->write_ok);
    say();
    log_changes(rec, 1, 2);
    log_changes(rec, 2, 3);
    log_changes(rec, 0, 3);

    first = snapshot(rec, 0);
    last = snapshot(rec, 3);
    restored = first[R_SS] == last[R_SS] && first[R_SP] == last[R_SP];
    wsprintf(text, "SS:SP at the end as at the start: %s",
             (LPCSTR)(restored ? "yes" : "NO, no other case runs"));
    say();
    close_log();
    return restored;
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR command,
                   int show)
{
    struct rec __far *rec;
    HGLOBAL memory[5];
    BOOL ready = TRUE;
    UINT i, done = 0;
    DWORD version;

    (void)previous;
    (void)command;
    (void)show;
    if (!make_log(instance)) {
        MessageBox(NULL, "STKPRB.TXT can't be made or opened.", "STKPRB",
                   MB_OK);
        return 2;
    }

    version = GetVersion();
    open_log();
    wsprintf(text, "== start, tick %lu, GetVersion %04X%04X",
             GetTickCount(), HIWORD(version), LOWORD(version));
    say();
    close_log();

    rec = GETREC();
    for (i = 0; i < 5; i++) {
        void __far *p = NULL;

        memory[i] = GlobalAlloc(GMEM_FIXED | GMEM_ZEROINIT,
                                i == 4 ? BLOCK_SIZE : SNAP_SIZE);
        if (memory[i] != NULL)
            p = GlobalLock(memory[i]);
        /* The recorder uses offsets from 0. */
        if (p == NULL || LOWORD((DWORD)p) != 0) {
            ready = FALSE;
            continue;
        }
        if (i == 4)
            rec->blk_sel = HIWORD((DWORD)p);
        else
            rec->snap[i] = HIWORD((DWORD)p);
    }
    rec->blk_words = BLOCK_SIZE / 2;

    if (ready)
        for (done = 0; done < TESTS; done++)
            if (!run_test(rec, &tests[done]))
                break;

    open_log();
    wsprintf(text, "== end, memory %s, %u of %u cases complete, %u lines "
             "before this one, %u log failures",
             (LPCSTR)(ready ? "ready" : "NOT READY"), done, (UINT)TESTS,
             lines, failures);
    say();
    close_log();
    /* The blocks go with the task. */
    wsprintf(text, "Done: %u of %u cases, %u log failures.", done,
             (UINT)TESTS, failures);
    MessageBox(NULL, text, "STKPRB", MB_OK);
    return failures != 0 || done != TESTS;
}
