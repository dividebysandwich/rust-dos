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
#define PREFILL 16 /* lpstrFile, nFileOffset and nFileExtension not 0 first */
#define CANCEL 32  /* Cancel at once, nothing typed */
#define SETNULL 64 /* the hook sends CDM_SETDEFEXT NULL at CDN_INITDONE */
#define SETEMPTY 128 /* ... "" */
#define SETTXT 256 /* ... "txt" */
#define NOFILTER 512 /* lpstrFilter NULL */
#define CUSTOM 1024 /* lpstrCustomFilter "Custom\0*.sav\0", nFilterIndex 0 */
#define TITLE 2048  /* log lpstrFileTitle too */

/* lpstrDefExt: NULL, "" or "wld". */
#define DE_NULL 0
#define DE_EMPTY 1
#define DE_WLD 2
#define DE_WLD_UPPER 3 /* "WLD" */
#define DE_DOT 4       /* ".wld" */
#define DE_TXT 5       /* "txt" */

struct test {
    const char *name;
    int kind;
    DWORD flags;
    int defext;
    int filter; /* nFilterIndex */
    const char *typed;
    const char *dir;     /* lpstrInitialDir, C:\DEFEXT\D if 0 */
    const char *filters; /* lpstrFilter, the three below if 0 */
};

/* The second set of file types. */
static const char more[] = "Saves\0*.sav;*.wld\0Q\0*.w?d\0Star\0*\0Pre\0save*.wld\0"
                           "Upper\0*.TXT\0Mixed\0*.Wld\0";
