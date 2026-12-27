/* SAPROBE.EXE: what Windows 98 SE's SETUPAPI.DLL gives for the functions
   that ADVPACK.DLL (Internet Explorer 5's, as IExpress packages carry it)
   looks up when an INF file asks for RequiredEngine=Setupapi, as the
   DirectX Media 6.0 runtime patch on F1 World Grand Prix's CD does (#2830):
   SetupOpenInfFileA, SetupOpenAppendInfFileA, SetupCloseInfFile, the line
   and field readers, SetupSetDirectoryIdA, the file queue and its default
   callback, and SetupInstallFromInfSectionA. The probe writes its own INF
   files and source file, makes each call, and logs what it returned, the
   last error, what it wrote, and each notification the queue's callback
   got. Writes C:\SAPROBE\SAPROBE.TXT. Built without the C runtime
   (build.cmd). */
#include <windows.h>
#include <setupapi.h>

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

static void write_file(const char *path, const char *text)
{
    DWORD w;
    HANDLE h = CreateFileA(path, GENERIC_WRITE, 0, 0, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, 0);
    WriteFile(h, text, lstrlenA(text), &w, 0);
    CloseHandle(h);
}

static void write_bytes(const char *path, const char *data, DWORD n)
{
    DWORD w;
    HANDLE h = CreateFileA(path, GENERIC_WRITE, 0, 0, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, 0);
    WriteFile(h, data, n, &w, 0);
    CloseHandle(h);
}

static void zero(void *p, int n)
{
    char *c = p;
    while (n--)
        *c++ = 0;
}

static const char test_inf[] =
    "[Version]\r\n"
    "Signature=\"$Chicago$\"\r\n"
    "AdvancedINF=2.5\r\n"
    "\r\n"
    "[Strings]\r\n"
    "NAME=\"Probe\"\r\n"
    "LIST=\"a, b\"\r\n"
    "\r\n"
    "[First]\r\n"
    "key1 = one, \"two, three\" , %NAME%, %11%\\x.dll, %49000%\\y, %LIST%\r\n"
    "; a comment\r\n"
    "nokey, field2 ; a comment after\r\n"
    "key2=\r\n"
    "\"quoted key\" = value\r\n"
    "  spaced   =   a  b  ,  c  \r\n"
    "Key1 = second\r\n"
    "percent = 100%%, %unknown%, %1%\r\n"
    "\r\n"
    "[Empty]\r\n"
    "\r\n"
    "[Install]\r\n"
    "CopyFiles=Files.Copy\r\n"
    "AddReg=Reg.Add\r\n"
    "DelReg=Reg.Del\r\n"
    "UpdateInis=Ini.Up\r\n"
    "\r\n"
    "[Commands]\r\n"
    "CustomDestination=Custom\r\n"
    "RunPostSetupCommands=Post\r\n"
    "\r\n"
    "[Custom]\r\n"
    "49000=SourceDir\r\n"
    "\r\n"
    "[Post]\r\n"
    "%49000%\\nothing.exe\r\n"
    "\r\n"
    "[DestinationDirs]\r\n"
    "Files.Copy=49000\r\n"
    "Sub.Copy=49000\r\n"
    "\r\n"
    "[SourceDisksNames]\r\n"
    "1=%NAME%,,0\r\n"
    "2=\"Sub\",,0,\\sub\r\n"
    "\r\n"
    "[SourceDisksFiles]\r\n"
    "SRC.TXT=1\r\n"
    "SUBF.TXT=2,inner\r\n"
    "\r\n"
    "[SubInstall]\r\n"
    "CopyFiles=Sub.Copy\r\n"
    "\r\n"
    "[Sub.Copy]\r\n"
    "SUB.TXT,SUBF.TXT,,0\r\n"
    "\r\n"
    "[Files.Copy]\r\n"
    "INST.TXT,SRC.TXT,,0\r\n"
    "\r\n"
    "[Reg.Add]\r\n"
    "HKLM,Software\\SAProbe,Value,,\"%NAME% value\"\r\n"
    "HKLM,Software\\SAProbe,Num,0x10001,5\r\n"
    "HKLM,Software\\SAProbe,Gone,,\"x\"\r\n"
    "\r\n"
    "[Reg.Del]\r\n"
    "HKLM,Software\\SAProbe,Gone\r\n"
    "\r\n"
    "[Ini.Up]\r\n"
    "C:\\SAPROBE\\PROBE.INI,Sect,,\"Key=Val\"\r\n";

