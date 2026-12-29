/* PRB.EXE: MFC42's runtime classes of the controls and GDI objects, and
   the virtual methods that CCmdTarget and CWnd have for OLE. Writes
   C:\PRB.TXT. */
#include <windows.h>

static HMODULE mfc;
static HANDLE log_file;
static DWORD app[256], methods[64];

static void line(char *format, ...)
{
    char out[1100];
    DWORD n;
    va_list args;
    va_start(args, format);
    wvsprintfA(out, format, args);
    va_end(args);
    lstrcatA(out, "\r\n");
    WriteFile(log_file, out, lstrlenA(out), &n, NULL);
    FlushFileBuffers(log_file);
}

static DWORD fn(WORD ord)
{
    return (DWORD)GetProcAddress(mfc, (LPCSTR)(DWORD)ord);
}

/* Calls target with ECX and argc words, and checks that it removed them. */
static DWORD invoke(DWORD target, void *self, int argc, DWORD *argv)
{
    DWORD before, after, result;
    if (!target) {
        line("missing function");
        return 0;
    }
    __asm {
        push esi
        push edi
        mov before, esp
        mov edx, argc
        mov esi, argv
    next:
        test edx, edx
        jz go
        dec edx
        push dword ptr [esi + edx * 4]
        jmp next
    go:
        mov ecx, self
        call target
        mov result, eax
        mov after, esp
        mov esp, before
        pop edi
        pop esi
    }
    if (before != after)
        line("  stack off by %d", after - before);
    return result;
}

static DWORD call(WORD ord, void *self, int argc, DWORD a, DWORD b, DWORD c, DWORD d)
{
    DWORD argv[4];
    argv[0] = a;
    argv[1] = b;
    argv[2] = c;
    argv[3] = d;
    return invoke(fn(ord), self, argc, argv);
}
#define P(x) ((DWORD)(x))
#define call0(o, s) call(o, s, 0, 0, 0, 0, 0)
#define call1(o, s, a) call(o, s, 1, P(a), 0, 0, 0)
#define call2(o, s, a, b) call(o, s, 2, P(a), P(b), 0, 0)
#define call3(o, s, a, b, c) call(o, s, 3, P(a), P(b), P(c), 0)

/* ---- runtime classes ---- */

static DWORD *class_of(DWORD accessor)
{
    return (DWORD *)invoke(accessor, 0, 0, 0);
}

/* A class accessor's descriptor, whether it is the exported one, and the
   names of the classes it derives from. */
static void classes(void)
{
    static WORD ords[][2] = {
        {3571, 1792}, {3573, 1794}, {3574, 1795}, {3577, 1797}, {3582, 1802}, {3597, 1816},
        {3610, 1829}, {3616, 1835}, {3619, 1838}, {3626, 1843}, {3639, 1847}, {3640, 1848},
        {3663, 1871}, {3692, 1900}, {3708, 1916}, {3711, 1919}, {3719, 1927}, {3721, 1929},
        {3738, 1946}, {3742, 1949}};
    int i, n;
    line("GetRuntimeClass");
    for (i = 0; i < 20; i++) {
        DWORD *c;
        char out[600];
        if (!fn(ords[i][0])) {
            line(" %d missing", ords[i][0]);
            continue;
        }
        c = class_of(fn(ords[i][0]));
        wsprintfA(out, " %d [%s] is %d=%d size=%u schema=%x factory=%d linked=%d bases", ords[i][0],
                  c[0], ords[i][1], P(c) == fn(ords[i][1]), c[1], c[2], !!c[3], !!c[5]);
        for (n = 0; c[4] && n < 8; n++) {
            c = class_of(c[4]);
            if (!c)
                break;
            wsprintfA(out + lstrlenA(out), " %s", c[0]);
        }
        line("%s", out);
    }
}

/* What the factories make. */
static void factories(void)
{
    static WORD ords[] = {1792, 1794, 1795, 1802, 1816, 1829, 1838, 1843, 1847, 1848, 1900, 1916,
                          1919, 1927, 1929};
    int i;
    line("factories");
    for (i = 0; i < 15; i++) {
        DWORD *c = (DWORD *)fn(ords[i]), *made;
        if (!c || !c[3])
            continue;
        made = ((DWORD *(__stdcall *)(void))c[3])();
        line(" %s: made=%d of its class=%d", c[0], !!made, class_of(*(DWORD *)made[0]) == c);
    }
}