#define DOTDIR "C:\\DEFEXT\\MY.DIR"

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
    /* Names typed with an extension. */
    {"N1 open wld must-exist savegame.wld", EXP, BASE | FME, DE_WLD, 1, "savegame.wld"},
    {"N2 open wld must-exist SAVEGAME.WLD", EXP, BASE | FME, DE_WLD, 1, "SAVEGAME.WLD"},
    {"N3 open wld must-exist notes.txt", EXP, BASE | FME, DE_WLD, 1, "notes.txt"},
    {"N4 open wld must-exist save.game", EXP, BASE | FME, DE_WLD, 1, "save.game"},
    {"N5 open wld new.game", EXP, BASE, DE_WLD, 1, "new.game"},
    {"N6 open NULL must-exist notes.txt", EXP, BASE | FME, DE_NULL, 1, "notes.txt"},
    {"N7 open empty must-exist notes.txt", EXP, BASE | FME, DE_EMPTY, 1, "notes.txt"},
    {"N8 old open wld must-exist notes.txt", HOOK, BASE | FME, DE_WLD, 1, "notes.txt"},
    {"N9 old open wld must-exist save.game", HOOK, BASE | FME, DE_WLD, 1, "save.game"},
    {"N10 old open wld must-exist SAVEGAME.WLD", HOOK, BASE | FME, DE_WLD, 1, "SAVEGAME.WLD"},
    /* The path's and the other checks. */
    {"N11 open wld nofolder\\missing", EXP, BASE | FME, DE_WLD, 1, "nofolder\\missing"},
    {"N12 old open wld nofolder\\missing", HOOK, BASE | FME, DE_WLD, 1, "nofolder\\missing"},
    {"N13 open wld create-prompt missing, No", EXP, BASE | OFN_CREATEPROMPT, DE_WLD, 1,
     "missing"},
    {"N14 open wld create-prompt missing, Yes", EXP | YES, BASE | OFN_CREATEPROMPT, DE_WLD, 1,
     "missing"},
    {"N15 old open wld create-prompt missing, No", HOOK, BASE | OFN_CREATEPROMPT, DE_WLD, 1,
     "missing"},
    {"N16 open wld no-validate bare", EXP, BASE | OFN_NOVALIDATE, DE_WLD, 1, "bare"},
    {"N17 open wld no-validate missing", EXP, BASE | OFN_NOVALIDATE, DE_WLD, 1, "missing"},
    {"N18 old open wld no-validate bare", HOOK, BASE | OFN_NOVALIDATE, DE_WLD, 1, "bare"},
    {"N19 old open wld no-validate missing", HOOK, BASE | OFN_NOVALIDATE, DE_WLD, 1,
     "missing"},
    {"N20 open wld must-exist sub (a folder, beside sub.wld)", EXP, BASE | FME, DE_WLD, 1,
     "sub"},
    {"N21 old open wld must-exist sub", HOOK, BASE | FME, DE_WLD, 1, "sub"},
    /* File types with more than one pattern, wildcards, upper case. */
    {"N22 open wld, *.sav;*.wld, savegame", EXP, BASE, DE_WLD, 1, "savegame", 0, more},
    {"N23 open empty, *.w?d, missing", EXP, BASE, DE_EMPTY, 2, "missing", 0, more},
    {"N24 open empty, *, missing", EXP, BASE, DE_EMPTY, 3, "missing", 0, more},
    {"N25 open empty, save*.wld, missing", EXP, BASE, DE_EMPTY, 4, "missing", 0, more},
    {"N26 open wld, *.TXT, notes", EXP, BASE, DE_WLD, 5, "notes", 0, more},
    {"N27 open wld, *.Wld, missing", EXP, BASE, DE_WLD, 6, "missing", 0, more},
    {"N28 open WLD, *.*, missing", EXP, BASE, DE_WLD_UPPER, 3, "missing"},
    {"N29 open wld, custom *.sav, missing", EXP | CUSTOM, BASE, DE_WLD, 0, "missing"},
    {"N30 open wld, no filter, missing", EXP | NOFILTER, BASE, DE_WLD, 0, "missing"},
    {"N31 open empty, no filter, missing", EXP | NOFILTER, BASE, DE_EMPTY, 0, "missing"},
    /* Several names: what lpstrFile and the offsets hold after a failure. */
    {"N32 multi wld must-exist other missing, filled", EXP | PREFILL, BASE | FME | MULTI,
     DE_WLD, 1, "\"other\" \"missing\""},
    {"N33 multi wld must-exist missing, filled", EXP | PREFILL, BASE | FME | MULTI, DE_WLD, 1,
     "missing"},
    {"N34 multi wld Cancel, filled", EXP | PREFILL | CANCEL, BASE | MULTI, DE_WLD, 1, ""},
    {"N35 open wld must-exist missing, filled", EXP | PREFILL, BASE | FME, DE_WLD, 1,
     "missing"},
    {"N36 open wld Cancel, filled", EXP | PREFILL | CANCEL, BASE, DE_WLD, 1, ""},
    /* CDM_SETDEFEXT from the hook. */
    {"N37 open wld, set NULL, savegame", EXP | HOOK | SETNULL, BASE, DE_WLD, 1, "savegame"},
    {"N38 open wld, set NULL, must-exist savegame", EXP | HOOK | SETNULL, BASE | FME, DE_WLD,
     1, "savegame"},
    {"N39 open wld, set empty, *.*, missing", EXP | HOOK | SETEMPTY, BASE, DE_WLD, 3,
     "missing"},
    {"N40 open wld, set txt, *.*, must-exist notes", EXP | HOOK | SETTXT, BASE | FME, DE_WLD, 3,
     "notes"},
    {"N41 open NULL, set txt, *.*, missing", EXP | HOOK | SETTXT, BASE, DE_NULL, 3, "missing"},
    /* A name without an extension kept, with other extensions. */
    {"N42 open wld, *.txt, must-exist bare", EXP, BASE | FME, DE_WLD, 2, "bare"},
    {"N43 open empty must-exist bare", EXP, BASE | FME, DE_EMPTY, 1, "bare"},
    {"N44 old save wld overwrite-prompt bare", HOOK | SAVE | YES, BASE | OVER, DE_WLD, 1,
     "bare"},
    /* A folder with a dot in its name. */
    {"N45 old open wld must-exist bare in MY.DIR", HOOK, BASE | FME, DE_WLD, 1, "bare", DOTDIR},
    {"N46 old open NULL savegame in MY.DIR", HOOK, BASE, DE_NULL, 1, "savegame", DOTDIR},
    {"N47 open wld must-exist bare in MY.DIR", EXP, BASE | FME, DE_WLD, 1, "bare", DOTDIR},
    {"N48 open NULL savegame in MY.DIR", EXP, BASE, DE_NULL, 1, "savegame", DOTDIR},
    /* A name in quotes. */
    {"N49 open wld must-exist \"savegame\"", EXP, BASE | FME, DE_WLD, 1, "\"savegame\""},
    {"N50 save wld \"newsave\"", EXP | SAVE, BASE, DE_WLD, 1, "\"newsave\""},
    {"N51 multi wld must-exist \"savegame\"", EXP, BASE | FME | MULTI, DE_WLD, 1,
     "\"savegame\""},
    {"N52 old open wld must-exist \"savegame\"", HOOK, BASE | FME, DE_WLD, 1,
     "\"savegame\""},
    {"N53 old save wld \"newsave\"", HOOK | SAVE, BASE, DE_WLD, 1, "\"newsave\""},
    /* A folder named like the file. */
    {"N54 open wld must-exist save (folder save.wld)", EXP, BASE | FME, DE_WLD, 1, "save"},
    {"N55 old open wld must-exist save", HOOK, BASE | FME, DE_WLD, 1, "save"},
    /* lpstrDefExt with a period. */
    {"N56 open .wld, *.*, missing", EXP, BASE, DE_DOT, 3, "missing"},
    {"N57 open .wld, *.wld, missing", EXP, BASE, DE_DOT, 1, "missing"},
    {"N58 old open .wld missing", HOOK, BASE, DE_DOT, 1, "missing"},
    {"N59 old open WLD missing", HOOK, BASE, DE_WLD_UPPER, 1, "missing"},
    /* Names with an extension that isn't there. */
    {"N60 open wld must-exist missing.txt", EXP, BASE | FME, DE_WLD, 1, "missing.txt"},
    {"N61 open wld new.txt", EXP, BASE, DE_WLD, 1, "new.txt"},
    {"N62 open wld must-exist new.game", EXP, BASE | FME, DE_WLD, 1, "new.game"},
    {"N63 save wld newsave.txt", EXP | SAVE, BASE, DE_WLD, 1, "newsave.txt"},
    {"N64 save wld newsave.game", EXP | SAVE, BASE, DE_WLD, 1, "newsave.game"},
    {"N65 old open wld new.game", HOOK, BASE, DE_WLD, 1, "new.game"},
    {"N66 old open wld must-exist missing.txt", HOOK, BASE | FME, DE_WLD, 1, "missing.txt"},
    {"N67 old save wld newsave.game", HOOK | SAVE, BASE, DE_WLD, 1, "newsave.game"},
    {"N68 open wld new.wld", EXP, BASE, DE_WLD, 1, "new.wld"},
    {"N69 save wld newsave.wld", EXP | SAVE, BASE, DE_WLD, 1, "newsave.wld"},
    {"N70 open wld, *.txt, new.wld", EXP, BASE, DE_WLD, 2, "new.wld"},
    {"N71 open wld, *.txt, new.sav", EXP, BASE, DE_WLD, 2, "new.sav"},
    {"N72 open NULL new.game", EXP, BASE, DE_NULL, 1, "new.game"},
    {"N73 open wld must-exist nofolder\\new.txt", EXP, BASE | FME, DE_WLD, 1,
     "nofolder\\new.txt"},
    /* Extensions that a stock Windows 98 SE registers. */
    {"N74 open txt, *.*, picture.bmp", EXP, BASE, DE_TXT, 3, "picture.bmp"},
    {"N75 open txt, *.*, config.ini", EXP, BASE, DE_TXT, 3, "config.ini"},
    {"N76 open txt, *.*, sound.wav", EXP, BASE, DE_TXT, 3, "sound.wav"},
    {"N77 save txt, *.*, sound.wav", EXP | SAVE, BASE, DE_TXT, 3, "sound.wav"},
    /* One name in quotes where several may be chosen. */
    {"N78 multi wld create-prompt \"missing\", Yes", EXP | YES | TITLE,
     BASE | MULTI | OFN_CREATEPROMPT, DE_WLD, 1, "\"missing\""},
    {"N79 multi wld \"sub\" (a folder)", EXP | TITLE, BASE | MULTI, DE_WLD, 1, "\"sub\""},
    {"N80 multi wld \"*.txt\"", EXP | TITLE, BASE | MULTI, DE_WLD, 1, "\"*.txt\""},
    {"N81 multi wld \"nofolder\\missing\"", EXP | TITLE, BASE | MULTI, DE_WLD, 1,
     "\"nofolder\\missing\""},
    {"N82 multi wld must-exist \"notes.txt\"", EXP | TITLE, BASE | FME | MULTI, DE_WLD, 1,
     "\"notes.txt\""},
    {"N83 multi save wld overwrite-prompt \"savegame\", Yes", EXP | SAVE | YES | TITLE,
     BASE | MULTI | OVER, DE_WLD, 1, "\"savegame\""},
    {"N84 multi wld must-exist \"savegame\"", EXP | TITLE, BASE | FME | MULTI, DE_WLD, 1,
     "\"savegame\""},
    /* Several names under OFN_NOVALIDATE. */
    {"N85 multi wld no-validate \"missing\" \"other\"", EXP | TITLE,
     BASE | MULTI | OFN_NOVALIDATE, DE_WLD, 1, "\"missing\" \"other\""},
    {"N86 multi wld no-validate \"savegame\"", EXP | TITLE, BASE | MULTI | OFN_NOVALIDATE,
     DE_WLD, 1, "\"savegame\""},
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
    if (step == 0 && (cur->kind & CANCEL)) {
        post_command(dlg, IDCANCEL);
        step = 9;
        return;
    }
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
        return;
    }
    /* OK left the dialog open without a box: say where it is. */
    if (step == 1 && ticks > 12 && IsWindow(dlg)) {
        char folder[MAX_PATH], text[MAX_PATH];
        folder[0] = text[0] = 0;
        if (cur->kind & EXP)
            SendMessageA(dlg, CDM_GETFOLDERPATH, sizeof folder, (LPARAM)folder);
        GetDlgItemTextA(dlg, edt1, text, sizeof text);
        put("  still open: folder \"%s\" name \"%s\"\r\n", folder, text);
        post_command(dlg, IDCANCEL);
        step = 3;
    }
}