static const char more_inf[] =
    "[Version]\r\n"
    "Signature=\"$Chicago$\"\r\n"
    "\r\n"
    "[Strings]\r\n"
    "NAME=\"More\"\r\n"
    "\r\n"
    "[Extra]\r\n"
    "x = %NAME%\r\n"
    "\r\n"
    "[First]\r\n"
    "fromappend = yes\r\n"
    "\r\n"
    "[Appended]\r\n"
    "CopyFiles=App.Copy\r\n"
    "\r\n"
    "[App.Copy]\r\n"
    "APP.TXT,SRC.TXT,,0\r\n"
    "\r\n"
    "[DestinationDirs]\r\n"
    "App.Copy=49000\r\n";

/* ZIP.TX_: "HELLO\r\n" in the SZDD format of COMPRESS.EXE, as seven
   literal bytes. */
static const char szdd[] = {
    'S', 'Z', 'D', 'D', (char)0x88, (char)0xF0, 0x27, 0x33, 'A', 'T', 7, 0, 0, 0,
    0x7F, 'H', 'E', 'L', 'L', 'O', '\r', '\n'};

static char buf[1024];

/* The fields of the line at `ctx`: each SetupGetStringFieldA from 0 up
   to the first that fails, and the line's text. */
static void fields(INFCONTEXT *ctx)
{
    DWORD i, need;
    BOOL ok;
    put("  fields %lu:", SetupGetFieldCount(ctx));
    for (i = 0; i < 9; i++) {
        need = 0;
        ok = SetupGetStringFieldA(ctx, i, buf, sizeof buf, &need);
        if (!ok) {
            put(" [%lu] fails, error %08lX", i, GetLastError());
            break;
        }
        put(" [%lu] \"%s\" (%lu)", i, buf, need);
    }
    put("\r\n");
    need = 0;
    ok = SetupGetLineTextA(ctx, 0, 0, 0, buf, sizeof buf, &need);
    put("  text %d \"%s\" (%lu)\r\n", ok, ok ? buf : "", need);
}

static void section(HINF inf, const char *name)
{
    INFCONTEXT ctx;
    BOOL ok;
    SetLastError(0);
    ok = SetupFindFirstLineA(inf, name, 0, &ctx);
    put("SetupFindFirstLineA(%s, NULL) = %d, error %08lX\r\n", name, ok, ok ? 0 : GetLastError());
    while (ok) {
        put(" line %lu\r\n", ctx.Line);
        fields(&ctx);
        SetLastError(0);
        ok = SetupFindNextLine(&ctx, &ctx);
        if (!ok)
            put(" SetupFindNextLine = 0, error %08lX\r\n", GetLastError());
    }
}

static void find(HINF inf, const char *sect, const char *key)
{
    INFCONTEXT ctx;
    BOOL ok;
    SetLastError(0);
    ok = SetupFindFirstLineA(inf, sect, key, &ctx);
    put("SetupFindFirstLineA(%s, %s) = %d, error %08lX", sect, key ? key : "NULL", ok,
        ok ? 0 : GetLastError());
    if (ok) {
        put(", line %lu\r\n", ctx.Line);
        fields(&ctx);
        SetLastError(0);
        ok = SetupFindNextMatchLineA(&ctx, key, &ctx);
        put("  SetupFindNextMatchLineA = %d, error %08lX\r\n", ok, ok ? 0 : GetLastError());
        if (ok)
            fields(&ctx);
    } else {
        put("\r\n");
    }
}

