#include <windows.h>

static HANDLE log_file;
static char buf[128];
static STARTUPINFOA si;
static PROCESS_INFORMATION pi;
static SECURITY_ATTRIBUTES sa = {sizeof(sa), NULL, TRUE};

static void result(char *name, DWORD ret, DWORD n, DWORD value) {
    DWORD err = GetLastError(), written;
    char line[160];
    int len = wsprintfA(line, "%s ret=%lu err=%lu n=%lu value=%lu\r\n",
                        name, ret, err, n, value);
    WriteFile(log_file, line, len, &written, NULL);
    FlushFileBuffers(log_file);
}

static void io(char *name, HANDLE h, int write, DWORD size) {
    DWORD n = 999;
    BOOL ok;
    buf[0] = 0;
    SetLastError(1234);
    if (write)
        ok = WriteFile(h, "ABCD", size, &n, NULL);
    else
        ok = ReadFile(h, buf, size, &n, NULL);
    result(name, ok, n, buf[0]);
}

static char payload[131072], received[131072];

static void wait_result(char *name, HANDLE h) {
    DWORD ret;
    SetLastError(1234);
    ret = WaitForSingleObject(h, 0);
    result(name, ret, 0, 0);
    SetLastError(1234);
    ret = MsgWaitForMultipleObjects(1, &h, FALSE, 0, QS_ALLINPUT);
    result("msg-wait", ret, 0, 0);
    SetLastError(1234);
    ret = WaitForMultipleObjects(1, &h, FALSE, 0);
    result("multi-wait", ret, 0, 0);
}

static void mixed_wait(HANDLE pipe) {
    HANDLE event = CreateEventA(NULL, TRUE, TRUE, NULL), pair[2];
    DWORD ret;
    int i, all;
    for (i = 0; i < 2; ++i) {
        pair[i] = pipe;
        pair[1 - i] = event;
        for (all = 0; all < 2; ++all) {
            SetLastError(1234);
            ret = WaitForMultipleObjectsEx(2, pair, all, 0, TRUE);
            result("mixed-ex", ret, i, all);
            SetLastError(1234);
            ret = WaitForMultipleObjects(2, pair, all, 0);
            result("mixed", ret, i, all);
            SetLastError(1234);
            ret = MsgWaitForMultipleObjects(2, pair, all, 0, 0);
            result("mixed-msg", ret, i, all);
            SetLastError(1234);
            ret = MsgWaitForMultipleObjectsEx(2, pair, 0, 0, all ? MWMO_WAITALL : 0);
            result("mixed-msg-ex", ret, i, all);
        }
    }
    CloseHandle(event);
}

static void io_kind(int mode, int writing, int wrong) {
    HANDLE r, w, h;
    OVERLAPPED ov = {0};
    DWORD n = 999, avail = 999;
    char c = 'K';
    BOOL ok;
    CreatePipe(&r, &w, NULL, 0);
    h = (writing != wrong) ? w : r;
    if (!writing) WriteFile(w, "R", 1, &n, NULL);
    n = 999;
    ov.hEvent = CreateEventA(NULL, TRUE, FALSE, NULL);
    ov.Internal = 123;
    ov.InternalHigh = 456;
    SetLastError(1234);
    if (!mode)
        ok = writing ? WriteConsoleA(h, &c, 1, &n, NULL)
                     : ReadConsoleA(h, &c, 1, &n, NULL);
    else if (mode == 1)
        ok = writing ? WriteFile(h, &c, 1, &n, &ov)
                     : ReadFile(h, &c, 1, &n, &ov);
    else
        ok = writing ? WriteFile(h, NULL, 1, &n, NULL)
                     : ReadFile(h, NULL, 1, &n, NULL);
    result(!mode ? "console" : mode == 1 ? "overlap" : "null", ok, n,
           10 * writing + wrong);
    if (mode == 1) {
        SetLastError(1234);
        result("ov", WaitForSingleObject(ov.hEvent, 0), ov.Internal, ov.InternalHigh);
    }
    PeekNamedPipe(r, NULL, 0, NULL, &avail, NULL);
    SetLastError(1234);
    result("remaining", avail, c, 0);
    if (mode == 2 && writing && !wrong && avail) {
        ok = ReadFile(r, &c, 1, &n, NULL);
        SetLastError(1234);
        result("null-wrote-zero", ok, n, c == 0);
    }
    CloseHandle(ov.hEvent);
    CloseHandle(r);
    CloseHandle(w);
}