static UINT_PTR CALLBACK hook(HWND h, UINT m, WPARAM w, LPARAM l)
{
    if (m == WM_NOTIFY && ((NMHDR *)l)->code == CDN_INITDONE) {
        const char *ext = (cur->kind & SETTXT) ? "txt" : (cur->kind & SETEMPTY) ? "" : 0;
        if (cur->kind & (SETNULL | SETEMPTY | SETTXT))
            SendMessageA(GetParent(h), CDM_SETDEFEXT, 0, (LPARAM)ext);
    }
    return m == WM_INITDIALOG && !(cur->kind & EXP);
}

static void run(const struct test *t)
{
    static const char filter[] = "Worlds (*.wld)\0*.wld\0Text (*.txt)\0*.txt\0All (*.*)\0*.*\0";
    static char custom[64];
    char file[1024], title[260];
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
    o.lpstrFilter = (t->kind & NOFILTER) ? 0 : t->filters ? t->filters : filter;
    o.nFilterIndex = t->filter;
    if (t->kind & CUSTOM) {
        for (i = 0; i < (int)sizeof custom; i++)
            custom[i] = 0;
        lstrcpyA(custom, "Custom");
        lstrcpyA(custom + 7, "*.sav");
        o.lpstrCustomFilter = custom;
        o.nMaxCustFilter = sizeof custom;
    }
    o.lpstrFile = file;
    o.nMaxFile = sizeof file;
    title[0] = 0;
    if (t->kind & TITLE) {
        o.lpstrFileTitle = title;
        o.nMaxFileTitle = sizeof title;
    }
    if (t->kind & PREFILL) {
        for (i = 0; i < 40; i++)
            file[i] = 'X';
        o.nFileOffset = 0x7777;
        o.nFileExtension = 0x7777;
    }
    o.lpstrInitialDir = t->dir ? t->dir : "C:\\DEFEXT\\D";
    o.lpstrDefExt = t->defext == DE_WLD          ? "wld"
                    : t->defext == DE_EMPTY      ? ""
                    : t->defext == DE_WLD_UPPER ? "WLD"
                    : t->defext == DE_DOT        ? ".wld"
                    : t->defext == DE_TXT        ? "txt"
                                                 : 0;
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
    if (t->kind & TITLE)
        put("  title \"%s\"\r\n", title);
}

