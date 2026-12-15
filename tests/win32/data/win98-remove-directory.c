/*
 * Probe RemoveDirectoryA and MSVCRT _rmdir on Windows 98 SE (86Box).
 *
 * Build with i686-w64-mingw32-gcc:
 *   i686-w64-mingw32-gcc -O2 -Wall -o PROBE.EXE win98-remove-directory.c
 *
 * Run via tools/guest_probe.py on Windows 98 SE with an ISO mounted on D:
 * so cross-drive SetCurrentDirectoryA("D:\\") and read-only root cases
 * run too. Writes results to C:\RMDIRTST\RESULTS.TXT.
 */

#include <windows.h>
#include <stdio.h>
#include <string.h>

static void check_rm(FILE *f, const char *name, const char *path,
                     const char *check_path) {
    SetLastError(0x12345678);
    BOOL ok = RemoveDirectoryA(path);
    DWORD err = GetLastError();
    int exists = -1;
    if (check_path) {
        DWORD attr = GetFileAttributesA(check_path);
        exists = attr != INVALID_FILE_ATTRIBUTES ? 1 : 0;
    }
    fprintf(f, "%s: ok=%d err=%lu exists=%d\n",
            name, ok ? 1 : 0, (unsigned long)err, exists);
}

int main(int argc, char **argv) {
    if (argc >= 3 && strcmp(argv[1], "child_hold") == 0) {
        SetCurrentDirectoryA(argv[2]);
        HANDLE ev_ready = OpenEventA(EVENT_ALL_ACCESS, FALSE, "ProbeRmdirReady");
        HANDLE ev_go = OpenEventA(EVENT_ALL_ACCESS, FALSE, "ProbeRmdirGo");
        if (ev_ready) SetEvent(ev_ready);
        if (ev_go) WaitForSingleObject(ev_go, 15000);
        if (ev_ready) CloseHandle(ev_ready);
        if (ev_go) CloseHandle(ev_go);
        return 0;
    }

    CreateDirectoryA("C:\\RMDIRTST", NULL);
    FILE *f = fopen("C:\\RMDIRTST\\RESULTS.TXT", "w");
    if (!f) return 1;

    SetCurrentDirectoryA("C:\\RMDIRTST");

    /* 1. Same process CWD: exact, lower case, trailing dot, spaced dot. */
    CreateDirectoryA("C:\\RMDIRTST\\SubOne", NULL);
    SetCurrentDirectoryA("C:\\RMDIRTST\\SubOne");
    check_rm(f, "same_proc_cwd_short", "C:\\RMDIRTST\\SubOne",
             "C:\\RMDIRTST\\SubOne");
    check_rm(f, "same_proc_cwd_lower", "c:\\rmdirtst\\subone",
             "C:\\RMDIRTST\\SubOne");
    check_rm(f, "same_proc_cwd_trailing_dot", "C:\\RMDIRTST\\SubOne.",
             "C:\\RMDIRTST\\SubOne");
    check_rm(f, "same_proc_cwd_sp_dot", "C:\\RMDIRTST\\SubOne\\. ",
             "C:\\RMDIRTST\\SubOne");
    check_rm(f, "same_proc_cwd_dot_sp", ". ", "C:\\RMDIRTST\\SubOne");
    SetCurrentDirectoryA("C:\\RMDIRTST");
    RemoveDirectoryA("C:\\RMDIRTST\\SubOne");

    /* 1b. Accented CP1252 folder name: Ü (0xDC) vs ü (0xFC). */
    const char *acc_up = "C:\\RMDIRTST\\\xdc" "bung";
    const char *acc_lo = "C:\\RMDIRTST\\\xfc" "bung";
    CreateDirectoryA(acc_up, NULL);
    SetCurrentDirectoryA(acc_up);
    check_rm(f, "same_proc_cwd_accent_case", acc_lo, acc_up);
    SetCurrentDirectoryA("C:\\RMDIRTST");
    RemoveDirectoryA(acc_up);

    /* 2. Long GUID name with trailing slash (InstallShield 6 cleanup). */
    const char *guid =
        "C:\\RMDIRTST\\{55dcf5d5-5e4b-11d5-b6fd-0090271a6b38}";
    const char *guid_slash =
        "C:\\RMDIRTST\\{55dcf5d5-5e4b-11d5-b6fd-0090271a6b38}\\";
    CreateDirectoryA(guid, NULL);
    SetCurrentDirectoryA(guid);
    check_rm(f, "same_proc_cwd_guid_slash", guid_slash, guid);
    SetCurrentDirectoryA("C:\\RMDIRTST");
    check_rm(f, "after_chdir_guid_slash", guid_slash, guid);

    /* 3. Long name CWD vs 8.3 short alias (fresh directory each time). */
    const char *long1 = "C:\\RMDIRTST\\LongFolderOne";
    char short1[MAX_PATH] = {0};
    CreateDirectoryA(long1, NULL);
    GetShortPathNameA(long1, short1, sizeof(short1));
    SetCurrentDirectoryA(long1);
    check_rm(f, "cwd_long_rm_short", short1, long1);
    check_rm(f, "deleted_cwd_still_16", long1, long1);
    SetCurrentDirectoryA("C:\\RMDIRTST");
    RemoveDirectoryA(long1);

    const char *long2 = "C:\\RMDIRTST\\LongFolderTwo";
    char short2[MAX_PATH] = {0};
    CreateDirectoryA(long2, NULL);
    GetShortPathNameA(long2, short2, sizeof(short2));
    SetCurrentDirectoryA(short2);
    check_rm(f, "cwd_short_rm_long", long2, long2);
    SetCurrentDirectoryA("C:\\RMDIRTST");
    RemoveDirectoryA(long2);

    const char *long3 = "C:\\RMDIRTST\\LongFolderThree";
    char short3[MAX_PATH] = {0};
    CreateDirectoryA(long3, NULL);
    GetShortPathNameA(long3, short3, sizeof(short3));
    SetCurrentDirectoryA(short3);
    check_rm(f, "cwd_short_rm_short", short3, long3);
    SetCurrentDirectoryA("C:\\RMDIRTST");
    RemoveDirectoryA(long3);

    /* 4. Relative "." while CWD. */
    CreateDirectoryA("C:\\RMDIRTST\\SUBDOT", NULL);
    SetCurrentDirectoryA("C:\\RMDIRTST\\SUBDOT");
    check_rm(f, "same_proc_cwd_dot", ".", "C:\\RMDIRTST\\SUBDOT");
    SetCurrentDirectoryA("C:\\RMDIRTST");
    RemoveDirectoryA("C:\\RMDIRTST\\SUBDOT");

    /* 5. Parent of CWD. */
    CreateDirectoryA("C:\\RMDIRTST\\PAR", NULL);
    CreateDirectoryA("C:\\RMDIRTST\\PAR\\CHD", NULL);
    SetCurrentDirectoryA("C:\\RMDIRTST\\PAR\\CHD");
    check_rm(f, "parent_of_cwd_abs", "C:\\RMDIRTST\\PAR",
             "C:\\RMDIRTST\\PAR");
    check_rm(f, "parent_of_cwd_dotdot", "..", "C:\\RMDIRTST\\PAR");
    check_rm(f, "parent_of_cwd_dotdot_sp", ".. ", "C:\\RMDIRTST\\PAR");
    check_rm(f, "parent_of_cwd_c_dotdot", "C:..", "C:\\RMDIRTST\\PAR");
    SetCurrentDirectoryA("C:\\RMDIRTST");
    RemoveDirectoryA("C:\\RMDIRTST\\PAR\\CHD");
    RemoveDirectoryA("C:\\RMDIRTST\\PAR");

    /* 6. Root directory as CWD vs not CWD. */
    SetCurrentDirectoryA("C:\\");
    check_rm(f, "root_as_cwd", "C:\\", "C:\\");
    SetCurrentDirectoryA("C:\\RMDIRTST");
    check_rm(f, "root_not_cwd", "C:\\", "C:\\");

    /* 7. Another process holds the directory as its CWD. */
    const char *other = "C:\\RMDIRTST\\OTHER";
    CreateDirectoryA(other, NULL);
    HANDLE ev_ready = CreateEventA(NULL, TRUE, FALSE, "ProbeRmdirReady");
    HANDLE ev_go = CreateEventA(NULL, TRUE, FALSE, "ProbeRmdirGo");
    char exe[MAX_PATH];
    GetModuleFileNameA(NULL, exe, sizeof(exe));
    char cmd[MAX_PATH * 2];
    wsprintfA(cmd, "\"%s\" child_hold \"%s\"", exe, other);
    STARTUPINFOA si = {0};
    si.cb = sizeof(si);
    PROCESS_INFORMATION pi = {0};
    if (CreateProcessA(NULL, cmd, NULL, NULL, FALSE, 0, NULL,
                       "C:\\RMDIRTST", &si, &pi)) {
        WaitForSingleObject(ev_ready, 10000);
        check_rm(f, "other_proc_cwd_alive", other, other);
        SetEvent(ev_go);
        WaitForSingleObject(pi.hProcess, 10000);
        CloseHandle(pi.hThread);
        CloseHandle(pi.hProcess);
        check_rm(f, "other_proc_cwd_exited", other, other);
    } else {
        fprintf(f, "other_proc_spawn_failed: err=%lu\n",
                (unsigned long)GetLastError());
    }
    CloseHandle(ev_ready);
    CloseHandle(ev_go);

    /* 8. Non-empty, missing, file, empty path, trailing slash. */
    CreateDirectoryA("C:\\RMDIRTST\\NONEMPTY", NULL);
    HANDLE hf = CreateFileA("C:\\RMDIRTST\\NONEMPTY\\F.TXT", GENERIC_WRITE,
                            0, NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL,
                            NULL);
    if (hf != INVALID_HANDLE_VALUE) CloseHandle(hf);
    check_rm(f, "non_empty", "C:\\RMDIRTST\\NONEMPTY",
             "C:\\RMDIRTST\\NONEMPTY");
    DeleteFileA("C:\\RMDIRTST\\NONEMPTY\\F.TXT");
    RemoveDirectoryA("C:\\RMDIRTST\\NONEMPTY");

    check_rm(f, "missing", "C:\\RMDIRTST\\NOSUCH", "C:\\RMDIRTST\\NOSUCH");

    hf = CreateFileA("C:\\RMDIRTST\\AFILE", GENERIC_WRITE, 0, NULL,
                     CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (hf != INVALID_HANDLE_VALUE) CloseHandle(hf);
    check_rm(f, "file_not_dir", "C:\\RMDIRTST\\AFILE",
             "C:\\RMDIRTST\\AFILE");
    DeleteFileA("C:\\RMDIRTST\\AFILE");

    check_rm(f, "empty_path", "", NULL);
    check_rm(f, "unc_path", "\\\\server\\share", NULL);

    CreateDirectoryA("C:\\RMDIRTST\\TRL", NULL);
    check_rm(f, "trailing_slash_ok", "C:\\RMDIRTST\\TRL\\",
             "C:\\RMDIRTST\\TRL");

    /* 9. Cross-drive CWD switch to D:\ and read-only D: paths. */
    CreateDirectoryA("C:\\RMDIRTST\\SUBC", NULL);
    SetCurrentDirectoryA("C:\\RMDIRTST\\SUBC");
    DWORD dt = GetDriveTypeA("D:\\");
    if (dt != DRIVE_NO_ROOT_DIR) {
        BOOL cd_d = SetCurrentDirectoryA("D:\\");
        fprintf(f, "chdir_d: ok=%d\n", cd_d ? 1 : 0);
        check_rm(f, "c_dotdot_from_d", "C:..", "C:\\RMDIRTST\\SUBC");
        check_rm(f, "subc_after_chdir_d", "C:\\RMDIRTST\\SUBC",
                 "C:\\RMDIRTST\\SUBC");
        char after_c[MAX_PATH] = {0};
        SetCurrentDirectoryA("C:");
        GetCurrentDirectoryA(sizeof(after_c), after_c);
        fprintf(f, "cwd_after_chdir_c_colon: %s\n", after_c);
        SetCurrentDirectoryA("D:\\");
        check_rm(f, "root_d_as_cwd", "D:\\", "D:\\");
        SetCurrentDirectoryA("C:\\RMDIRTST");
        check_rm(f, "root_d_not_cwd", "D:\\", "D:\\");
        check_rm(f, "cd_file", "D:\\HELLO.TXT", "D:\\HELLO.TXT");
        check_rm(f, "cd_missing", "D:\\NOSUCH", "D:\\NOSUCH");
    }
    SetCurrentDirectoryA("C:\\RMDIRTST");
    RemoveDirectoryA("C:\\RMDIRTST\\SUBC");

    /* 10. MSVCRT _rmdir on CWD, non-empty, trailing slash, cross-drive. */
    HMODULE crt = LoadLibraryA("msvcrt.dll");
    if (crt) {
        typedef int (__cdecl *rmdir_fn)(const char *);
        typedef int *(__cdecl *errno_fn)(void);
        typedef unsigned long *(__cdecl *doserrno_fn)(void);
        rmdir_fn p_rmdir = (rmdir_fn)GetProcAddress(crt, "_rmdir");
        errno_fn p_errno = (errno_fn)GetProcAddress(crt, "_errno");
        doserrno_fn p_doserrno =
            (doserrno_fn)GetProcAddress(crt, "__doserrno");
        if (p_rmdir && p_errno && p_doserrno) {
            CreateDirectoryA("C:\\RMDIRTST\\CRTSUB", NULL);
            SetCurrentDirectoryA("C:\\RMDIRTST\\CRTSUB");
            *p_errno() = 0;
            *p_doserrno() = 0;
            SetLastError(0x12345678);
            int r = p_rmdir("C:\\RMDIRTST\\CRTSUB");
            fprintf(f, "msvcrt_rmdir_cwd: r=%d errno=%d doserrno=%lu gle=%lu\n",
                    r, *p_errno(), *p_doserrno(),
                    (unsigned long)GetLastError());
            SetCurrentDirectoryA("C:\\RMDIRTST");
            RemoveDirectoryA("C:\\RMDIRTST\\CRTSUB");

            CreateDirectoryA("C:\\RMDIRTST\\CRTNE", NULL);
            HANDLE h2 = CreateFileA("C:\\RMDIRTST\\CRTNE\\F.TXT",
                                    GENERIC_WRITE, 0, NULL, CREATE_ALWAYS,
                                    FILE_ATTRIBUTE_NORMAL, NULL);
            if (h2 != INVALID_HANDLE_VALUE) CloseHandle(h2);
            *p_errno() = 0;
            *p_doserrno() = 0;
            SetLastError(0x12345678);
            r = p_rmdir("C:\\RMDIRTST\\CRTNE");
            fprintf(f,
                    "msvcrt_rmdir_nonempty: r=%d errno=%d doserrno=%lu gle=%lu\n",
                    r, *p_errno(), *p_doserrno(),
                    (unsigned long)GetLastError());
            DeleteFileA("C:\\RMDIRTST\\CRTNE\\F.TXT");
            RemoveDirectoryA("C:\\RMDIRTST\\CRTNE");

            CreateDirectoryA("C:\\RMDIRTST\\CRTTRL", NULL);
            *p_errno() = 0;
            *p_doserrno() = 0;
            SetLastError(0x12345678);
            r = p_rmdir("C:\\RMDIRTST\\CRTTRL\\");
            fprintf(f,
                    "msvcrt_rmdir_trailing_slash: r=%d errno=%d doserrno=%lu gle=%lu\n",
                    r, *p_errno(), *p_doserrno(),
                    (unsigned long)GetLastError());
            RemoveDirectoryA("C:\\RMDIRTST\\CRTTRL");

            *p_errno() = 0;
            *p_doserrno() = 0;
            SetLastError(0x12345678);
            r = p_rmdir("");
            fprintf(f,
                    "msvcrt_rmdir_empty: r=%d errno=%d doserrno=%lu gle=%lu\n",
                    r, *p_errno(), *p_doserrno(),
                    (unsigned long)GetLastError());

            if (dt != DRIVE_NO_ROOT_DIR) {
                CreateDirectoryA("C:\\RMDIRTST\\CRTD", NULL);
                SetCurrentDirectoryA("C:\\RMDIRTST\\CRTD");
                SetCurrentDirectoryA("D:\\");
                *p_errno() = 0;
                *p_doserrno() = 0;
                SetLastError(0x12345678);
                r = p_rmdir("C:\\RMDIRTST\\CRTD");
                fprintf(f,
                        "msvcrt_rmdir_after_chdir_d: r=%d errno=%d doserrno=%lu gle=%lu\n",
                        r, *p_errno(), *p_doserrno(),
                        (unsigned long)GetLastError());
                SetCurrentDirectoryA("C:\\RMDIRTST");
                RemoveDirectoryA("C:\\RMDIRTST\\CRTD");
            }
        }
        FreeLibrary(crt);
    }

    fprintf(f, "done\n");
    fflush(f);
    fclose(f);
    return 0;
}
