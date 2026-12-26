/* What the 16-bit GetProcAddress gives for names such as "#6" on
 * Windows 98 (issue 2540). Writes its results to HASHPRB.TXT, in its own
 * folder.
 *
 * It goes through HASHDLL.DLL, VER.DLL and KERNEL twice. Pass 1 has the
 * plain numbers and names, and pass 2 the others, so a crash in an odd
 * case can't lose a plain one. For each module, it logs what each number
 * gives. Then it logs what each name gives, and every number of that pass
 * that gives the same address.
 *
 * It looks for no particular result and calls none of the functions it
 * finds. The log is closed after every line, so a crash leaves the lines
 * before it. In HASHDLL.DLL, 6 has no name and 7 is NAMED7.
 */
#include <windows.h>

static const UINT numbers[] = {
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16,
    250, 999, 0, 65534U, 65535U
};

#define PLAIN_NUMBERS 16

#define NUMBERS (sizeof(numbers) / sizeof(numbers[0]))

static DWORD found[NUMBERS];

static const char *const names[] = {
    "NAMED7", "ANON6", "GetFileVersionInfoSize", "GetVersion",
    "NoSuchName", "#6", "#7", "#11", "#3",
    "named7", "VERQUERYVALUE",
    "#06", "#0006", "# 6", " #6", "#6 ", "#6x", "#x6", "#0x6", "#+6",
    "#-6", "##6", "#", "#0", "#00", "#250", "#999", "#65535", "#65536",
    "#65542", "#4294967302", "6", ""
};

#define NAMES (sizeof(names) / sizeof(names[0]))
#define PLAIN_NAMES 9

static char log_name[260];
static char text[400];

static void say(void)
{
    OFSTRUCT of;
    HFILE file = OpenFile(log_name, &of, OF_WRITE);

    if (file == HFILE_ERROR)
        return;
    _llseek(file, 0L, 2);
    lstrcat(text, "\r\n");
    _lwrite(file, text, lstrlen(text));
    _lclose(file);
}

static void look(const char *module, HINSTANCE handle, int pass)
{
    UINT numbers_end = pass == 1 ? PLAIN_NUMBERS : NUMBERS;
    UINT names_end = pass == 1 ? PLAIN_NAMES : NAMES;
    UINT i, j;
    DWORD p;

    for (i = 0; i < numbers_end; i++) {
        found[i] = (DWORD)GetProcAddress(handle, MAKEINTRESOURCE(numbers[i]));
        wsprintf(text, "%d %s number %u: %08lX", pass, (LPSTR)module,
                 numbers[i], found[i]);
        say();
    }
    for (i = pass == 1 ? 0 : PLAIN_NAMES; i < names_end; i++) {
        p = (DWORD)GetProcAddress(handle, names[i]);
        wsprintf(text, "%d %s name [%s]: %08lX, equal to numbers:", pass,
                 (LPSTR)module, (LPSTR)names[i], p);
        for (j = 0; j < numbers_end; j++)
            if (found[j] == p)
                wsprintf(text + lstrlen(text), " %u", numbers[j]);
        say();
    }
}

static void look_at_all(int pass)
{
    static const char *const files[] = { "HASHDLL.DLL", "VER.DLL" };
    static const char *const labels[] = { "HASHDLL", "VER" };
    HINSTANCE dll;
    UINT i;

    for (i = 0; i < 2; i++) {
        dll = LoadLibrary(files[i]);
        if ((UINT)dll < 32) {
            wsprintf(text, "%d %s: LoadLibrary gave %u", pass,
                     (LPSTR)files[i], (UINT)dll);
            say();
            continue;
        }
        look(labels[i], dll, pass);
        FreeLibrary(dll);
    }
    look("KERNEL", (HINSTANCE)GetModuleHandle("KERNEL"), pass);
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR command,
                   int show)
{
    HFILE file;
    DWORD version;
    int end;

    (void)previous;
    (void)command;
    (void)show;
    end = GetModuleFileName(instance, log_name, sizeof(log_name) - 12);
    while (end > 0 && log_name[end - 1] != '\\')
        end--;
    lstrcpy(log_name + end, "HASHPRB.TXT");
    file = _lcreat(log_name, 0);
    if (file == HFILE_ERROR) {
        MessageBox(NULL, "HASHPRB.TXT can't be made.", "HASHPRB", MB_OK);
        return 2;
    }
    _lclose(file);

    version = GetVersion();
    wsprintf(text, "== start, GetVersion %04X%04X", HIWORD(version),
             LOWORD(version));
    say();
    look_at_all(1);
    look_at_all(2);
    lstrcpy(text, "== end");
    say();
    MessageBox(NULL, "Done.", "HASHPRB", MB_OK);
    return 0;
}
