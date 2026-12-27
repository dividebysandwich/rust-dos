/* PROBE.EXE: measures GDI32 AddFontResourceA and RemoveFontResourceA on
   Windows 98 SE for standard .FON/.TTF files (full paths, bare names,
   cross-form add/remove, repeated remove), edge cases, and bare-name
   directory search order. Writes C:\PROBE\OUT.TXT ending with "done".
   Built without the C runtime (build.sh). */
#include <windows.h>

static HANDLE log_file;

static void put(const char *fmt, ...)
{
    char line[600];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(log_file, line, (DWORD)n, &w, 0);
}

static void test_add_rem(const char *tag, const char *path)
{
    int r_add;
    BOOL r_rem;
    DWORD e_add, e_rem;

    SetLastError(0);
    r_add = AddFontResourceA(path);
    e_add = GetLastError();

    SetLastError(0);
    r_rem = RemoveFontResourceA(path);
    e_rem = GetLastError();

    put("%s: path=%s add=%d (err=%lu) rem=%d (err=%lu)\r\n",
        tag, path ? path : "<NULL>", r_add, e_add, (int)r_rem, e_rem);
}

static void test_add_only(const char *tag, const char *path)
{
    int r;
    DWORD e;
    SetLastError(0);
    r = AddFontResourceA(path);
    e = GetLastError();
    put("%s: add path=%s ret=%d (err=%lu)\r\n",
        tag, path ? path : "<NULL>", r, e);
}

static void test_rem_only(const char *tag, const char *path)
{
    BOOL r;
    DWORD e;
    SetLastError(0);
    r = RemoveFontResourceA(path);
    e = GetLastError();
    put("%s: rem path=%s ret=%d (err=%lu)\r\n",
        tag, path ? path : "<NULL>", (int)r, e);
}

static void list_fonts_dir(void)
{
    WIN32_FIND_DATAA fd;
    HANDLE h;
    int count = 0;

    put("=== LIST C:\\WINDOWS\\FONTS\\*.FON ===\r\n");
    h = FindFirstFileA("C:\\WINDOWS\\FONTS\\*.FON", &fd);
    if (h == INVALID_HANDLE_VALUE) {
        put("FindFirstFileA failed err=%lu\r\n", GetLastError());
        return;
    }
    do {
        put("fon: %s size=%lu attr=0x%08lX\r\n",
            fd.cFileName, fd.nFileSizeLow, fd.dwFileAttributes);
        count++;
    } while (FindNextFileA(h, &fd));
    FindClose(h);
    put("total_fon=%d\r\n", count);
}

static void make_path(char *dst, const char *dir, const char *name)
{
    wsprintfA(dst, "%s\\%s", dir, name);
}

static void copy_font(const char *src, const char *dir, const char *name)
{
    char dst[260];
    BOOL ok;
    make_path(dst, dir, name);
    ok = CopyFileA(src, dst, FALSE);
    if (!ok) {
        put("  WARN CopyFileA %s -> %s failed err=%lu\r\n", src, dst, GetLastError());
    }
}

static void del_font(const char *dir, const char *name)
{
    char dst[260];
    make_path(dst, dir, name);
    if (!DeleteFileA(dst)) {
        put("  WARN DeleteFileA %s failed err=%lu\r\n", dst, GetLastError());
    }
}

static void test_search_single(const char *label, const char *dir, const char *name)
{
    int r_add;
    BOOL r_rem;
    DWORD e_add, e_rem;

    copy_font("C:\\WINDOWS\\FONTS\\COURE.FON", dir, name);
    SetLastError(0);
    r_add = AddFontResourceA(name);
    e_add = GetLastError();
    SetLastError(0);
    r_rem = RemoveFontResourceA(name);
    e_rem = GetLastError();
    put("search_single %s (%s in %s): add=%d (err=%lu) rem=%d (err=%lu)\r\n",
        label, name, dir, r_add, e_add, (int)r_rem, e_rem);
    del_font(dir, name);
}

static void test_search_pair(const char *label,
                             const char *dir_vga, const char *dir_coure,
                             const char *name)
{
    int r_add;
    BOOL r_rem;
    DWORD e_add, e_rem;

    copy_font("C:\\WINDOWS\\FONTS\\VGASYS.FON", dir_vga, name);
    copy_font("C:\\WINDOWS\\FONTS\\COURE.FON", dir_coure, name);
    SetLastError(0);
    r_add = AddFontResourceA(name);
    e_add = GetLastError();
    SetLastError(0);
    r_rem = RemoveFontResourceA(name);
    e_rem = GetLastError();
    put("search_pair %s (%s: vgasys=%s coure=%s): add=%d (err=%lu) rem=%d (err=%lu)\r\n",
        label, name, dir_vga, dir_coure, r_add, e_add, (int)r_rem, e_rem);
    del_font(dir_vga, name);
    del_font(dir_coure, name);
}