static void invalid_handles(void) {
    HANDLE h;
    OVERLAPPED ov = {0};
    DWORD n, ok, i;
    for (i = 0; i < 10; ++i) {
        h = i < 4 ? (HANDLE)0x1234 : INVALID_HANDLE_VALUE;
        n = 999;
        SetLastError(1234);
        if (i >= 8)
            ok = WriteConsoleA(i == 8 ? (HANDLE)0x1234 : h, "A", 1, &n, NULL);
        else if (i & 1)
            ok = WriteFile(h, "A", 1, &n, i & 2 ? &ov : NULL);
        else
            ok = ReadFile(h, buf, 1, &n, i & 2 ? &ov : NULL);
        result("invalid", ok, n, i);
    }
}

static void io_errors(void) {
    HANDLE r, w, event, h;
    OVERLAPPED ov = {0};
    DWORD i, n, ok;
    CreatePipe(&r, &w, NULL, 0);
    event = CreateEventA(NULL, TRUE, FALSE, NULL);
    for (i = 0; i < 13; ++i) {
        h = i < 8 ? event : (i == 9 || i == 10 ? w : r);
        n = 999;
        SetLastError(1234);
        if (i == 12)
            ok = WriteConsoleA(event, "A", 1, &n, NULL);
        else if (i & 1)
            ok = WriteFile(h, i < 4 ? "A" : NULL, 1, &n,
                           i < 8 && !(i & 2) ? NULL : &ov);
        else
            ok = ReadFile(h, i < 4 ? buf : NULL, 1, &n,
                          i < 8 && !(i & 2) ? NULL : &ov);
        result("io-error", ok, n, i);
    }
    CloseHandle(event);
    CloseHandle(w);
    CloseHandle(r);
}

static void duplicate_errors(void) {
    HANDLE r, w, dup, self = GetCurrentProcess();
    DWORD i, ok;
    for (i = 0; i < 8; ++i) {
        CreatePipe(&r, &w, NULL, 0);
        SetLastError(1234);
        ok = DuplicateHandle(self, i & 1 ? w : r, self, &dup, 0,
                             !!(i & 2), DUPLICATE_SAME_ACCESS |
                             (i & 4 ? DUPLICATE_CLOSE_SOURCE : 0));
        result("copy", ok, i, 0);
        if (ok) CloseHandle(dup);
        if (!(i & 4) || (i & 1)) CloseHandle(r);
        if (!(i & 4) || !(i & 1)) CloseHandle(w);
    }
}

static void duplicate_read(void) {
    HANDLE r, w, dup, self = GetCurrentProcess();
    BOOL ok;
    CreatePipe(&r, &w, NULL, 0);
    io("before-duplicate", w, 1, 2);
    SetLastError(1234);
    ok = DuplicateHandle(self, r, self, &dup, 0, TRUE,
                         DUPLICATE_CLOSE_SOURCE | DUPLICATE_SAME_ACCESS);
    result("move-reader", ok, 0, 0);
    io("old-reader", r, 0, 1);
    io("new-reader", dup, 0, 1);
    CloseHandle(w);
    CloseHandle(dup);
}