/* The extensions HKEY_CLASSES_ROOT has a key for, with its default
   value. */
static void classes(void)
{
    char name[256], value[256];
    DWORD i, n;
    LONG size;
    for (i = 0;; i++) {
        n = sizeof name;
        if (RegEnumKeyExA(HKEY_CLASSES_ROOT, i, name, &n, 0, 0, 0, 0) != ERROR_SUCCESS)
            break;
        if (name[0] != '.')
            continue;
        size = sizeof value;
        if (RegQueryValueA(HKEY_CLASSES_ROOT, name, value, &size) != ERROR_SUCCESS)
            value[0] = 0;
        put("class %s \"%s\"\r\n", name, value);
    }
}

void start(void)
{
    int i;
    CreateDirectoryA("C:\\DEFEXT", 0);
    CreateDirectoryA("C:\\DEFEXT\\D", 0);
    log = CreateFileA("C:\\DEFEXT\\DEFEXT.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, 0);
    put("version %08X\r\n", GetVersion());
    classes();
    make("savegame.wld");
    make("other.wld");
    make("both");
    make("both.wld");
    make("bare");
    make("notes.txt");
    make("save.game");
    make("sub.wld");
    CreateDirectoryA("C:\\DEFEXT\\D\\sub", 0);
    CreateDirectoryA("C:\\DEFEXT\\D\\save.wld", 0);
    CreateDirectoryA(DOTDIR, 0);
    make("..\\MY.DIR\\bare");
    make("..\\MY.DIR\\savegame.wld");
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
