/* DEFEXT.EXE: when the file dialogs of Windows 98 SE add lpstrDefExt to a
   name typed without an extension, and whether they do so before the
   OFN_FILEMUSTEXIST check (#3951: Star Wars: Yoda Stories' Load World,
   with `savegame` typed). Covers the Explorer-style and the old-style
   dialog, Open and Save, multi-select, and lpstrDefExt NULL, empty and
   set, against the filter's extension.

   It makes C:\DEFEXT\D with the files below, then opens one dialog per
   case there. A thread timer types into the File name box (WM_SETTEXT)
   and posts IDOK, as Enter does. A message box the dialog shows is
   logged and answered (Cancel, or Yes for a replace prompt), and the dialog
   is then cancelled. For each case it logs the boxes, what the call
   returned, CommDlgExtendedError, lpstrFile (0 bytes shown as '|'),
   nFileOffset, nFileExtension and OFN_EXTENSIONDIFFERENT. Writes
   C:\DEFEXT\DEFEXT.TXT. Built without the C runtime (build.cmd). */
#include <windows.h>
#include <commdlg.h>

static HANDLE log;

static void put(const char *fmt, ...)
{
    char line[1024];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    SetFilePointer(log, 0, 0, FILE_END);
    WriteFile(log, line, n, &w, 0);
    FlushFileBuffers(log);
}

static void make(const char *name)
{
    char path[MAX_PATH];
    HANDLE h;
    DWORD w;
    wsprintfA(path, "C:\\DEFEXT\\D\\%s", name);
    h = CreateFileA(path, GENERIC_WRITE, 0, 0, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, 0);
    WriteFile(h, "x", 1, &w, 0);
    CloseHandle(h);
}

#define EXP 1  /* Explorer-style */
#define SAVE 2 /* GetSaveFileName */
#define HOOK 4 /* a hook that does nothing (the old style needs one) */
#define YES 8  /* answer Yes to a Yes/No box */

/* lpstrDefExt: NULL, "" or "wld". */
#define DE_NULL 0
#define DE_EMPTY 1
#define DE_WLD 2

struct test {
    const char *name;
    int kind;
    DWORD flags;
    int defext;
    int filter; /* nFilterIndex */
    const char *typed;
};

#define FME OFN_FILEMUSTEXIST
#define BASE (OFN_HIDEREADONLY | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST)
#define MULTI OFN_ALLOWMULTISELECT
#define OVER OFN_OVERWRITEPROMPT