static void extras(void) {
    HANDLE r, w;
    DWORD n = 999, avail = 999;
    BOOL ok;
    CreatePipe(&r, &w, NULL, 0);
    mixed_wait(r);
    mixed_wait(w);
    SetLastError(1234);
    result("single-ex-read", WaitForSingleObjectEx(r, 0, TRUE), 0, 0);
    SetLastError(1234);
    result("single-ex-write", WaitForSingleObjectEx(w, 0, TRUE), 0, 0);
    wait_result("wait-empty", r);
    wait_result("wait-writer", w);
    io("write-one", w, 1, 1);
    wait_result("wait-data", r);
    SetLastError(1234);
    ok = PeekNamedPipe(r, NULL, 8, &n, &avail, NULL);
    result("peek-null", ok, n, avail);
    CloseHandle(w);
    wait_result("wait-closed", r);
    io("drain-one", r, 0, 1);
    io("read-none-closed", r, 0, 0);
    CloseHandle(r);
    CreatePipe(&r, &w, NULL, 0);
    CloseHandle(r);
    io("write-none-closed", w, 1, 0);
    CloseHandle(w);
}


static DWORD written, write_error;

static DWORD WINAPI fill(void *h) {
    DWORD ok;
    written = 999;
    SetLastError(1234);
    ok = WriteFile(h, payload, sizeof(payload), &written, NULL);
    write_error = GetLastError();
    return ok;
}

static void capacity(DWORD size, BOOL interrupt) {
    HANDLE r, w, thread;
    DWORD id, available = 0, count = 0, n, ret;
    BOOL ok;
    SetLastError(1234);
    ok = CreatePipe(&r, &w, NULL, size);
    if (!ok) {
        result("size-failed", ok, size, 0);
        return;
    }
    thread = CreateThread(NULL, 0, fill, w, 0, &id);
    Sleep(200);
    SetLastError(1234);
    ok = PeekNamedPipe(r, NULL, 0, NULL, &available, NULL);
    result("capacity", ok, size, available);
    GetExitCodeThread(thread, &ret);
    SetLastError(1234);
    result("before-drain", ret, size, interrupt);
    if (interrupt) CloseHandle(r);
    while (!interrupt && count < sizeof(payload) &&
           ReadFile(r, received, sizeof(received), &n, NULL) && n)
        count += n;
    WaitForSingleObject(thread, 1000);
    GetExitCodeThread(thread, &ret);
    SetLastError(1234);
    result("drained", ret, size, count);
    SetLastError(write_error);
    result("writer", ret, size, written);
    CloseHandle(thread);
    if (!interrupt) CloseHandle(r);
    CloseHandle(w);
}

static void inherit(int attributes, int duplicate, int inherit, int std) {
    HANDLE r, w, h, self = GetCurrentProcess();
    char cmd[96];
    DWORD code;
    BOOL ok;
    CreatePipe(&r, &w, attributes ? &sa : NULL, 0);
    h = w;
    if (duplicate >= 0)
        DuplicateHandle(self, w, self, &h, 0, duplicate, DUPLICATE_SAME_ACCESS);
    wsprintfA(cmd, "C:\\PRB\\PIPE.EXE check%lu", (DWORD)h);
    si.dwFlags = std ? STARTF_USESTDHANDLES : 0;
    si.hStdOutput = si.hStdError = h;
    si.hStdInput = r;
    ok = CreateProcessA(NULL, cmd, NULL, NULL, inherit, 0, NULL, NULL, &si, &pi);
    if (ok) {
        WaitForSingleObject(pi.hProcess, 5000);
        GetExitCodeProcess(pi.hProcess, &code);
        CloseHandle(pi.hThread);
        CloseHandle(pi.hProcess);
    }
    SetLastError(1234);
    result("inherit", ok, attributes * 1000 + (duplicate + 1) * 100 +
           inherit * 10 + std, ok ? code : 999);
    CloseHandle(r);
    CloseHandle(w);
    if (duplicate >= 0) CloseHandle(h);
}

static DWORD run_child(char *cmd, BOOL inherit) {
    DWORD code;
    if (!CreateProcessA(NULL, cmd, NULL, NULL, inherit, 0, NULL, NULL,
                        &si, &pi)) return 999;
    WaitForSingleObject(pi.hProcess, 5000);
    GetExitCodeProcess(pi.hProcess, &code);
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
    return code;
}