/* ---- a call that can fault ---- */

static DWORD back_eip, back_esp, back_ebp;

static DWORD at;
static LONG WINAPI fault(EXCEPTION_POINTERS *ep)
{
    at = ep->ExceptionRecord->ExceptionInformation[1];
    ep->ContextRecord->Eip = back_eip;
    ep->ContextRecord->Esp = back_esp;
    ep->ContextRecord->Ebp = back_ebp;
    return EXCEPTION_CONTINUE_EXECUTION;
}

/* Whether the call returned, and its result. */
static BOOL guarded(DWORD target, void *self, int argc, DWORD *argv, DWORD *result)
{
    BOOL ok = FALSE;
    __asm {
        mov back_esp, esp
        mov back_ebp, ebp
        mov back_eip, offset faulted
    }
    *result = invoke(target, self, argc, argv);
    ok = TRUE;
    __asm {
    faulted:
    }
    return ok;
}

/* ---- CCmdTarget's virtual methods ---- */

static WORD slots[] = {2976, 2982, 2985, 3079, 3081, 3136, 3147, 3259, 3262, 3825, 3830,
                       3831, 4080, 4353, 4465, 4622, 4627, 6052, 6055, 4274, 4275, 4234};

static void where(char *name, DWORD *object)
{
    int i, s;
    char out[600];
    wsprintfA(out, " %s:", name);
    for (i = 0; i < 22; i++)
        for (s = 0; s < 60; s++)
            if (fn(slots[i]) && ((DWORD *)object[0])[s] == fn(slots[i]))
                wsprintfA(out + lstrlenA(out), " %d@%d", slots[i], s);
    line("%s", out);
}

/* A new object's fields from 4 to 28, in memory that held 12345678h. */
static void unset(DWORD *object, int n)
{
    int i;
    for (i = 0; i < n; i++)
        object[i] = 0x12345678;
}
static void fields(char *name, DWORD *object)
{
    char out[200];
    int i;
    wsprintfA(out, " %s's fields:", name);
    for (i = 1; i < 8; i++) {
        if (object[i] == 0x12345678)
            lstrcatA(out, " kept");
        else if (object[i] == call0(1168, 0))
            lstrcatA(out, " state");
        else
            wsprintfA(out + lstrlenA(out), object[i] < 0x10000 ? " %x" : " ptr", object[i]);
    }
    line("%s", out);
}

/* The words of a map: each as a small number, -1, or a pointer. */
static void words(char *what, DWORD *p, int n)
{
    char out[300];
    int i;
    wsprintfA(out, "  %s", what);
    for (i = 0; i < n; i++)
        wsprintfA(out + lstrlenA(out), p[i] + 1 <= 0x10000 ? " %d" : " ptr", p[i]);
    line("%s", out);
}

static void maps(void *self)
{
    static WORD ords[] = {2976, 3081, 2985, 3262, 3136};
    static char *names[] = {"command", "dispatch", "connection", "interface", "event sink"};
    static int size[] = {2, 4, 2, 2, 3};
    int i, k, depth;
    line("maps: the base, the entries and the rest; then the first entries");
    for (i = 0; i < 5; i++) {
        DWORD *map = (DWORD *)call0(ords[i], self);
        line(" %s: map=%d again the same=%d", names[i], !!map, P(map) == call0(ords[i], self));
        for (depth = 0; map && depth < 4; depth++) {
            words("map", map, size[i]);
            for (k = 2; k < size[i]; k++)
                if (map[k])
                    words("at it", (DWORD *)map[k], 1);
            if (map[1] >= 0x10000)
                words("entries", (DWORD *)map[1], i == 4 ? 10 : 8);
            if (i == 3 && map[1] >= 0x10000) {
                DWORD *entry = (DWORD *)map[1];
                while (entry[0]) {
                    DWORD *id = (DWORD *)entry[0];
                    line("  interface %x-%x-%x-%x at %x", id[0], id[1], id[2], id[3], entry[1]);
                    entry += 2;
                }
            }
            map = map[0] >= 0x10000 ? (DWORD *)invoke(map[0], self, 0, 0) : 0;
        }
    }
}