static const char *code_name(UINT n)
{
    switch (n) {
    case SPFILENOTIFY_STARTQUEUE: return "STARTQUEUE";
    case SPFILENOTIFY_ENDQUEUE: return "ENDQUEUE";
    case SPFILENOTIFY_STARTSUBQUEUE: return "STARTSUBQUEUE";
    case SPFILENOTIFY_ENDSUBQUEUE: return "ENDSUBQUEUE";
    case SPFILENOTIFY_STARTDELETE: return "STARTDELETE";
    case SPFILENOTIFY_ENDDELETE: return "ENDDELETE";
    case SPFILENOTIFY_DELETEERROR: return "DELETEERROR";
    case SPFILENOTIFY_STARTRENAME: return "STARTRENAME";
    case SPFILENOTIFY_ENDRENAME: return "ENDRENAME";
    case SPFILENOTIFY_RENAMEERROR: return "RENAMEERROR";
    case SPFILENOTIFY_STARTCOPY: return "STARTCOPY";
    case SPFILENOTIFY_ENDCOPY: return "ENDCOPY";
    case SPFILENOTIFY_COPYERROR: return "COPYERROR";
    case SPFILENOTIFY_NEEDMEDIA: return "NEEDMEDIA";
    case SPFILENOTIFY_QUEUESCAN: return "QUEUESCAN";
    default: return "?";
    }
}

static void *default_context;

/* The queue's callback: logs each notification and what the default
   callback answers it. */
static UINT CALLBACK callback(void *context, UINT n, UINT_PTR p1, UINT_PTR p2)
{
    UINT r;
    put("  notify %s (%X) context %s", code_name(n), n,
        context == default_context ? "same" : "other");
    switch (n) {
    case SPFILENOTIFY_STARTQUEUE:
    case SPFILENOTIFY_ENDQUEUE:
        put(" p1 %lX p2 %lX", (DWORD)p1, (DWORD)p2);
        break;
    case SPFILENOTIFY_STARTSUBQUEUE:
    case SPFILENOTIFY_ENDSUBQUEUE:
        put(" p1 %lX p2 %lX", (DWORD)p1, (DWORD)p2);
        break;
    case SPFILENOTIFY_STARTCOPY:
    case SPFILENOTIFY_ENDCOPY:
    case SPFILENOTIFY_COPYERROR:
    case SPFILENOTIFY_STARTDELETE:
    case SPFILENOTIFY_ENDDELETE:
    case SPFILENOTIFY_DELETEERROR:
    case SPFILENOTIFY_STARTRENAME:
    case SPFILENOTIFY_ENDRENAME:
    case SPFILENOTIFY_RENAMEERROR: {
        FILEPATHS_A *f = (FILEPATHS_A *)p1;
        put(" target \"%s\" source \"%s\" error %lu p2 %s",
            f->Target ? f->Target : "(null)", f->Source ? f->Source : "(null)", f->Win32Error,
            p2 ? "set" : "0");
        break;
    }
    case SPFILENOTIFY_NEEDMEDIA: {
        SOURCE_MEDIA_A *m = (SOURCE_MEDIA_A *)p1;
        put(" path \"%s\" file \"%s\" desc \"%s\"", m->SourcePath ? m->SourcePath : "(null)",
            m->SourceFile ? m->SourceFile : "(null)",
            m->Description ? m->Description : "(null)");
        break;
    }
    default:
        put(" p1 %lX p2 %lX", (DWORD)p1, (DWORD)p2);
    }
    /* The default callback asks the user about an error or a missing
       disk, even without a progress window: those are skipped here. */
    if (n == SPFILENOTIFY_NEEDMEDIA) {
        SOURCE_MEDIA_A *m = (SOURCE_MEDIA_A *)p1;
        char path[MAX_PATH];
        wsprintfA(path, "%s\\%s", m->SourcePath, m->SourceFile);
        /* The "Skip" disk is skipped; for another whose file isn't
           there, go on once, so the copy's error shows the path SETUPAPI
           tries, and skip if it asks again. */
        if (GetFileAttributesA(path) == 0xFFFFFFFF) {
            static char asked[MAX_PATH];
            if (lstrcmpA(m->Description, "Skip") && lstrcmpA(asked, path)) {
                lstrcpyA(asked, path);
                put(" -> go on\r\n");
                return FILEOP_DOIT;
            }
            put(" -> skip\r\n");
            return FILEOP_SKIP;
        }
    }
    if (n == SPFILENOTIFY_COPYERROR ||
        n == SPFILENOTIFY_DELETEERROR || n == SPFILENOTIFY_RENAMEERROR) {
        put(" -> skip\r\n");
        return FILEOP_SKIP;
    }
    r = SetupDefaultQueueCallbackA(context, n, p1, p2);
    put(" -> default %X\r\n", r);
    return r;
}

static void file_state(const char *path)
{
    put("  %s: attributes %08lX\r\n", path, GetFileAttributesA(path));
}