static BOOL redirect_to_null(void) {
    HANDLE h = CreateFileA("NUL", GENERIC_READ | GENERIC_WRITE,
                           FILE_SHARE_READ | FILE_SHARE_WRITE, NULL,
                           OPEN_EXISTING, 0, NULL);
    int i;
    if (h == INVALID_HANDLE_VALUE || GetFileType(h) == FILE_TYPE_PIPE) return FALSE;
    for (i = -10; i >= -12; --i) {
        if (!SetStdHandle(i, h) || GetStdHandle(i) != h) return FALSE;
    }
    return TRUE;
}

static void cross_process(void) {
    HANDLE r, w, copy, back, self = GetCurrentProcess();
    char cmd[] = "C:\\PRB\\PIPE.EXE check0";
    BOOL ok;
    si.dwFlags = 0;
    ok = CreateProcessA(NULL, cmd, NULL, NULL, FALSE, CREATE_SUSPENDED,
                        NULL, NULL, &si, &pi);
    if (!ok) {
        result("suspend-failed", 0, 0, 0);
        return;
    }
    CreatePipe(&r, &w, NULL, 0);
    SetLastError(1234);
    ok = DuplicateHandle(self, w, pi.hProcess, &copy, 0, FALSE,
                         DUPLICATE_CLOSE_SOURCE | DUPLICATE_SAME_ACCESS);
    result("to-child", ok, 0, 0);
    if (ok) {
        io("old-writer", w, 1, 1);
        SetLastError(1234);
        ok = DuplicateHandle(pi.hProcess, copy, self, &back, 0, TRUE,
                             DUPLICATE_CLOSE_SOURCE | DUPLICATE_SAME_ACCESS);
        result("move-back", ok, 0, 0);
        if (ok) {
            io("returned-writer", back, 1, 1);
            CloseHandle(back);
        }
    } else CloseHandle(w);
    ResumeThread(pi.hThread);
    WaitForSingleObject(pi.hProcess, 5000);
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
    io("cross-read", r, 0, 2);
    CloseHandle(r);
}

static void split(int private_pipe, int inherit, int same, int console) {
    HANDLE r, w, dup, self = GetCurrentProcess();
    char cmd[96];
    DWORD code;
    HANDLE pad[6];
    SECURITY_ATTRIBUTES no = {sizeof(no), NULL, FALSE};
    DWORD n;
    int i;
    for (i = 0; i < 6; ++i) pad[i] = CreateEventA(NULL, TRUE, FALSE, NULL);
    CreatePipe(&r, &w, private_pipe ? &no : &sa, 0);
    WriteFile(w, "Q", 1, &n, NULL);
    DuplicateHandle(self, w, self, &dup, 0, !private_pipe, DUPLICATE_SAME_ACCESS);
    wsprintfA(cmd, "C:\\PRB\\PIPE.EXE pair%lu,%lu", (DWORD)dup, (DWORD)w);
    si.dwFlags = STARTF_USESTDHANDLES;
    si.hStdInput = r;
    si.hStdOutput = same ? w : dup;
    si.hStdError = w;
    if (same)
        wsprintfA(cmd, "C:\\PRB\\PIPE.EXE pair%lu,%lu", (DWORD)w, (DWORD)w);
    if (console)
        wsprintfA(cmd, "C:\\PRB\\PIPECON.EXE pair%lu,%lu", (DWORD)dup, (DWORD)w);
    code = run_child(cmd, inherit);
    SetLastError(1234);
    result("pair", code, 100 * same + 10 * private_pipe + inherit, console);
    for (i = 0; i < 6; ++i) CloseHandle(pad[i]);
    CloseHandle(dup);
    CloseHandle(w);
    CloseHandle(r);
}