static const struct test tests[] = {
    {"E1 open wld must-exist savegame", EXP, BASE | FME, DE_WLD, 1, "savegame"},
    {"E2 open wld Yoda's flags and hook, savegame", EXP | HOOK, 0x00081826, DE_WLD, 1,
     "savegame"},
    {"E3 open wld must-exist both", EXP, BASE | FME, DE_WLD, 1, "both"},
    {"E4 open wld must-exist bare", EXP, BASE | FME, DE_WLD, 1, "bare"},
    {"E5 open wld must-exist missing", EXP, BASE | FME, DE_WLD, 1, "missing"},
    {"E6 open wld savegame", EXP, BASE, DE_WLD, 1, "savegame"},
    {"E7 open wld missing", EXP, BASE, DE_WLD, 1, "missing"},
    {"E8 open wld bare", EXP, BASE, DE_WLD, 1, "bare"},
    {"E9 open NULL must-exist savegame", EXP, BASE | FME, DE_NULL, 1, "savegame"},
    {"E10 open NULL savegame", EXP, BASE, DE_NULL, 1, "savegame"},
    {"E11 open NULL missing", EXP, BASE, DE_NULL, 1, "missing"},
    {"E12 open empty must-exist savegame", EXP, BASE | FME, DE_EMPTY, 1, "savegame"},
    {"E13 open empty missing", EXP, BASE, DE_EMPTY, 1, "missing"},
    {"E14 open wld must-exist, *.txt filter, savegame", EXP, BASE | FME, DE_WLD, 2,
     "savegame"},
    {"E15 open wld must-exist, *.txt filter, notes", EXP, BASE | FME, DE_WLD, 2, "notes"},
    {"E16 open wld, *.txt filter, notes", EXP, BASE, DE_WLD, 2, "notes"},
    {"E17 multi wld must-exist savegame other", EXP, BASE | FME | MULTI, DE_WLD, 1,
     "\"savegame\" \"other\""},
    {"E18 multi wld must-exist both bare", EXP, BASE | FME | MULTI, DE_WLD, 1,
     "\"both\" \"bare\""},
    {"E19 multi wld savegame missing", EXP, BASE | MULTI, DE_WLD, 1,
     "\"savegame\" \"missing\""},
    {"E20 multi NULL must-exist savegame other", EXP, BASE | FME | MULTI, DE_NULL, 1,
     "\"savegame\" \"other\""},
    {"E21 multi wld must-exist missing other", EXP, BASE | FME | MULTI, DE_WLD, 1,
     "\"missing\" \"other\""},
    {"E22 open wld, *.* filter, missing", EXP, BASE, DE_WLD, 3, "missing"},
    {"E23 open empty, *.* filter, missing", EXP, BASE, DE_EMPTY, 3, "missing"},
    {"E24 multi empty must-exist savegame other", EXP, BASE | FME | MULTI, DE_EMPTY, 1,
     "\"savegame\" \"other\""},
    {"E25 multi wld, *.txt filter, notes", EXP, BASE | MULTI, DE_WLD, 2, "\"notes\" \"x\""},
    {"S1 save wld overwrite-prompt savegame", EXP | SAVE | YES, BASE | OVER, DE_WLD, 1,
     "savegame"},
    {"S2 save wld newsave", EXP | SAVE, BASE, DE_WLD, 1, "newsave"},
    {"S3 save NULL newsave", EXP | SAVE, BASE, DE_NULL, 1, "newsave"},
    {"S4 save empty newsave", EXP | SAVE, BASE, DE_EMPTY, 1, "newsave"},
    {"S5 save wld, *.txt filter, newsave", EXP | SAVE, BASE, DE_WLD, 2, "newsave"},
    {"S6 save NULL savegame", EXP | SAVE, BASE, DE_NULL, 1, "savegame"},
    {"S7 save wld must-exist missing", EXP | SAVE, BASE | FME, DE_WLD, 1, "missing"},
    {"S8 save wld bare", EXP | SAVE, BASE, DE_WLD, 1, "bare"},
    {"S9 save wld overwrite-prompt bare", EXP | SAVE | YES, BASE | OVER, DE_WLD, 1, "bare"},
    {"O1 old open wld must-exist savegame", HOOK, BASE | FME, DE_WLD, 1, "savegame"},
    {"O2 old open wld must-exist both", HOOK, BASE | FME, DE_WLD, 1, "both"},
    {"O3 old open wld must-exist bare", HOOK, BASE | FME, DE_WLD, 1, "bare"},
    {"O4 old open wld must-exist missing", HOOK, BASE | FME, DE_WLD, 1, "missing"},
    {"O5 old open NULL must-exist savegame", HOOK, BASE | FME, DE_NULL, 1, "savegame"},
    {"O6 old open NULL savegame", HOOK, BASE, DE_NULL, 1, "savegame"},
    {"O7 old open empty must-exist savegame", HOOK, BASE | FME, DE_EMPTY, 1, "savegame"},
    {"O8 old open wld must-exist, *.txt filter, notes", HOOK, BASE | FME, DE_WLD, 2,
     "notes"},
    {"O9 old save wld newsave", HOOK | SAVE, BASE, DE_WLD, 1, "newsave"},
    {"O10 old save NULL newsave", HOOK | SAVE, BASE, DE_NULL, 1, "newsave"},
    {"O11 old save wld overwrite-prompt savegame", HOOK | SAVE | YES, BASE | OVER, DE_WLD,
     1, "savegame"},
    {"O12 old open wld bare", HOOK, BASE, DE_WLD, 1, "bare"},
    {"O13 old open empty missing", HOOK, BASE, DE_EMPTY, 1, "missing"},
    {"O14 old open wld missing", HOOK, BASE, DE_WLD, 1, "missing"},
    {"O15 old save wld bare", HOOK | SAVE, BASE, DE_WLD, 1, "bare"},
    {"O16 old save empty newsave", HOOK | SAVE, BASE, DE_EMPTY, 1, "newsave"},
};

static const struct test *cur;
static HWND dlg, box, logged;
static int step, ticks;

static BOOL CALLBACK find_dialogs(HWND h, LPARAM l)
{
    char cls[64];
    if (!IsWindowVisible(h))
        return TRUE;
    GetClassNameA(h, cls, sizeof cls);
    if (lstrcmpA(cls, "#32770"))
        return TRUE;
    if (!dlg)
        dlg = h;
    else if (h != dlg && !box)
        box = h;
    return TRUE;
}

static char box_text[512];

static BOOL CALLBACK read_box(HWND h, LPARAM l)
{
    char cls[64], text[256];
    GetClassNameA(h, cls, sizeof cls);
    if (lstrcmpiA(cls, "Static") || (GetWindowLongA(h, GWL_STYLE) & 0x1F) == SS_ICON)
        return TRUE;
    if (GetWindowTextA(h, text, sizeof text) > 0) {
        int i;
        for (i = 0; text[i]; i++)
            if (text[i] == '\r' || text[i] == '\n')
                text[i] = '/';
        if (box_text[0])
            lstrcatA(box_text, " / ");
        lstrcatA(box_text, text);
    }
    return TRUE;
}

static void post_command(HWND w, int id)
{
    PostMessageA(w, WM_COMMAND, MAKEWPARAM(id, BN_CLICKED), (LPARAM)GetDlgItem(w, id));
}