static int finals;
static DWORD __fastcall deleted(DWORD *self, DWORD edx, DWORD flags)
{
    finals++;
    line("  destructor called, flags=%u", flags);
    return P(self);
}
static DWORD __fastcall post_destroy(void *self)
{
    line("  PostNcDestroy called");
    return 0;
}
static DWORD __fastcall destroy(void *self)
{
    line("  DestroyWindow called");
    return 1;
}

static DWORD __stdcall no_thread(void *param)
{
    return 0;
}
/* CWnd and CWinThread objects that MFC makes itself. */
static void own_objects(void)
{
    static WORD orders[] = {6377, 6378, 6379, 6380};
    DWORD argv[6];
    char name[20];
    int i;
    fields("CWnd::FromHandle", (DWORD *)call1(2864, 0, GetDesktopWindow()));
    for (i = 0; i < 4; i++) {
        wsprintfA(name, "%d", orders[i]);
        fields(name, (DWORD *)fn(orders[i]));
    }
    for (i = 0; i < 6; i++)
        argv[i] = 0;
    argv[0] = P(no_thread);
    argv[4] = CREATE_SUSPENDED;
    fields("AfxBeginThread", (DWORD *)invoke(fn(1105), 0, 6, argv));
}

static void targets(void)
{
    static DWORD object[64], table[64];
    DWORD id[4], out, i, self[64];
    void *wnd;
    line("CCmdTarget's methods");
    unset(object, 16);
    call0(290, object);
    where("CCmdTarget", object);
    maps(object);
    fields("CCmdTarget", object);
    line(" IsInvokeAllowed(1)=%u (0)=%u (-4)=%u", call1(4080, object, 1), call1(4080, object, 0),
         call1(4080, object, -4));
    for (i = 0; i < 4; i++)
        id[i] = 0x11111111;
    out = call1(3079, object, id);
    line(" GetDispatchIID=%u id=%x", out, id[0]);
    line(" GetTypeInfoCount=%u", call0(3825, object));
    line(" GetTypeLibCache=%x", call0(3831, object));
    id[0] = 0x11111111;
    out = call2(3830, object, 0x409, id);
    line(" GetTypeLib=%x library=%x", out, id[0]);
    line(" OnCreateAggregates=%u", call0(4465, object));
    line(" GetInterfaceHook=%x", call1(3259, object, id));
    id[0] = 0;
    line(" GetExtraConnectionPoints=%x", call1(3147, object, id));
    line(" GetConnectionHook=%x", call1(2982, object, id));
    for (i = 0; i < 64; i++)
        table[i] = ((DWORD *)object[0])[i < 22 ? i : 0];
    table[1] = P(deleted);
    object[0] = P(table);
    line(" OnFinalRelease");
    call0(4622, object);

    line("CWnd's methods");
    wnd = self;
    unset(self, 16);
    call0(567, wnd);
    fields("CWnd", self);
    where("CWnd", wnd);
    /* The ambient properties of an ActiveX control's container, with no
       site, and twice with one that is all zeros. */
    SetUnhandledExceptionFilter(fault);
    for (i = 0; i < 20; i++) {
        static DWORD zeros[128];
        int property = i < 16 ? -701 - (int)i : (int)i % 2;
        DWORD argv[3];
        id[0] = id[1] = id[2] = id[3] = 0x11111111;
        argv[0] = i < 18 ? 0 : P(zeros);
        argv[1] = property;
        argv[2] = P(id);
        if (guarded(fn(4353), wnd, 3, argv, &out))
            line(" OnAmbientProperty(%d)=%u type=%x value=%x", property, out, id[0], id[2]);
        else
            line(" OnAmbientProperty(%d)%s reads %s%x", property, i < 18 ? "" : " with zeros",
                 at - P(zeros) < sizeof zeros ? "zeros+" : "", at - P(zeros) < sizeof zeros ? at - P(zeros) : at);
    }
    line(" SetOccDialogInfo=%u", call1(6055, wnd, id));
    for (i = 0; i < 64; i++)
        table[i] = ((DWORD *)self[0])[i];
    for (i = 0; i < 64; i++) {
        if (fn(5241) && table[i] == fn(5241)) {
            line(" PostNcDestroy at %u", i);
            table[i] = P(post_destroy);
        }
        if (fn(2446) && table[i] == fn(2446)) {
            line(" DestroyWindow at %u", i);
            table[i] = P(destroy);
        }
    }
    self[0] = P(table);
    line(" OnFinalRelease without a window");
    call0(4627, wnd);
    self[8] = 0x1234;
    line(" OnFinalRelease with a window");
    call0(4627, wnd);
    self[8] = 0;

    line("CDialog's methods");
    unset(self, 24);
    call2(324, self, 101, 0);
    fields("CDialog", self);
    where("CDialog", self);
    for (i = 0; i < 60; i++)
        if (fn(2446) && ((DWORD *)self[0])[i] == fn(2446))
            line(" DestroyWindow at %u", i);
    words("fields from 64", self + 16, 8);
    out = call1(6052, self, 0x12345678);
    line(" SetOccDialogInfo=%u", out);
    for (i = 16; i < 24; i++)
        if (self[i] == 0x12345678)
            line(" kept at %u", i * 4);
    where("CWinApp", app);
    own_objects();
}