static DWORD pair(char *p) {
    HANDLE input = GetStdHandle(STD_INPUT_HANDLE);
    HANDLE out = GetStdHandle(STD_OUTPUT_HANDLE);
    char c = 0;
    HANDLE err = GetStdHandle(STD_ERROR_HANDLE);
    char cmd[96];
    DWORD a = 0, b = 0, flags, n;
    STARTUPINFOA startup;
    while (*p >= '0' && *p <= '9') a = 10 * a + (*p++ - '0');
    if (*p++ != ',') return 998;
    while (*p >= '0' && *p <= '9') b = 10 * b + (*p++ - '0');
    flags = (out == (HANDLE)a) + 2 * (err == (HANDLE)b) + 4 * (err != out);
    si.cb = sizeof(si);
    wsprintfA(cmd, "C:\\PRB\\PIPE.EXE check%lu", (DWORD)out);
    n = run_child(cmd, TRUE);
    if (n / 10 == 3) flags |= 8;
    if (n % 10 == 3) flags |= 4096;
    n = run_child(cmd, FALSE);
    if (n / 10 == 3) flags |= 16384;
    if (n % 10 == 3) flags |= 32768;
    if (GetFileType((HANDLE)a) == 3) flags |= 64;
    if (GetFileType((HANDLE)b) == 3) flags |= 128;
    if (GetFileType(out) == 3) flags |= 256;
    wsprintfA(cmd, "C:\\PRB\\PIPE.EXE check%lu", (DWORD)err);
    n = run_child(cmd, TRUE);
    if (n / 10 == 3) flags |= 512;
    if (n % 10 == 3) flags |= 8192;
    GetStartupInfoA(&startup);
    if (out == startup.hStdOutput) flags |= 1024;
    if (err == startup.hStdError) flags |= 2048;
    if (startup.hStdOutput == (HANDLE)a) flags |= 131072;
    if (startup.hStdError == (HANDLE)b) flags |= 262144;
    if (ReadFile(input, &c, 1, &n, NULL) && n == 1 && c == 'Q') flags |= 524288;
    if (!redirect_to_null()) return 996;
    flags |= 1048576;
    wsprintfA(cmd, "C:\\PRB\\PIPE.EXE check%lu", (DWORD)out);
    if (run_child(cmd, TRUE) / 10 == 3) flags |= 65536;
    wsprintfA(cmd, "C:\\PRB\\PIPE.EXE check%lu", (DWORD)err);
    if (run_child(cmd, TRUE) / 10 == 3) flags |= 2097152;
    wsprintfA(cmd, "C:\\PRB\\PIPE.EXE check%lu", (DWORD)input);
    if (run_child(cmd, TRUE) / 10 == 3) flags |= 4194304;
    if (CloseHandle(out)) flags |= 16;
    if (WriteFile(err, "X", 1, &n, NULL) && n == 1) flags |= 32;
    return flags;
}

/* The middle process gives no startup handles. Check all three
 * streams in its child, then verify the two outputs independently. */
static DWORD implicit_child(char *p) {
    HANDLE stream[3];
    DWORD i, n, flags = 0;
    char c = 0;
    for (i = 0; i < 3; ++i) {
        DWORD original = 0;
        if (*p++ != ',') return 998;
        while (*p >= '0' && *p <= '9') original = 10 * original + (*p++ - '0');
        stream[i] = GetStdHandle(-10 - i);
        if ((DWORD)stream[i] == original) flags |= 1 << i;
        if (GetFileType(stream[i]) == FILE_TYPE_PIPE) flags |= 8 << i;
    }
    if ((flags & 56) != 56) return flags;
    if (ReadFile(stream[0], &c, 1, &n, NULL) && n == 1 && c == 'I') flags |= 64;
    if (WriteFile(stream[1], "O", 1, &n, NULL) && n == 1) flags |= 128;
    if (WriteFile(stream[2], "E", 1, &n, NULL) && n == 1) flags |= 256;
    return flags;
}

