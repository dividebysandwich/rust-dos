/* What a rich edit control without objects gives an MFC program:
 * EM_GETOLEINTERFACE and the calls of its IRichEditOle, EM_SETOLECALLBACK,
 * EM_SETOPTIONS and EM_SETTARGETDEVICE, for Rich Edit 1.0 and 2.0. */
#define CINTERFACE
#define COBJMACROS
#include <windows.h>
#include <ole2.h>
#include <richedit.h>
#include <richole.h>
#include <stdio.h>
#include <stdarg.h>
#include <setjmp.h>

/* A call that faults is logged as such, and the next one goes on. */
static jmp_buf back;
static void leave(void) { longjmp(back, 1); }
static LONG WINAPI fault(EXCEPTION_POINTERS *e)
{
    e->ContextRecord->Eip = (DWORD)leave;
    return EXCEPTION_CONTINUE_EXECUTION;
}
#define TRY(what, call) do { if (!setjmp(back)) { call; } else say("  %s faults", what); } while (0)

static FILE *f;
static void say(const char *t, ...)
{
    va_list a;
    va_start(a, t);
    vfprintf(f, t, a);
    va_end(a);
    fputc('\n', f);
    fflush(f);
}

static const GUID id_unknown = {0, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID id_ole = {0x20D00, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID id_callback = {0x20D03, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID id_document = {0x8CC497C0, 0xA1DF, 0x11CE, {0x80, 0x98, 0, 0xAA, 0, 0x47, 0xBE, 0x5D}};
static const GUID id_data = {0x10E, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};

/* The callback logs each call and answers E_NOTIMPL. */
static LONG refs = 1;
static HRESULT WINAPI cb_qi(IRichEditOleCallback *t, REFIID i, void **o)
{
    say("    callback QueryInterface %08lX", i->Data1);
    *o = 0;
    if (memcmp(i, &id_unknown, 16) && memcmp(i, &id_callback, 16)) return E_NOINTERFACE;
    refs++;
    *o = t;
    return S_OK;
}
static ULONG WINAPI cb_add(IRichEditOleCallback *t) { say("    callback AddRef to %ld", refs + 1); return ++refs; }
static ULONG WINAPI cb_rel(IRichEditOleCallback *t) { say("    callback Release to %ld", refs - 1); return --refs; }
static HRESULT WINAPI cb_new(IRichEditOleCallback *t, LPSTORAGE *s) { say("    callback GetNewStorage"); return E_NOTIMPL; }
static HRESULT WINAPI cb_place(IRichEditOleCallback *t, LPOLEINPLACEFRAME *a, LPOLEINPLACEUIWINDOW *b, LPOLEINPLACEFRAMEINFO c) { say("    callback GetInPlaceContext"); return E_NOTIMPL; }
static HRESULT WINAPI cb_ui(IRichEditOleCallback *t, BOOL b) { say("    callback ShowContainerUI %d", b); return E_NOTIMPL; }
static HRESULT WINAPI cb_query(IRichEditOleCallback *t, LPCLSID c, LPSTORAGE s, LONG p) { say("    callback QueryInsertObject"); return E_NOTIMPL; }
static HRESULT WINAPI cb_delete(IRichEditOleCallback *t, LPOLEOBJECT o) { say("    callback DeleteObject"); return E_NOTIMPL; }
static HRESULT WINAPI cb_accept(IRichEditOleCallback *t, LPDATAOBJECT d, CLIPFORMAT *c, DWORD r, BOOL really, HGLOBAL m) { say("    callback QueryAcceptData format %u flags %lX really %d", *c, r, really); return E_NOTIMPL; }
static HRESULT WINAPI cb_help(IRichEditOleCallback *t, BOOL b) { say("    callback ContextSensitiveHelp"); return E_NOTIMPL; }
static HRESULT WINAPI cb_clip(IRichEditOleCallback *t, CHARRANGE *c, DWORD r, LPDATAOBJECT *d) { say("    callback GetClipboardData %ld..%ld flags %lX", c->cpMin, c->cpMax, r); return E_NOTIMPL; }
static HRESULT WINAPI cb_effect(IRichEditOleCallback *t, BOOL b, DWORD k, LPDWORD e) { say("    callback GetDragDropEffect %d", b); return E_NOTIMPL; }
static HRESULT WINAPI cb_menu(IRichEditOleCallback *t, WORD w, LPOLEOBJECT o, CHARRANGE *c, HMENU *m) { say("    callback GetContextMenu type %u range %ld..%ld", w, c->cpMin, c->cpMax); return E_NOTIMPL; }
static IRichEditOleCallbackVtbl table = {cb_qi, cb_add, cb_rel, cb_new, cb_place, cb_ui, cb_query, cb_delete, cb_accept, cb_help, cb_clip, cb_effect, cb_menu};
static IRichEditOleCallback callback = {&table};

static void pump(void)
{
    MSG m;
    while (PeekMessage(&m, 0, 0, 0, PM_REMOVE)) DispatchMessage(&m);
}

static void ask(IRichEditOle *o, const char *name, const GUID *id)
{
    IUnknown *u = (IUnknown *)0x55;
    HRESULT r = o->lpVtbl->QueryInterface(o, id, (void **)&u);
    say("  QueryInterface %s: %08lX %s", name, r, !u ? "null" : u == (IUnknown *)o ? "the same pointer" : u == (IUnknown *)0x55 ? "not written" : "another pointer");
    if (r == S_OK && u) say("    its Release gives %lu", u->lpVtbl->Release(u));
}

static void object(IRichEditOle *o, LONG which, DWORD flags, DWORD size)
{
    REOBJECT b;
    HRESULT r;
    unsigned char *p = (unsigned char *)&b;
    int i, n = 0;
    memset(&b, 0x55, sizeof b);
    b.cbStruct = size;
    b.cp = 2;
    r = o->lpVtbl->GetObject(o, which, &b, flags);
    for (i = 4; i < sizeof b; i++) n += p[i] != 0x55;
    say("  GetObject %ld flags %lX size %lu: %08lX, cbStruct %lu cp %ld, %d other bytes changed", which, flags, size, r, b.cbStruct, b.cp, n);
}

static void data(IRichEditOle *o, LONG from, LONG to, int range, DWORD flags)
{
    CHARRANGE c;
    IDataObject *d = (IDataObject *)0x55;
    IEnumFORMATETC *e;
    FORMATETC t;
    HRESULT r;
    c.cpMin = from;
    c.cpMax = to;
    r = o->lpVtbl->GetClipboardData(o, range ? &c : 0, flags, &d);
    say("  GetClipboardData %s %ld..%ld flags %lX: %08lX %s", range ? "range" : "selection", from, to, flags, r, !d ? "null" : d == (IDataObject *)0x55 ? "not written" : "an object");
    if (r != S_OK || !d || d == (IDataObject *)0x55) return;
    if (d->lpVtbl->EnumFormatEtc(d, DATADIR_GET, &e) == S_OK) {
        while (e->lpVtbl->Next(e, 1, &t, 0) == S_OK) {
            char n[80] = "";
            STGMEDIUM m;
            GetClipboardFormatName(t.cfFormat, n, sizeof n);
            r = d->lpVtbl->GetData(d, &t, &m);
            say("    format %s%.0d tymed %lX aspect %lX index %ld: GetData %08lX", n[0] ? n : "number ", n[0] ? 0 : t.cfFormat, t.tymed, t.dwAspect, t.lindex, r);
            if (r == S_OK && m.tymed == TYMED_HGLOBAL && t.cfFormat == CF_TEXT) say("      \"%s\"", (char *)GlobalLock(m.hGlobal));
            if (r == S_OK) ReleaseStgMedium(&m);
        }
        e->lpVtbl->Release(e);
    }
    say("    its Release gives %lu", d->lpVtbl->Release(d));
}

static void options(HWND w)
{
    static const struct { UINT op; DWORD v; } t[] = {{ECOOP_OR, 0}, {ECOOP_OR, ECO_AUTOWORDSELECTION}, {ECOOP_OR, ECO_READONLY}, {ECOOP_AND, ~ECO_READONLY}, {ECOOP_XOR, ECO_NOHIDESEL}, {ECOOP_SET, 0}, {ECOOP_SET, 0xFFFFFFFF}, {ECOOP_SET, ECO_AUTOVSCROLL | ECO_NOHIDESEL}, {0, 0}, {5, 0}};
    int i;
    for (i = 0; i < sizeof t / sizeof *t; i++) {
        LRESULT r = SendMessage(w, EM_SETOPTIONS, t[i].op, t[i].v);
        say("  EM_SETOPTIONS %u %08lX: %08lX, EM_GETOPTIONS %08lX, style %08lX", t[i].op, t[i].v, r, SendMessage(w, EM_GETOPTIONS, 0, 0), GetWindowLong(w, GWL_STYLE));
    }
}

static void target(HWND w, const char *name, WPARAM dc, LPARAM width)
{
    LRESULT r = SendMessage(w, EM_SETTARGETDEVICE, dc, width);
    say("  EM_SETTARGETDEVICE %s: %ld, lines %ld", name, r, SendMessage(w, EM_GETLINECOUNT, 0, 0));
}

static const char words[] = "a long line of words that wraps in a narrow window, one two three four five six seven eight nine ten";

/* The wrapping of a control that keeps ES_AUTOHSCROLL, and whether the
 * callback is released with the control where the program has released
 * the interface before, or never asked for it. */
static void rest(const char *cls, int with_interface)
{
    IRichEditOle *o = 0;
    HWND w = CreateWindow(cls, words, WS_POPUP | WS_VISIBLE | ES_MULTILINE | WS_HSCROLL | ES_AUTOHSCROLL, 10, 10, 200, 100, 0, 0, GetModuleHandle(0), 0);
    say("%s with ES_AUTOHSCROLL, %s", cls, with_interface ? "the interface released before the control goes" : "no interface asked for");
    pump();
    say("  lines %ld", SendMessage(w, EM_GETLINECOUNT, 0, 0));
    target(w, "0, 0", 0, 0);
    target(w, "0, 1", 0, 1);
    target(w, "0, 0", 0, 0);
    say("  style %08lX, EM_GETOPTIONS %08lX", GetWindowLong(w, GWL_STYLE), SendMessage(w, EM_GETOPTIONS, 0, 0));
    if (with_interface) {
        SendMessage(w, EM_GETOLEINTERFACE, 0, (LPARAM)&o);
        say("  Release gives %lu", o->lpVtbl->Release(o));
    }
    say("  EM_SETOLECALLBACK: %ld", SendMessage(w, EM_SETOLECALLBACK, 0, (LPARAM)&callback));
    say("  DestroyWindow");
    DestroyWindow(w);
    say("  destroyed");
}

static HWND make(const char *cls, DWORD style, const char *text)
{
    HWND w = CreateWindow(cls, text, WS_POPUP | WS_VISIBLE | ES_MULTILINE | style, 10, 10, 200, 100, 0, 0, GetModuleHandle(0), 0);
    pump();
    return w;
}

static void state(HWND w, const char *what)
{
    say("  %s: style %08lX, EM_GETOPTIONS %08lX, lines %ld", what, GetWindowLong(w, GWL_STYLE), SendMessage(w, EM_GETOPTIONS, 0, 0), SendMessage(w, EM_GETLINECOUNT, 0, 0));
}

static void type_x(HWND w, const char *what)
{
    int before = GetWindowTextLength(w);
    SendMessage(w, WM_CHAR, 'x', 1);
    say("  %s, a typed letter adds %d", what, GetWindowTextLength(w) - before);
}

static void clip(const char *text)
{
    HGLOBAL m;
    OpenClipboard(0);
    EmptyClipboard();
    if (text) {
        m = GlobalAlloc(GMEM_MOVEABLE | GMEM_DDESHARE, lstrlen(text) + 1);
        lstrcpy(GlobalLock(m), text);
        GlobalUnlock(m);
        SetClipboardData(CF_TEXT, m);
    }
    CloseClipboard();
}

/* What the evidence pass asked for: the options and widths one by one. */
static void more(const char *cls)
{
    static const CLSID paintbrush = {0x0003000A, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}}, package = {0x0003000C, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
    IRichEditOle *o = 0;
    IDataObject *d = 0;
    char t[200];
    int i;
    HDC dc;
    HWND w = make(cls, 0, words);
    say("%s, options one by one", cls);
    state(w, "made without a scroll bar");
    SendMessage(w, EM_SETOPTIONS, ECOOP_OR, ECO_AUTOHSCROLL);
    state(w, "ECO_AUTOHSCROLL added");
    SendMessage(w, EM_SETOPTIONS, ECOOP_AND, ~ECO_AUTOHSCROLL);
    state(w, "and removed");
    SendMessage(w, EM_SETREADONLY, 1, 0);
    state(w, "EM_SETREADONLY 1");
    type_x(w, "with it");
    SendMessage(w, EM_SETREADONLY, 0, 0);
    SetWindowLong(w, GWL_STYLE, GetWindowLong(w, GWL_STYLE) | ES_READONLY);
    state(w, "ES_READONLY through SetWindowLong");
    type_x(w, "with it");
    SendMessage(w, EM_SETOPTIONS, ECOOP_OR, ECO_READONLY);
    state(w, "ECO_READONLY added");
    type_x(w, "with it");
    SendMessage(w, EM_SETOPTIONS, ECOOP_AND, ~ECO_READONLY);
    state(w, "and removed");
    type_x(w, "with it");
    dc = GetDC(w);
    target(w, "the window, 0", (WPARAM)dc, 0);
    target(w, "0, 1440", 0, 1440);
    target(w, "0, 0", 0, 0);
    target(w, "0, 9000", 0, 9000);
    target(w, "the window, 1440", (WPARAM)dc, 1440);
    target(w, "the window, -1440", (WPARAM)dc, -1440);
    target(w, "0, -1", 0, -1);
    ReleaseDC(w, dc);
    DestroyWindow(w);

    w = make(cls, WS_HSCROLL, words);
    state(w, "made with WS_HSCROLL alone");
    target(w, "0, 1", 0, 1);
    state(w, "after it");
    DestroyWindow(w);
    w = make(cls, 0x01000000 | 0x8000, words);
    state(w, "made with ES_SELECTIONBAR and ES_SAVESEL");
    DestroyWindow(w);

    w = make(cls, 0, "one two");
    SendMessage(w, EM_GETOLEINTERFACE, 0, (LPARAM)&o);
    TRY("ActivateAs", say("  ActivateAs two registered classes: %08lX", o->lpVtbl->ActivateAs(o, &paintbrush, &package)));
    for (i = 0; i < 2; i++) {
        clip(i ? "CLIP" : 0);
        TRY("ImportDataObject null", say("  ImportDataObject null, clipboard %s: %08lX", i ? "with text" : "empty", o->lpVtbl->ImportDataObject(o, 0, 0, 0)));
        GetWindowText(w, t, sizeof t);
        say("    the text is \"%s\"", t);
    }
    SendMessage(w, EM_SETSEL, 0, 3);
    TRY("GetClipboardData", o->lpVtbl->GetClipboardData(o, 0, RECO_COPY, &d));
    SendMessage(w, EM_SETSEL, 0, 0);
    if (d) TRY("ImportDataObject", say("  ImportDataObject of its own data: %08lX", o->lpVtbl->ImportDataObject(o, d, 0, 0)));
    GetWindowText(w, t, sizeof t);
    say("    the text is \"%s\"", t);
    if (d) d->lpVtbl->Release(d);
    data(o, 2, 2, 1, RECO_COPY);
    o->lpVtbl->Release(o);
    DestroyWindow(w);

    /* What keeps the callback: the interface, or copied text. */
    clip(0);
    w = make(cls, 0, "one two");
    SendMessage(w, EM_GETOLEINTERFACE, 0, (LPARAM)&o);
    SendMessage(w, EM_SETOLECALLBACK, 0, (LPARAM)&callback);
    say("  DestroyWindow with the interface held and nothing copied");
    DestroyWindow(w);
    say("  destroyed");
    w = make(cls, 0, "one two");
    SendMessage(w, EM_SETOLECALLBACK, 0, (LPARAM)&callback);
    SendMessage(w, EM_SETSEL, 0, 3);
    SendMessage(w, WM_COPY, 0, 0);
    say("  DestroyWindow with text copied and no interface asked for");
    DestroyWindow(w);
    say("  destroyed");
    clip(0);
    say("  the clipboard emptied");
}

static void control(const char *cls, DWORD style, int rich_20)
{
    IRichEditOle *o = 0, *again = 0;
    IOleClientSite *site = (IOleClientSite *)0x55;
    RECT q;
    HDC dc;
    LRESULT r;
    int i;
    HWND w = CreateWindow(cls, "one two\r\nthree", WS_POPUP | WS_VISIBLE | style, 10, 10, 200, 100, 0, 0, GetModuleHandle(0), 0);
    say("%s, style %08lX, window %s", cls, style, w ? "made" : "not made");
    if (!w) return;
    pump();
    say("  EM_GETOPTIONS %08lX", SendMessage(w, EM_GETOPTIONS, 0, 0));
    r = SendMessage(w, EM_GETOLEINTERFACE, 0, (LPARAM)&o);
    say("  EM_GETOLEINTERFACE: %ld, %s", r, o ? "a pointer" : "null");
    if (!o) return;
    r = SendMessage(w, EM_GETOLEINTERFACE, 0, (LPARAM)&again);
    say("  a second time: %ld, %s", r, again == o ? "the same" : "another");
    say("  Release gives %lu, AddRef %lu, Release %lu", again->lpVtbl->Release(again), o->lpVtbl->AddRef(o), o->lpVtbl->Release(o));
    TRY("EM_GETOLEINTERFACE with a null pointer", say("  EM_GETOLEINTERFACE with a null pointer: %ld", SendMessage(w, EM_GETOLEINTERFACE, 0, 0)));
    ask(o, "IUnknown", &id_unknown);
    ask(o, "IRichEditOle", &id_ole);
    ask(o, "ITextDocument", &id_document);
    ask(o, "IDataObject", &id_data);
    r = o->lpVtbl->GetClientSite(o, &site);
    say("  GetClientSite: %08lX %s", r, !site ? "null" : site == (IOleClientSite *)0x55 ? "not written" : "a site");
    if (r == S_OK && site && site != (IOleClientSite *)0x55) say("    its Release gives %lu", site->lpVtbl->Release(site));
    say("  GetObjectCount %ld, GetLinkCount %ld", o->lpVtbl->GetObjectCount(o), o->lpVtbl->GetLinkCount(o));
    for (i = 0; i < 2; i++) {
        SendMessage(w, EM_SETSEL, 1, i ? 4 : 1);
        object(o, REO_IOB_SELECTION, REO_GETOBJ_ALL_INTERFACES, sizeof(REOBJECT));
        object(o, REO_IOB_USE_CP, REO_GETOBJ_NO_INTERFACES, sizeof(REOBJECT));
        object(o, 0, REO_GETOBJ_POLEOBJ, sizeof(REOBJECT));
        TRY("GetObject", object(o, 0, 0, 8));
    }
    TRY("GetObject into null", say("  GetObject into null: %08lX", o->lpVtbl->GetObject(o, 0, 0, 0)));
    TRY("InsertObject null", say("  InsertObject null: %08lX", o->lpVtbl->InsertObject(o, 0)));
    TRY("ConvertObject", say("  ConvertObject: %08lX %08lX", o->lpVtbl->ConvertObject(o, REO_IOB_SELECTION, &id_unknown, "x"), o->lpVtbl->ConvertObject(o, 0, &id_unknown, "x")));
    TRY("ActivateAs", say("  ActivateAs: %08lX", o->lpVtbl->ActivateAs(o, &id_unknown, &id_unknown)));
    TRY("SetHostNames", say("  SetHostNames: %08lX, null %08lX", o->lpVtbl->SetHostNames(o, "App", "Doc"), o->lpVtbl->SetHostNames(o, 0, 0)));
    TRY("SetLinkAvailable", say("  SetLinkAvailable: %08lX %08lX", o->lpVtbl->SetLinkAvailable(o, REO_IOB_SELECTION, 1), o->lpVtbl->SetLinkAvailable(o, 0, 1)));
    TRY("SetDvaspect", say("  SetDvaspect: %08lX %08lX", o->lpVtbl->SetDvaspect(o, REO_IOB_SELECTION, 1), o->lpVtbl->SetDvaspect(o, 0, 1)));
    TRY("HandsOffStorage", say("  HandsOffStorage: %08lX %08lX", o->lpVtbl->HandsOffStorage(o, REO_IOB_SELECTION), o->lpVtbl->HandsOffStorage(o, 0)));
    TRY("SaveCompleted", say("  SaveCompleted: %08lX %08lX", o->lpVtbl->SaveCompleted(o, REO_IOB_SELECTION, 0), o->lpVtbl->SaveCompleted(o, 0, 0)));
    say("  InPlaceDeactivate: %08lX", o->lpVtbl->InPlaceDeactivate(o));
    say("  ContextSensitiveHelp: %08lX %08lX", o->lpVtbl->ContextSensitiveHelp(o, 1), o->lpVtbl->ContextSensitiveHelp(o, 0));
    SendMessage(w, EM_SETSEL, 0, 3);
    TRY("GetClipboardData", data(o, 0, 0, 0, RECO_COPY));
    TRY("GetClipboardData", data(o, 4, 7, 1, RECO_COPY));
    TRY("GetClipboardData", data(o, 0, -1, 1, RECO_COPY));
    SendMessage(w, EM_SETSEL, 1, 1);
    TRY("GetClipboardData", data(o, 0, 0, 0, RECO_COPY));
    TRY("ImportDataObject null", say("  ImportDataObject null: %08lX", o->lpVtbl->ImportDataObject(o, 0, 0, 0)));
    say("  EM_SETOLECALLBACK: %ld", SendMessage(w, EM_SETOLECALLBACK, 0, (LPARAM)&callback));
    say("  the same again: %ld", SendMessage(w, EM_SETOLECALLBACK, 0, (LPARAM)&callback));
    SendMessage(w, EM_SETSEL, 0, 3);
    say("  WM_COPY");
    SendMessage(w, WM_COPY, 0, 0);
    SendMessage(w, EM_SETSEL, 0, 0);
    say("  EM_CANPASTE %ld", SendMessage(w, EM_CANPASTE, 0, 0));
    say("  WM_PASTE");
    SendMessage(w, WM_PASTE, 0, 0);
    say("  text length %d", GetWindowTextLength(w));
    say("  a right click");
    SendMessage(w, WM_RBUTTONDOWN, MK_RBUTTON, MAKELONG(5, 5));
    SendMessage(w, WM_RBUTTONUP, 0, MAKELONG(5, 5));
    pump();
    say("  EM_SETOLECALLBACK null: %ld", SendMessage(w, EM_SETOLECALLBACK, 0, 0));
    say("  EM_SETOLECALLBACK: %ld", SendMessage(w, EM_SETOLECALLBACK, 0, (LPARAM)&callback));
    options(w);
    SetWindowText(w, words);
    GetClientRect(w, &q);
    dc = GetDC(w);
    say("  lines %ld", SendMessage(w, EM_GETLINECOUNT, 0, 0));
    target(w, "0, 0", 0, 0);
    target(w, "0, 1", 0, 1);
    target(w, "the window, 1440", (WPARAM)dc, 1440);
    target(w, "the window, 9000", (WPARAM)dc, 9000);
    target(w, "0, 0", 0, 0);
    ReleaseDC(w, dc);
    say("  DestroyWindow");
    DestroyWindow(w);
    /* Whether 2.0's interface is still valid here isn't asked. */
    if (rich_20) return;
    TRY("the last Release", say("  Release gives %lu", o->lpVtbl->Release(o)));
}

int WINAPI WinMain(HINSTANCE i, HINSTANCE p, LPSTR l, int s)
{
    static const DWORD style[] = {ES_MULTILINE | ES_WANTRETURN | WS_VSCROLL | ES_AUTOVSCROLL, ES_MULTILINE | ES_WANTRETURN | WS_VSCROLL | WS_HSCROLL | ES_AUTOVSCROLL | ES_AUTOHSCROLL | ES_NOHIDESEL};
    int n;
    f = fopen("C:\\RICHOLE.TXT", "w");
    SetUnhandledExceptionFilter(fault);
    OleInitialize(0);
    LoadLibrary("RICHED32.DLL");
    LoadLibrary("RICHED20.DLL");
    for (n = 0; n < 2; n++) control("RICHEDIT", style[n], 0);
    for (n = 0; n < 2; n++) control("RichEdit20A", style[n], 1);
    for (n = 0; n < 2; n++) rest("RICHEDIT", n);
    for (n = 0; n < 2; n++) rest("RichEdit20A", n);
    more("RICHEDIT");
    more("RichEdit20A");
    OleUninitialize();
    say("done");
    return 0;
}