/* A file's attributes and size, and whether it starts with "HELLO". */
static void file_size(const char *path)
{
    DWORD size = 0xFFFFFFFF, got = 0;
    char head[5];
    HANDLE h = CreateFileA(path, GENERIC_READ, FILE_SHARE_READ, 0, OPEN_EXISTING, 0, 0);
    if (h != INVALID_HANDLE_VALUE) {
        size = GetFileSize(h, 0);
        ReadFile(h, head, 5, &got, 0);
        CloseHandle(h);
    }
    put("  %s: attributes %08lX size %ld hello %d\r\n", path, GetFileAttributesA(path),
        (long)size, got == 5 && head[0] == 'H' && head[4] == 'O');
}

static void reg_value(const char *name)
{
    HKEY k;
    DWORD type = 0, size = sizeof buf;
    LONG r = RegOpenKeyExA(HKEY_LOCAL_MACHINE, "Software\\SAProbe", 0, KEY_READ, &k);
    if (r) {
        put("  HKLM\\Software\\SAProbe: %ld\r\n", r);
        return;
    }
    zero(buf, sizeof buf);
    r = RegQueryValueExA(k, name, 0, &type, (BYTE *)buf, &size);
    if (r)
        put("  %s: %ld\r\n", name, r);
    else if (type == REG_SZ)
        put("  %s: type %lu size %lu \"%s\"\r\n", name, type, size, buf);
    else
        put("  %s: type %lu size %lu %08lX\r\n", name, type, size, *(DWORD *)buf);
    RegCloseKey(k);
}