/* ReportError (5651) with a class's own GetErrorMessage and DoMessageBox. */
static DWORD __fastcall own_message(void *self, DWORD edx, char *text, DWORD size, DWORD *help)
{
    line("  GetErrorMessage sees last error %d", GetLastError());
    return 0;
}
static DWORD __stdcall own_box(char *text, DWORD type, DWORD help)
{
    line("  box, empty text=%d", !*text);
    return 1;
}
static void last_error(void)
{
    static DWORD error[8], table[8], ids[] = {0, 101, 0xF108};
    int i;
    line("CException::ReportError");
    call0(350, error);
    for (i = 0; i < 8; i++)
        table[i] = ((DWORD *)error[0])[i < 7 ? i : 0];
    table[5] = P(own_message);
    error[0] = P(table);
    for (i = 0; i < 3; i++) {
        SetLastError(4242);
        call2(5651, error, 0, ids[i]);
    }
}

static DWORD __fastcall instance(void *self)
{
    classes();
    factories();
    targets();
    last_error();
    line("done");
    ExitProcess(0);
    return FALSE;
}

static void version(void)
{
    HRSRC res = FindResourceA(mfc, MAKEINTRESOURCEA(1), (LPCSTR)RT_VERSION);
    DWORD size, i, *data;
    if (!res)
        return;
    size = SizeofResource(mfc, res);
    data = (DWORD *)LockResource(LoadResource(mfc, res));
    for (i = 0; i + sizeof(VS_FIXEDFILEINFO) / 4 <= size / 4; i++) {
        VS_FIXEDFILEINFO *v = (VS_FIXEDFILEINFO *)&data[i];
        if (v->dwSignature == VS_FFI_SIGNATURE) {
            line("version %u.%u.%u.%u", HIWORD(v->dwFileVersionMS), LOWORD(v->dwFileVersionMS),
                 HIWORD(v->dwFileVersionLS), LOWORD(v->dwFileVersionLS));
            return;
        }
    }
}

void start(void)
{
    DWORD i;
    int(WINAPI * main_fn)(HMODULE, HMODULE, char *, int);
    log_file = CreateFileA("C:\\PRB.TXT", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    mfc = LoadLibraryA("MFC42.DLL");
    if (!mfc)
        ExitProcess(1);
    version();
    unset(app, 49);
    call1(561, app, 0);
    fields("CWinApp", app);
    for (i = 0; i < 41; i++)
        methods[i] = ((DWORD *)app[0])[i];
    methods[22] = P(instance);
    methods[37] = P(own_box);
    app[0] = P(methods);
    main_fn = (void *)fn(1576);
    main_fn(GetModuleHandleA(0), 0, "", SW_SHOW);
    call0(815, app);
    line("done");
    CloseHandle(log_file);
    ExitProcess(0);
}