static void CALLBACK tick(HWND h, UINT m, UINT_PTR id, DWORD t)
{
    HWND edit;
    box = 0;
    EnumThreadWindows(GetCurrentThreadId(), find_dialogs, 0);
    if (++ticks > 60) {
        if (box)
            post_command(box, IDCANCEL);
        if (dlg)
            post_command(dlg, IDCANCEL);
        if (ticks == 61)
            put("  stuck at step %d\r\n", step);
        return;
    }
    if (!dlg)
        return;
    if (step == 0) {
        edit = GetDlgItem(dlg, edt1);
        if (!edit)
            edit = GetDlgItem(dlg, cmb13);
        if (!edit) {
            put("  no File name box\r\n");
            post_command(dlg, IDCANCEL);
            step = 9;
            return;
        }
        SetWindowTextA(edit, cur->typed);
        post_command(dlg, IDOK);
        step = 1;
        return;
    }
    if (box) {
        char caption[128];
        if (box != logged) {
            GetWindowTextA(box, caption, sizeof caption);
            box_text[0] = 0;
            EnumChildWindows(box, read_box, 0);
            put("  box \"%s\": %s\r\n", caption, box_text);
            logged = box;
        }
        /* A posted IDOK leaves Windows 98's MB_OK box open; IDCANCEL, as
           Esc gives it, closes it. */
        if (GetDlgItem(box, IDYES))
            post_command(box, (cur->kind & YES) ? IDYES : IDNO);
        else
            post_command(box, IDCANCEL);
        step = 2;
        return;
    }
    if (step == 2 && IsWindow(dlg) && !(cur->kind & YES)) {
        post_command(dlg, IDCANCEL);
        step = 3;
    }
}

static UINT_PTR CALLBACK hook(HWND h, UINT m, WPARAM w, LPARAM l)
{
    return m == WM_INITDIALOG && !(cur->kind & EXP);
}

static void run(const struct test *t)
{
    static const char filter[] = "Worlds (*.wld)\0*.wld\0Text (*.txt)\0*.txt\0All (*.*)\0*.*\0";
    char file[1024];
    OPENFILENAMEA o;
    UINT_PTR timer;
    BOOL ok;
    DWORD err;
    int i, end;

    cur = t;
    dlg = box = logged = 0;
    step = ticks = 0;
    for (i = 0; i < (int)sizeof file; i++)
        file[i] = 0;
    for (i = 0; i < (int)sizeof o; i++)
        ((char *)&o)[i] = 0;
    o.lStructSize = OPENFILENAME_SIZE_VERSION_400A; /* Windows 98 refuses the larger size */
    o.lpstrFilter = filter;
    o.nFilterIndex = t->filter;
    o.lpstrFile = file;
    o.nMaxFile = sizeof file;
    o.lpstrInitialDir = "C:\\DEFEXT\\D";
    o.lpstrDefExt = t->defext == DE_WLD ? "wld" : t->defext == DE_EMPTY ? "" : 0;
    o.Flags = t->flags;
    if (t->kind & EXP)
        o.Flags |= OFN_EXPLORER;
    if (t->kind & HOOK) {
        o.Flags |= OFN_ENABLEHOOK;
        o.lpfnHook = hook;
    }
    put("%s: flags %08X typed %s\r\n", t->name, o.Flags, t->typed);
    timer = SetTimer(0, 0, 150, tick);
    ok = (t->kind & SAVE) ? GetSaveFileNameA(&o) : GetOpenFileNameA(&o);
    err = CommDlgExtendedError();
    KillTimer(0, timer);
    /* lpstrFile up to its first double 0, 0 bytes as '|'. */
    for (end = 0; end < (int)sizeof file - 1; end++)
        if (file[end] == 0 && (end == 0 || file[end + 1] == 0))
            break;
    for (i = 0; i < end; i++)
        if (file[i] == 0)
            file[i] = '|';
    file[end] = 0;
    put("  returned %d error %X file \"%s\" offset %d extension %d extdiff %d\r\n", ok, err,
        file, o.nFileOffset, o.nFileExtension, (o.Flags & OFN_EXTENSIONDIFFERENT) != 0);
}

void start(void)
{
    int i;
    CreateDirectoryA("C:\\DEFEXT", 0);
    CreateDirectoryA("C:\\DEFEXT\\D", 0);
    log = CreateFileA("C:\\DEFEXT\\DEFEXT.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, 0);
    put("version %08X\r\n", GetVersion());
    make("savegame.wld");
    make("other.wld");
    make("both");
    make("both.wld");
    make("bare");
    make("notes.txt");
    for (i = 0; i < (int)(sizeof tests / sizeof tests[0]); i++) {
        DeleteFileA("C:\\DEFEXT\\D\\newsave");
        DeleteFileA("C:\\DEFEXT\\D\\newsave.wld");
        DeleteFileA("C:\\DEFEXT\\D\\newsave.txt");
        run(&tests[i]);
    }
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