void start(void)
{
    HINF inf, bad;
    UINT err;
    BOOL ok;
    DWORD need;
    INFCONTEXT ctx;
    HSPFILEQ q;
    void *dc;

    CreateDirectoryA("C:\\SAPROBE", 0);
    CreateDirectoryA("C:\\SAPROBE\\DEST", 0);
    log = CreateFileA("C:\\SAPROBE\\SAPROBE.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0,
                      CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, 0);
    write_file("C:\\SAPROBE\\TEST.INF", test_inf);
    write_file("C:\\SAPROBE\\MORE.INF", more_inf);
    write_file("C:\\SAPROBE\\SRC.TXT", "source file\r\n");
    CreateDirectoryA("C:\\SAPROBE\\SUB", 0);
    CreateDirectoryA("C:\\SAPROBE\\SUB\\INNER", 0);
    write_file("C:\\SAPROBE\\SUB\\INNER\\SUBF.TXT", "sub file\r\n");
    write_bytes("C:\\SAPROBE\\ZIP.TX_", szdd, sizeof szdd);

    /* 1: opening. */
    err = 77;
    SetLastError(0);
    bad = SetupOpenInfFileA("C:\\SAPROBE\\NOPE.INF", 0, INF_STYLE_WIN4, &err);
    put("SetupOpenInfFileA(missing) = %s, error %08lX, line %u\r\n",
        bad == INVALID_HANDLE_VALUE ? "INVALID" : "handle", GetLastError(), err);
    SetLastError(0);
    bad = SetupOpenInfFileA("TEST.INF", 0, INF_STYLE_WIN4, &err);
    put("SetupOpenInfFileA(TEST.INF, relative) = %s, error %08lX\r\n",
        bad == INVALID_HANDLE_VALUE ? "INVALID" : "handle", GetLastError());
    if (bad != INVALID_HANDLE_VALUE)
        SetupCloseInfFile(bad);
    err = 77;
    SetLastError(0);
    inf = SetupOpenInfFileA("C:\\SAPROBE\\TEST.INF", 0, INF_STYLE_WIN4, &err);
    put("SetupOpenInfFileA(TEST.INF) = %s, error %08lX, line %u\r\n",
        inf == INVALID_HANDLE_VALUE ? "INVALID" : "handle", GetLastError(), err);
    if (inf == INVALID_HANDLE_VALUE)
        goto end;

    /* 2: lines and fields. */
    section(inf, "First");
    section(inf, "Empty");
    section(inf, "Missing");
    find(inf, "First", "KEY1");
    find(inf, "First", "spaced");
    find(inf, "First", "quoted key");
    find(inf, "First", "nothere");
    find(inf, "Missing", "key1");
    SetLastError(0);
    ok = SetupGetLineByIndexA(inf, "First", 2, &ctx);
    put("SetupGetLineByIndexA(First, 2) = %d, error %08lX\r\n", ok, ok ? 0 : GetLastError());
    if (ok)
        fields(&ctx);
    SetLastError(0);
    ok = SetupGetLineByIndexA(inf, "First", 99, &ctx);
    put("SetupGetLineByIndexA(First, 99) = %d, error %08lX\r\n", ok, ok ? 0 : GetLastError());
    SetLastError(0);
    ok = SetupGetLineByIndexA(inf, "Missing", 0, &ctx);
    put("SetupGetLineByIndexA(Missing, 0) = %d, error %08lX\r\n", ok, ok ? 0 : GetLastError());

    /* SetupGetLineTextA by section and key, with small and no buffers. */
    need = 0;
    SetLastError(0);
    ok = SetupGetLineTextA(0, inf, "First", "key1", buf, sizeof buf, &need);
    put("SetupGetLineTextA(First, key1) = %d \"%s\" (%lu), error %08lX\r\n", ok, ok ? buf : "",
        need, ok ? 0 : GetLastError());
    need = 0;
    SetLastError(0);
    lstrcpyA(buf, "unchanged");
    ok = SetupGetLineTextA(0, inf, "First", "key1", buf, 3, &need);
    put("SetupGetLineTextA(size 3) = %d (%lu), error %08lX, buffer \"%s\"\r\n", ok, need,
        ok ? 0 : GetLastError(), buf);
    need = 0;
    SetLastError(0);
    ok = SetupGetLineTextA(0, inf, "First", "key1", 0, 0, &need);
    put("SetupGetLineTextA(NULL, 0) = %d (%lu), error %08lX\r\n", ok, need,
        ok ? 0 : GetLastError());
    need = 0;
    SetLastError(0);
    ok = SetupGetLineTextA(0, inf, "First", "nothere", buf, sizeof buf, &need);
    put("SetupGetLineTextA(First, nothere) = %d (%lu), error %08lX\r\n", ok, need,
        ok ? 0 : GetLastError());
    if (SetupFindFirstLineA(inf, "First", "key1", &ctx)) {
        need = 0;
        SetLastError(0);
        lstrcpyA(buf, "unchanged");
        ok = SetupGetStringFieldA(&ctx, 1, buf, 2, &need);
        put("SetupGetStringFieldA(1, size 2) = %d (%lu), error %08lX, buffer \"%s\"\r\n", ok,
            need, ok ? 0 : GetLastError(), buf);
        need = 0;
        SetLastError(0);
        ok = SetupGetStringFieldA(&ctx, 1, 0, 0, &need);
        put("SetupGetStringFieldA(1, NULL) = %d (%lu), error %08lX\r\n", ok, need,
            ok ? 0 : GetLastError());
    }

    /* 3: a directory id of the probe's, then the fields that name it. */
    SetLastError(0);
    ok = SetupSetDirectoryIdA(inf, 49000, "C:\\SAPROBE\\DEST");
    put("SetupSetDirectoryIdA(49000) = %d, error %08lX\r\n", ok, ok ? 0 : GetLastError());
    find(inf, "First", "key1");
    SetLastError(0);
    ok = SetupSetDirectoryIdA(inf, 5, "C:\\SAPROBE");
    put("SetupSetDirectoryIdA(5) = %d, error %08lX\r\n", ok, ok ? 0 : GetLastError());

    /* 4: appending. */
    SetLastError(0);
    ok = SetupOpenAppendInfFileA(0, inf, &err);
    put("SetupOpenAppendInfFileA(NULL) = %d, error %08lX\r\n", ok, ok ? 0 : GetLastError());
    SetLastError(0);
    ok = SetupOpenAppendInfFileA("C:\\SAPROBE\\NOPE.INF", inf, &err);
    put("SetupOpenAppendInfFileA(missing) = %d, error %08lX\r\n", ok, ok ? 0 : GetLastError());
    SetLastError(0);
    ok = SetupOpenAppendInfFileA("C:\\SAPROBE\\MORE.INF", inf, &err);
    put("SetupOpenAppendInfFileA(MORE.INF) = %d, error %08lX\r\n", ok, ok ? 0 : GetLastError());
    section(inf, "Extra");
    section(inf, "First");

    /* 5: a queue of the probe's own. */
    dc = SetupInitDefaultQueueCallbackEx(0, INVALID_HANDLE_VALUE, 0, 0, 0);
    default_context = dc;
    put("SetupInitDefaultQueueCallbackEx = %s\r\n", dc ? "context" : "NULL");
    q = SetupOpenFileQueue();
    put("SetupOpenFileQueue = %s\r\n", q == INVALID_HANDLE_VALUE ? "INVALID" : "queue");
    SetLastError(0);
    ok = SetupQueueCopyA(q, "C:\\SAPROBE", 0, "SRC.TXT", "Probe", 0, "C:\\SAPROBE\\DEST",
                         "COPY.TXT", 0);
    put("SetupQueueCopyA = %d, error %08lX\r\n", ok, ok ? 0 : GetLastError());
    SetLastError(0);
    ok = SetupQueueCopyA(q, "C:\\SAPROBE", 0, "NONE.TXT", "Probe", 0, "C:\\SAPROBE\\DEST", 0,
                         0);
    put("SetupQueueCopyA(missing source) = %d, error %08lX\r\n", ok, ok ? 0 : GetLastError());
    SetLastError(0);
    ok = SetupCommitFileQueueA(0, q, callback, dc);
    put("SetupCommitFileQueueA = %d, error %08lX\r\n", ok, ok ? 0 : GetLastError());
    file_state("C:\\SAPROBE\\DEST\\COPY.TXT");
    file_state("C:\\SAPROBE\\DEST\\NONE.TXT");
    SetLastError(0);
    ok = SetupCloseFileQueue(q);
    put("SetupCloseFileQueue = %d, error %08lX\r\n", ok, ok ? 0 : GetLastError());

    /* An empty queue. */
    q = SetupOpenFileQueue();
    SetLastError(0);
    ok = SetupCommitFileQueueA(0, q, callback, dc);
    put("SetupCommitFileQueueA(empty) = %d, error %08lX\r\n", ok, ok ? 0 : GetLastError());
    SetupCloseFileQueue(q);

    /* 6: installing sections: which flags this SETUPAPI takes, then each
       part of an install section, and the whole of it. */
    {
        UINT bit;
        for (bit = 1; bit <= 0x800; bit <<= 1) {
            SetLastError(0);
            ok = SetupInstallFromInfSectionA(0, inf, "Commands", bit, 0, "C:\\SAPROBE", 0,
                                             callback, dc, 0, 0);
            put("SetupInstallFromInfSectionA(Commands, %X) = %d, error %08lX\r\n", bit, ok,
                ok ? 0 : GetLastError());
        }
    }
    SetLastError(0);
    ok = SetupInstallFromInfSectionA(0, inf, "Install", SPINST_REGISTRY, 0, "C:\\SAPROBE", 0,
                                     callback, dc, 0, 0);
    put("SetupInstallFromInfSectionA(Install, REGISTRY) = %d, error %08lX\r\n", ok,
        ok ? 0 : GetLastError());
    reg_value("Value");
    reg_value("Num");
    reg_value("Gone");
    file_state("C:\\SAPROBE\\DEST\\INST.TXT");
    SetLastError(0);
    ok = SetupInstallFromInfSectionA(0, inf, "Install", SPINST_INIFILES, 0, "C:\\SAPROBE", 0,
                                     callback, dc, 0, 0);
    put("SetupInstallFromInfSectionA(Install, INIFILES) = %d, error %08lX\r\n", ok,
        ok ? 0 : GetLastError());
    need = GetPrivateProfileStringA("Sect", "Key", "none", buf, sizeof buf,
                                    "C:\\SAPROBE\\PROBE.INI");
    put("  PROBE.INI [Sect] Key = \"%s\"\r\n", buf);
    SetLastError(0);
    ok = SetupInstallFromInfSectionA(0, inf, "Install", SPINST_FILES, 0, "C:\\SAPROBE", 0,
                                     callback, dc, 0, 0);
    put("SetupInstallFromInfSectionA(Install, FILES) = %d, error %08lX\r\n", ok,
        ok ? 0 : GetLastError());
    file_state("C:\\SAPROBE\\DEST\\INST.TXT");
    DeleteFileA("C:\\SAPROBE\\DEST\\INST.TXT");
    SetLastError(0);
    ok = SetupInstallFromInfSectionA(0, inf, "Install", 0x1F, 0, "C:\\SAPROBE", 0, callback,
                                     dc, 0, 0);
    put("SetupInstallFromInfSectionA(Install, 1F) = %d, error %08lX\r\n", ok,
        ok ? 0 : GetLastError());
    file_state("C:\\SAPROBE\\DEST\\INST.TXT");
    SetLastError(0);
    ok = SetupInstallFromInfSectionA(0, inf, "Commands", 0x1F, 0, "C:\\SAPROBE", 0, callback,
                                     dc, 0, 0);
    put("SetupInstallFromInfSectionA(Commands, 1F) = %d, error %08lX\r\n", ok,
        ok ? 0 : GetLastError());
    SetLastError(0);
    ok = SetupInstallFromInfSectionA(0, inf, "Missing", 0x1F, 0, "C:\\SAPROBE", 0, callback,
                                     dc, 0, 0);
    put("SetupInstallFromInfSectionA(Missing, 1F) = %d, error %08lX\r\n", ok,
        ok ? 0 : GetLastError());
    SetLastError(0);
    ok = SetupInstallFromInfSectionA(0, inf, "Missing", SPINST_REGISTRY, 0, "C:\\SAPROBE", 0,
                                     0, 0, 0, 0);
    put("SetupInstallFromInfSectionA(Missing, REGISTRY) = %d, error %08lX\r\n", ok,
        ok ? 0 : GetLastError());

    /* 7: a disk skipped at its first file, a source compressed under
       its _ name, an install section from an appended INF, and a disk
       and file in subfolders. (SetupSetDirectoryIdA(inf, 0, NULL), which
       the SDK says clears the INF's folder ids, didn't return on Windows
       98 SE: the probe leaves it out.) */
    q = SetupOpenFileQueue();
    SetupQueueCopyA(q, "C:\\SAPROBE", 0, "NONE.TXT", "Skip", 0, "C:\\SAPROBE\\DEST",
                    "SKIP1.TXT", 0);
    SetupQueueCopyA(q, "C:\\SAPROBE", 0, "SRC.TXT", "Skip", 0, "C:\\SAPROBE\\DEST",
                    "SKIP2.TXT", 0);
    SetupQueueCopyA(q, "C:\\SAPROBE", 0, "SRC.TXT", "Zip", 0, "C:\\SAPROBE\\DEST",
                    "ZIP1.TXT", 0);
    SetupQueueCopyA(q, "C:\\SAPROBE", 0, "ZIP.TXT", "Zip", 0, "C:\\SAPROBE\\DEST",
                    "ZIP2.TXT", 0);
    SetLastError(0);
    ok = SetupCommitFileQueueA(0, q, callback, dc);
    put("SetupCommitFileQueueA(skip, zip) = %d, error %08lX\r\n", ok, ok ? 0 : GetLastError());
    file_state("C:\\SAPROBE\\DEST\\SKIP1.TXT");
    file_state("C:\\SAPROBE\\DEST\\SKIP2.TXT");
    file_state("C:\\SAPROBE\\DEST\\ZIP1.TXT");
    file_size("C:\\SAPROBE\\DEST\\ZIP2.TXT");
    SetupCloseFileQueue(q);
    SetLastError(0);
    ok = SetupInstallFromInfSectionA(0, inf, "Appended", SPINST_FILES, 0, "C:\\SAPROBE", 0,
                                     callback, dc, 0, 0);
    put("SetupInstallFromInfSectionA(Appended, FILES) = %d, error %08lX\r\n", ok,
        ok ? 0 : GetLastError());
    file_state("C:\\SAPROBE\\DEST\\APP.TXT");
    SetLastError(0);
    ok = SetupInstallFromInfSectionA(0, inf, "SubInstall", SPINST_FILES, 0, "C:\\SAPROBE", 0,
                                     callback, dc, 0, 0);
    put("SetupInstallFromInfSectionA(SubInstall, FILES) = %d, error %08lX\r\n", ok,
        ok ? 0 : GetLastError());
    file_state("C:\\SAPROBE\\DEST\\SUB.TXT");

    SetupTermDefaultQueueCallback(dc);
    SetupCloseInfFile(inf);
    put("closed\r\n");
end:
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