static DWORD middle(BOOL inherit) {
    char cmd[96];
    si.cb = sizeof(si);
    wsprintfA(cmd, "C:\\PRB\\PIPE.EXE grand,%lu,%lu,%lu",
              (DWORD)GetStdHandle(-10), (DWORD)GetStdHandle(-11),
              (DWORD)GetStdHandle(-12));
    return run_child(cmd, inherit);
}

static void implicit_parent(BOOL inherit) {
    HANDLE pad[12], w, out, err;
    char cmd[96], c = 0;
    DWORD i, n, code, flags = 0;
    for (i = 0; i < 12; ++i) pad[i] = CreateEventA(NULL, TRUE, FALSE, NULL);
    si.dwFlags = STARTF_USESTDHANDLES;
    CreatePipe(&si.hStdInput, &w, &sa, 0);
    CreatePipe(&out, &si.hStdOutput, &sa, 0);
    CreatePipe(&err, &si.hStdError, &sa, 0);
    WriteFile(w, "I", 1, &n, NULL);
    CloseHandle(w);
    wsprintfA(cmd, "C:\\PRB\\PIPE.EXE middle%d", inherit);
    code = run_child(cmd, TRUE);
    CloseHandle(si.hStdInput);
    CloseHandle(si.hStdOutput);
    CloseHandle(si.hStdError);
    if (ReadFile(out, &c, 1, &n, NULL) && n == 1 && c == 'O') flags |= 1;
    if (ReadFile(err, &c, 1, &n, NULL) && n == 1 && c == 'E') flags |= 2;
    SetLastError(1234);
    result("implicit", code, inherit, flags);
    CloseHandle(out);
    CloseHandle(err);
    for (i = 0; i < 12; ++i) CloseHandle(pad[i]);
}

static DWORD crt_child(void) {
    HMODULE crt = LoadLibraryA("MSVCRT.DLL");
    int (__cdecl *rd)(int, void *, unsigned);
    int (__cdecl *wr)(int, const void *, unsigned);
    char c = 0;
    int n;
    if (!crt) return 999;
    rd = (void *)GetProcAddress(crt, "_read");
    wr = (void *)GetProcAddress(crt, "_write");
    if (!rd || !wr) return 998;
    n = rd(0, &c, 1);
    if (n != 1 || c != 'Y') return 997;
    return wr(1, &c, 1);
}

static void crt_parent(void) {
    HANDLE r, w, input, output;
    char cmd[] = "C:\\PRB\\PIPE.EXE crt", c = 0;
    DWORD n = 0, code;
    CreatePipe(&input, &w, &sa, 0);
    CreatePipe(&r, &output, &sa, 0);
    WriteFile(w, "Y", 1, &n, NULL);
    CloseHandle(w);
    si.dwFlags = STARTF_USESTDHANDLES;
    si.hStdInput = input;
    si.hStdOutput = si.hStdError = output;
    code = run_child(cmd, TRUE);
    CloseHandle(output);
    CloseHandle(input);
    ReadFile(r, &c, 1, &n, NULL);
    SetLastError(1234);
    result("crt", code, n, c);
    CloseHandle(r);
}