void start(void)
{
    static const char *full_paths[] = {
        "C:\\WINDOWS\\FONTS\\vgasys.fon",
        "C:\\WINDOWS\\FONTS\\vgafix.fon",
        "C:\\WINDOWS\\FONTS\\vgaoem.fon",
        "C:\\WINDOWS\\FONTS\\sserife.fon",
        "C:\\WINDOWS\\FONTS\\serife.fon",
        "C:\\WINDOWS\\FONTS\\coure.fon",
        "C:\\WINDOWS\\FONTS\\smalle.fon",
        "C:\\WINDOWS\\FONTS\\symbole.fon",
        "C:\\WINDOWS\\FONTS\\modern.fon",
        "C:\\WINDOWS\\FONTS\\roman.fon",
        "C:\\WINDOWS\\FONTS\\script.fon",
        "C:\\WINDOWS\\FONTS\\arial.ttf",
        0
    };
    static const char *bare_names[] = {
        "vgasys.fon",
        "sserife.fon",
        "coure.fon",
        "arial.ttf",
        0
    };
    char cwd[260];
    HANDLE f;
    DWORD w;
    int i;

    CreateDirectoryA("C:\\PROBE", 0);
    SetCurrentDirectoryA("C:\\PROBE");
    log_file = CreateFileA("C:\\PROBE\\OUT.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);

    cwd[0] = 0;
    GetCurrentDirectoryA(sizeof(cwd), cwd);
    put("cwd=%s\r\n", cwd);

    list_fonts_dir();

    put("=== FULL PATHS ===\r\n");
    for (i = 0; full_paths[i]; i++) {
        test_add_rem("full", full_paths[i]);
    }

    put("=== BARE NAMES ===\r\n");
    for (i = 0; bare_names[i]; i++) {
        test_add_rem("bare", bare_names[i]);
    }

    put("=== CROSS-FORM ===\r\n");
    test_add_only("cross1_full_add", "C:\\WINDOWS\\FONTS\\vgasys.fon");
    test_rem_only("cross1_bare_rem", "vgasys.fon");
    test_add_only("cross2_bare_add", "vgasys.fon");
    test_rem_only("cross2_full_rem", "C:\\WINDOWS\\FONTS\\vgasys.fon");

    put("=== REPEATED REMOVE ===\r\n");
    test_rem_only("rep_vgasys_bare_1", "vgasys.fon");
    test_rem_only("rep_vgasys_bare_2", "vgasys.fon");
    test_rem_only("rep_vgasys_bare_3", "vgasys.fon");
    test_rem_only("rep_vgasys_full_1", "C:\\WINDOWS\\FONTS\\vgasys.fon");
    test_rem_only("rep_vgasys_full_2", "C:\\WINDOWS\\FONTS\\vgasys.fon");
    test_rem_only("rep_sserife_bare_1", "sserife.fon");
    test_rem_only("rep_sserife_bare_2", "sserife.fon");
    test_rem_only("rep_sserife_bare_3", "sserife.fon");
    test_rem_only("rep_sserife_full_1", "C:\\WINDOWS\\FONTS\\sserife.fon");
    test_rem_only("rep_sserife_full_2", "C:\\WINDOWS\\FONTS\\sserife.fon");

    put("=== EDGE CASES ===\r\n");
    test_add_rem("edge_empty", "");
    test_add_rem("edge_dot", ".");
    test_add_rem("edge_fonts_dir", "C:\\WINDOWS\\FONTS");
    test_add_rem("edge_missing", "MISSING.FON");
    test_add_rem("edge_win_ini", "WIN.INI");
    test_add_rem("edge_kernel32_bare", "KERNEL32.DLL");
    test_add_rem("edge_kernel32_full", "C:\\WINDOWS\\SYSTEM\\KERNEL32.DLL");

    f = CreateFileA("C:\\PROBE\\FAKE.FON", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    if (f != INVALID_HANDLE_VALUE) {
        WriteFile(f, "MZ", 2, &w, 0);
        CloseHandle(f);
    }
    test_add_rem("edge_fake_full", "C:\\PROBE\\FAKE.FON");
    test_add_rem("edge_fake_bare", "FAKE.FON");
    DeleteFileA("C:\\PROBE\\FAKE.FON");

    put("=== BARE-NAME SEARCH ORDER ===\r\n");
    test_search_single("cwd_only", "C:\\PROBE", "P4378.FON");
    test_search_single("fonts_only", "C:\\WINDOWS\\FONTS", "P4378A.FON");
    test_search_single("win_only", "C:\\WINDOWS", "P4378B.FON");
    test_search_single("sys_only", "C:\\WINDOWS\\SYSTEM", "P4378C.FON");

    test_search_pair("cwd_vs_fonts", "C:\\PROBE", "C:\\WINDOWS\\FONTS", "P4378D.FON");
    test_search_pair("fonts_vs_cwd", "C:\\WINDOWS\\FONTS", "C:\\PROBE", "P4378E.FON");
    test_search_pair("fonts_vs_win", "C:\\WINDOWS\\FONTS", "C:\\WINDOWS", "P4378F.FON");
    test_search_pair("cwd_vs_win", "C:\\PROBE", "C:\\WINDOWS", "P4378G.FON");
    test_search_pair("win_vs_sys", "C:\\WINDOWS", "C:\\WINDOWS\\SYSTEM", "P4378H.FON");
    test_search_pair("fonts_vs_sys", "C:\\WINDOWS\\FONTS", "C:\\WINDOWS\\SYSTEM", "P4378I.FON");
    test_search_pair("cwd_vs_sys", "C:\\PROBE", "C:\\WINDOWS\\SYSTEM", "P4378J.FON");

    FlushFileBuffers(log_file);
    put("=== NULL POINTER ===\r\n");
    FlushFileBuffers(log_file);
    test_add_rem("edge_null", 0);

    put("done\r\n");
    FlushFileBuffers(log_file);
    CloseHandle(log_file);
    ExitProcess(0);
}