void start(void) {
    HANDLE r, w, dup, self;
    DWORD n, flags, version = GetVersion();
    BOOL ok;
    char cmd[] = "C:\\PRB\\PIPE.EXE child";
    char *p = GetCommandLineA();
    while (*p && *p != ' ') ++p;
    if (*p && lstrcmpA(p + 1, "crt") == 0) ExitProcess(crt_child());
    if (*p && p[1] == 'm') ExitProcess(middle(p[7] == '1'));
    if (*p && p[1] == 'g') ExitProcess(implicit_child(p + 6));
    if (*p && p[1] == 'p') ExitProcess(pair(p + 5));
    if (*p && p[1] == 'c' && p[2] == 'h' && p[3] == 'e') {
        DWORD h = 0;
        p += 6;
        while (*p >= '0' && *p <= '9') h = 10 * h + (*p++ - '0');
        ExitProcess(10 * GetFileType((HANDLE)h) +
                    GetFileType(GetStdHandle(STD_OUTPUT_HANDLE)));
    }
    if (*p && lstrcmpA(p + 1, "child") == 0) {
        HANDLE out = GetStdHandle(STD_OUTPUT_HANDLE);
        Sleep(100);
        ok = WriteFile(out, "Z", 1, &n, NULL);
        ExitProcess(ok ? GetFileType(out) : 99);
    }
    log_file = CreateFileA("C:\\PRB\\PIPE.TXT", GENERIC_WRITE, 0, NULL,
                           CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    SetLastError(1234);
    result("version", LOBYTE(version), HIBYTE(version), HIWORD(version));
    ok = CreatePipe(&r, &w, &sa, 0);
    result("pipe", ok, r != NULL, w != NULL);
    if (!ok) ExitProcess(1);
    result("types", GetFileType(r), GetFileType(w), 0);
    flags = 999;
    SetLastError(1234);
    ok = GetHandleInformation(w, &flags);
    result("flags", ok, flags, 0);
    io("wrong-read", w, 0, 4);
    io("wrong-write", r, 1, 4);
    io("zero-write", w, 1, 0);
    io("write", w, 1, 4);
    io("zero-read", r, 0, 0);
    io("partial", r, 0, 2);
    self = GetCurrentProcess();
    SetLastError(1234);
    ok = DuplicateHandle(self, w, self, &dup, 0, FALSE, DUPLICATE_SAME_ACCESS);
    result("duplicate", ok, 0, 0);
    CloseHandle(w);
    if (ok) {
        io("dup-write", dup, 1, 2);
        CloseHandle(dup);
    }
    io("drain", r, 0, 8);
    io("eof", r, 0, 1);
    CloseHandle(r);
    CreatePipe(&r, &w, NULL, 64);
    CloseHandle(r);
    io("broken", w, 1, 1);
    CloseHandle(w);
    CreatePipe(&r, &w, &sa, 0);
    si.cb = sizeof(si);
    si.dwFlags = STARTF_USESTDHANDLES;
    si.hStdOutput = si.hStdError = w;
    si.hStdInput = r;
    SetLastError(1234);
    ok = CreateProcessA(NULL, cmd, NULL, NULL, TRUE, 0, NULL, NULL, &si, &pi);
    result("child", ok, 0, 0);
    CloseHandle(w);
    if (ok) {
        io("from-child", r, 0, 8);
        WaitForSingleObject(pi.hProcess, 5000);
        GetExitCodeProcess(pi.hProcess, &n);
        SetLastError(1234);
        result("child-exit", n, 0, 0);
        io("child-eof", r, 0, 8);
        CloseHandle(pi.hThread);
        CloseHandle(pi.hProcess);
    }
    CloseHandle(r);
    implicit_parent(FALSE);
    implicit_parent(TRUE);
    cross_process();
    split(0, 0, 0, 0);
    split(0, 1, 0, 0);
    split(1, 0, 0, 0);
    split(1, 1, 0, 0);
    split(0, 0, 1, 0);
    split(0, 1, 1, 0);
    split(1, 0, 1, 0);
    split(1, 1, 1, 0);
    split(1, 0, 0, 1);
    split(0, 1, 0, 1);
    inherit(0, -1, 0, 1);
    inherit(0, -1, 1, 0);
    inherit(1, -1, 1, 0);
    inherit(1, 0, 1, 0);
    inherit(0, 1, 1, 0);
    inherit(0, -1, 1, 1);
    inherit(1, -1, 0, 1);
    inherit(1, -1, 1, 1);
    crt_parent();
    extras();
    capacity(0, FALSE);
    capacity(64, FALSE);
    capacity(8192, FALSE);
    capacity(64, TRUE);
    duplicate_read();
    invalid_handles();
    io_errors();
    duplicate_errors();
    for (n = 0; n < 12; ++n) io_kind(n / 4, (n / 2) % 2, n % 2);
    WriteFile(log_file, "done\r\n", 6, &n, NULL);
    CloseHandle(log_file);
    ExitProcess(0);
}
