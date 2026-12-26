/* Parts C, D and E of the second probe: OLESVR32 and OLECLI32.
 *
 * The libraries are only loaded by name, and every call goes through
 * logged_call. A callback logs a line with ">" when it starts and one
 * with "<" when it returns. The callbacks' prototypes are the Windows 3.1
 * manual's. The tables hold untyped pointers because ole.h has another
 * prototype for the server's Create.
 */
#include "oleprb.h"
#include "oleprb2.h"
#include <string.h>
#include "olecall.h"

#define SERVER_FUNCTIONS 8
#define SERVER_CASES (5 + 3 * SERVER_FUNCTIONS)
#define CLIENT_CASES 11

#define FILE_NAME "D:\\OLEPRB.OPB"
#define EDIT "StdFileEditing"

#define OK 0
#define WAIT 1
#define BUSY 2

/* The notifications. */
#define N_CHANGED 0
#define N_SAVED 1
#define N_CLOSED 2
#define N_RELEASE 5
#define N_RETRY 6

/* Commands to the OLE server, posted, as a sent message would keep the
 * libraries from sending theirs. It signals OlePrbDone after each.
 */
#define M_SRV (WM_USER + 300)
#define SRV_CHANGED 1
#define SRV_SAVED 2
#define SRV_CLOSED 3
#define SRV_BLOCK 4
#define SRV_UNBLOCK 5
#define SRV_REVOKE_DOC 6
#define SRV_REVOKE_SERVER 7
#define SRV_CLIP_EMBED 8
#define SRV_CLIP_LINK 9
#define SRV_LOOK 10
#define SRV_REVOKE_OBJECT 11
#define SRV_QUIT 12

static HMODULE svr, cli;
static WORD native_format, owner_format, object_format;

static void load_libraries(void)
{
    svr = LoadLibraryA("OLESVR32.DLL");
    cli = LoadLibraryA("OLECLI32.DLL");
    native_format = (WORD)RegisterClipboardFormatA("Native");
    owner_format = (WORD)RegisterClipboardFormatA("OwnerLink");
    object_format = (WORD)RegisterClipboardFormatA("ObjectLink");
}

/* Calls `name` of either library, with up to ten arguments. */
static DWORD ole(const char *name, int n, DWORD a, DWORD b, DWORD c,
                 DWORD d, DWORD e, DWORD f, DWORD g, DWORD h, DWORD i,
                 DWORD j)
{
    DWORD args[ARGS];
    void *p = (void *)GetProcAddress(svr, name);
    if (p == NULL)
        p = (void *)GetProcAddress(cli, name);
    args[0] = a; args[1] = b; args[2] = c; args[3] = d; args[4] = e;
    args[5] = f; args[6] = g; args[7] = h; args[8] = i; args[9] = j;
    args[10] = args[11] = 0;
    return logged_call(name, p, n, args);
}

#define OLE1(f, a) ole(f, 1, (DWORD)(a), 0, 0, 0, 0, 0, 0, 0, 0, 0)
#define OLE2(f, a, b) \
    ole(f, 2, (DWORD)(a), (DWORD)(b), 0, 0, 0, 0, 0, 0, 0, 0)

/* ---- Part C ---- */

static void list(const char *dll, HMODULE m, const char *const *names)
{
    void *p;
    int i;
    ctl->seq++;
    say("== case C %s at %08lX", (DWORD)dll, (DWORD)m, 0, 0);
    if (m == NULL)
        return;
    for (i = 0; names[i]; i++) {
        p = (void *)GetProcAddress(m, names[i]);
        say(p ? "%s: base + %08lX" : "%s: not exported", (DWORD)names[i],
            (DWORD)p - (DWORD)m, 0, 0);
    }
    for (i = 1; i <= 200; i++) {
        p = (void *)GetProcAddress(m, MAKEINTRESOURCEA(i));
        if (p)
            say("ordinal %d: base + %08lX", i, (DWORD)p - (DWORD)m, 0, 0);
    }
    put("== case end");
}

static void run_exports(void)
{
    static const char *const server[] = {
        "WEP", "OleRegisterServer", "OleRevokeServer", "OleBlockServer",
        "OleUnblockServer", "OleRegisterServerDoc", "OleRevokeServerDoc",
        "OleRenameServerDoc", "OleRevertServerDoc", "OleSavedServerDoc",
        "OleRevokeObject", "OleQueryServerVersion", NULL};
    static const char *const client[] = {
        "WEP", "OleActivate", "OleClone", "OleClose", "OleCopyFromLink",
        "OleCopyToClipboard", "OleCreate", "OleCreateFromClip",
        "OleCreateFromFile", "OleCreateFromTemplate", "OleCreateInvisible",
        "OleCreateLinkFromClip", "OleCreateLinkFromFile", "OleDelete",
        "OleDraw", "OleEnumFormats", "OleEnumObjects", "OleEqual",
        "OleExecute", "OleGetData", "OleGetLinkUpdateOptions",
        "OleIsDcMeta", "OleLoadFromStream", "OleLockServer",
        "OleObjectConvert", "OleQueryBounds", "OleQueryClientVersion",
        "OleQueryCreateFromClip", "OleQueryLinkFromClip", "OleQueryName",
        "OleQueryOpen", "OleQueryOutOfDate", "OleQueryProtocol",
        "OleQueryReleaseError", "OleQueryReleaseMethod",
        "OleQueryReleaseStatus", "OleQuerySize", "OleQueryType",
        "OleReconnect", "OleRegisterClientDoc", "OleRelease", "OleRename",
        "OleRenameClientDoc", "OleRequestData", "OleRevertClientDoc",
        "OleRevokeClientDoc", "OleSaveToStream", "OleSavedClientDoc",
        "OleSetBounds", "OleSetColorScheme", "OleSetData",
        "OleSetHostNames", "OleSetLinkUpdateOptions",
        "OleSetTargetDevice", "OleUnlockServer", "OleUpdate", "DefCreate",
        "DefCreateFromClip", "DefCreateFromFile", "DefCreateFromTemplate",
        "DefCreateLinkFromClip", "DefCreateLinkFromFile",
        "DefLoadFromStream", NULL};
    load_libraries();
    list("OLESVR32", svr, server);
    list("OLECLI32", cli, client);
    ole("OleQueryServerVersion", 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
    ole("OleQueryClientVersion", 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
}

/* ---- The registry ---- */

static void value(const char *key, const char *text)
{
    LONG r = RegSetValueA(HKEY_CLASSES_ROOT, key, REG_SZ, text,
                          lstrlenA(text));
    if (r)
        say("RegSetValue of %s failed: %ld", (DWORD)key, r, 0, 0);
}

static void remove_key(const char *key)
{
    LONG r = RegDeleteKeyA(HKEY_CLASSES_ROOT, key);
    if (r)
        say("RegDeleteKey of %s gave %ld", (DWORD)key, r, 0, 0);
}

/* Registers OlePrbOne and OlePrbTwo, or removes them (the keys from the
 * bottom up, since only NT needs that, but both accept it), and makes or
 * deletes the linked file.
 */
static void register_classes(int add)
{
    static const char *const classes[] = {"OlePrbOne", "OlePrbTwo"};
    static const char *const below[] = {
        "\\protocol\\StdFileEditing\\verb\\0",
        "\\protocol\\StdFileEditing\\verb",
        "\\protocol\\StdFileEditing\\server",
        "\\protocol\\StdFileEditing\\handler",
        "\\protocol\\StdFileEditing\\handler32",
        "\\protocol\\StdFileEditing", "\\protocol", ""};
    char key[160], text[MAX_PATH + 10];
    HANDLE f;
    DWORD n;
    int c, i;
    ctl->seq++;
    say("-- classes %s", (DWORD)(add ? "registered" : "removed"), 0, 0, 0);
    for (c = 0; c < 2; c++) {
        if (!add) {
            for (i = 0; i < sizeof below / sizeof below[0]; i++) {
                wsprintfA(key, "%s%s", classes[c], below[i]);
                /* The handler keys aren't there in the first class. */
                if (c == 1 || (i != 3 && i != 4))
                    remove_key(key);
            }
            continue;
        }
        value(classes[c], "OLE probe");
        wsprintfA(key, "%s%s", classes[c], below[2]);
        wsprintfA(text, c ? "%s 2" : "%s", exe_path);
        value(key, text);
        wsprintfA(key, "%s%s", classes[c], below[0]);
        value(key, "&Edit");
    }
    if (add) {
        f = CreateFileA(FILE_NAME, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS,
                        FILE_ATTRIBUTE_NORMAL, NULL);
        WriteFile(f, "probe", 5, &n, NULL);
        CloseHandle(f);
        value(".opb", "OlePrbOne");
    } else {
        remove_key(".opb");
        DeleteFileA(FILE_NAME);
    }
}

/* Names HNDLRPRB.DLL as OlePrbTwo's handler, under one key name. */
static void register_handler(const char *name, int add)
{
    char key[100], text[MAX_PATH + 20];
    wsprintfA(key, "OlePrbTwo\\protocol\\StdFileEditing\\%s", name);
    if (!add) {
        remove_key(key);
        return;
    }
    wsprintfA(text, "%sHNDLRPRB.DLL", exe_folder);
    value(key, text);
}

/* ---- The server's side: callbacks ---- */

struct object {
    void **vtbl;
    DWORD client; /* the OLECLIENT that GetObject got */
};

struct document {
    void **vtbl;
    DWORD handle;
};

struct server {
    void **vtbl;
    DWORD handle;
};

static void *object_vtbl[10], *document_vtbl[8], *server_vtbl[7];
static struct object the_object;
static struct document the_document;
static struct server the_server;
static const char *server_class;
static int documents; /* this process's open documents */
static int servers;   /* 1 while the server is registered */
static int quitting;  /* leave the message loop when the server goes */

static void in(const char *what, DWORD a, DWORD b, DWORD c)
{
    say("> %s %08lX %08lX %08lX", (DWORD)what, a, b, c);
}

static DWORD out(const char *what, DWORD result)
{
    say("< %s returns %lu", (DWORD)what, result, 0, 0);
    return result;
}

static const char *safe(const char *text)
{
    if (text == NULL)
        return "(null)";
    return IsBadStringPtrA(text, 200) ? "(not readable)" : text;
}

/* A block for GetData or the clipboard. Native has the process's id, and
 * the link formats have three strings and a last zero.
 */
static HANDLE render(WORD format, DWORD kind)
{
    METAFILEPICT *picture;
    HGLOBAL h;
    HDC dc;
    char *p;
    int n;
    if (format == CF_METAFILEPICT) {
        h = GlobalAlloc(kind | GMEM_ZEROINIT, sizeof *picture);
        picture = (METAFILEPICT *)GlobalLock(h);
        picture->mm = MM_ANISOTROPIC;
        picture->xExt = picture->yExt = 1000;
        dc = CreateMetaFileA(NULL);
        SetWindowExtEx(dc, 100, 100, NULL);
        Rectangle(dc, 0, 0, 100, 100);
        picture->hMF = CloseMetaFile(dc);
        GlobalUnlock(h);
        return h;
    }
    h = GlobalAlloc(kind | GMEM_ZEROINIT, 200);
    p = (char *)GlobalLock(h);
    if (format == native_format) {
        wsprintfA(p, "native data of %08lX", GetCurrentProcessId());
    } else {
        n = wsprintfA(p, "%s", (DWORD)server_class) + 1;
        n += wsprintfA(p + n, "%s", (DWORD)FILE_NAME) + 1;
        wsprintfA(p + n, "item1");
    }
    GlobalUnlock(h);
    return h;
}

static void *CALLBACK QueryProtocolCb(struct object *o, const char *name)
{
    void *r = NULL;
    in("object QueryProtocol", (DWORD)o, 0, 0);
    say("  protocol \"%s\"", (DWORD)safe(name), 0, 0, 0);
    if (!IsBadStringPtrA(name, 64) && lstrcmpA(name, EDIT) == 0)
        r = o;
    out("object QueryProtocol", (DWORD)r);
    return r;
}

static DWORD CALLBACK ObjectRelease(struct object *o)
{
    in("object Release", (DWORD)o, 0, 0);
    return out("object Release", OK);
}

static DWORD CALLBACK ShowCb(struct object *o, BOOL focus)
{
    in("object Show", (DWORD)o, focus, 0);
    return out("object Show", OK);
}

static DWORD CALLBACK DoVerbCb(struct object *o, UINT verb, BOOL show,
                               BOOL focus)
{
    in("object DoVerb (verb, show, focus)", verb, show, focus);
    return out("object DoVerb", ctl->mode == MODE_BUSY ? BUSY : OK);
}

static DWORD CALLBACK GetDataCb(struct object *o, DWORD format, HANDLE *data)
{
    WORD f = (WORD)format;
    in("object GetData (format, where)", f, (DWORD)data, 0);
    if (f != native_format && f != CF_METAFILEPICT && f != owner_format &&
        f != object_format)
        return out("object GetData", 12); /* OLE_ERROR_FORMAT */
    *data = render(f, GMEM_MOVEABLE | GMEM_DDESHARE);
    say("  gave handle %08lX", (DWORD)*data, 0, 0, 0);
    return out("object GetData", OK);
}

static DWORD CALLBACK SetDataCb(struct object *o, DWORD format, HANDLE data)
{
    in("object SetData (format, handle)", format & 0xFFFF, (DWORD)data, 0);
    look("server", (DWORD)data, 0, 0);
    return out("object SetData", OK);
}

static DWORD CALLBACK SetTargetDeviceCb(struct object *o, HGLOBAL data)
{
    in("object SetTargetDevice", (DWORD)data, 0, 0);
    return out("object SetTargetDevice", OK);
}

static DWORD CALLBACK SetBoundsCb(struct object *o, RECT *r)
{
    in("object SetBounds", (DWORD)r, 0, 0);
    if (!IsBadReadPtr(r, sizeof *r))
        say("  %ld %ld %ld %ld", r->left, r->top, r->right, r->bottom);
    return out("object SetBounds", OK);
}

static DWORD CALLBACK EnumFormatsCb(struct object *o, DWORD format)
{
    WORD f = (WORD)format, next = 0;
    in("object EnumFormats", f, 0, 0);
    if (f == 0)
        next = native_format;
    else if (f == native_format)
        next = owner_format;
    else if (f == owner_format)
        next = CF_METAFILEPICT;
    return out("object EnumFormats", next);
}

static DWORD CALLBACK ObjectColors(struct object *o, void *palette)
{
    in("object SetColorScheme", (DWORD)palette, 0, 0);
    return out("object SetColorScheme", OK);
}

static DWORD CALLBACK SaveCb(struct document *d)
{
    in("document Save", (DWORD)d, 0, 0);
    return out("document Save", OK);
}

static DWORD CALLBACK CloseCb(struct document *d)
{
    in("document Close", (DWORD)d, 0, 0);
    /* Documented: Close is where a server revokes the document. */
    OLE1("OleRevokeServerDoc", d->handle);
    return out("document Close", OK);
}

static DWORD CALLBACK HostNamesCb(struct document *d, const char *client,
                                  const char *name)
{
    in("document SetHostNames", (DWORD)d, 0, 0);
    say("  client \"%s\", document \"%s\"", (DWORD)safe(client),
        (DWORD)safe(name), 0, 0);
    return out("document SetHostNames", OK);
}

static DWORD CALLBACK DimensionsCb(struct document *d, RECT *r)
{
    in("document SetDocDimensions", (DWORD)d, (DWORD)r, 0);
    if (!IsBadReadPtr(r, sizeof *r))
        say("  %ld %ld %ld %ld", r->left, r->top, r->right, r->bottom);
    return out("document SetDocDimensions", OK);
}

static DWORD CALLBACK GetObjectCb(struct document *d, const char *item,
                                  void **object, DWORD client)
{
    in("document GetObject (document, client)", (DWORD)d, client, 0);
    say("  item \"%s\"", (DWORD)safe(item), 0, 0, 0);
    the_object.client = client;
    *object = &the_object;
    return out("document GetObject", OK);
}

static DWORD CALLBACK DocumentRelease(struct document *d)
{
    in("document Release", (DWORD)d, 0, 0);
    documents--;
    /* A server started for an object, with no document left, ends. */
    if (quitting && documents <= 0 && ctl->server)
        PostMessageA(ctl->server, M_SRV, SRV_REVOKE_SERVER, 0);
    return out("document Release", OK);
}

static DWORD CALLBACK DocumentColors(struct document *d, void *palette)
{
    in("document SetColorScheme", (DWORD)palette, 0, 0);
    return out("document SetColorScheme", OK);
}

static DWORD CALLBACK DocumentExecute(struct document *d, HGLOBAL commands)
{
    in("document Execute", (DWORD)commands, 0, 0);
    return out("document Execute", OK);
}

static void opened(DWORD handle, void **document)
{
    the_document.handle = handle;
    documents++;
    *document = &the_document;
    if (documents > 1)
        put("  A SECOND DOCUMENT: both have the same structure, no result");
}

static DWORD CALLBACK OpenCb(struct server *s, DWORD doc, const char *name,
                             void **document)
{
    in("server Open (handle)", doc, 0, 0);
    say("  name \"%s\"", (DWORD)safe(name), 0, 0, 0);
    opened(doc, document);
    return out("server Open", OK);
}

static DWORD CALLBACK CreateCb(struct server *s, DWORD doc,
                               const char *class, const char *name,
                               void **document)
{
    in("server Create (handle)", doc, 0, 0);
    say("  class \"%s\", name \"%s\"", (DWORD)safe(class),
        (DWORD)safe(name), 0, 0);
    opened(doc, document);
    return out("server Create", OK);
}

static DWORD CALLBACK TemplateCb(struct server *s, DWORD doc,
                                 const char *class, const char *name,
                                 const char *template, void **document)
{
    in("server CreateFromTemplate (handle)", doc, 0, 0);
    say("  class \"%s\", name \"%s\", template \"%s\"", (DWORD)safe(class),
        (DWORD)safe(name), (DWORD)safe(template), 0);
    opened(doc, document);
    return out("server CreateFromTemplate", OK);
}

static DWORD CALLBACK EditCb(struct server *s, DWORD doc, const char *class,
                             const char *name, void **document)
{
    in("server Edit (handle)", doc, 0, 0);
    say("  class \"%s\", name \"%s\"", (DWORD)safe(class),
        (DWORD)safe(name), 0, 0);
    opened(doc, document);
    return out("server Edit", OK);
}

static DWORD CALLBACK ExitCb(struct server *s)
{
    in("server Exit", (DWORD)s, 0, 0);
    /* Documented: Exit has to call OleRevokeServer. */
    OLE1("OleRevokeServer", s->handle);
    return out("server Exit", OK);
}

static DWORD CALLBACK ServerRelease(struct server *s)
{
    in("server Release", (DWORD)s, 0, 0);
    servers = 0;
    if (quitting)
        PostQuitMessage(0);
    return out("server Release", OK);
}

static DWORD CALLBACK ServerExecute(struct server *s, HGLOBAL commands)
{
    in("server Execute", (DWORD)commands, 0, 0);
    return out("server Execute", OK);
}

static void fill_tables(void)
{
    void **v = object_vtbl;
    *v++ = (void *)QueryProtocolCb;
    *v++ = (void *)ObjectRelease;
    *v++ = (void *)ShowCb;
    *v++ = (void *)DoVerbCb;
    *v++ = (void *)GetDataCb;
    *v++ = (void *)SetDataCb;
    *v++ = (void *)SetTargetDeviceCb;
    *v++ = (void *)SetBoundsCb;
    *v++ = (void *)EnumFormatsCb;
    *v++ = (void *)ObjectColors;
    v = document_vtbl;
    *v++ = (void *)SaveCb;
    *v++ = (void *)CloseCb;
    *v++ = (void *)HostNamesCb;
    *v++ = (void *)DimensionsCb;
    *v++ = (void *)GetObjectCb;
    *v++ = (void *)DocumentRelease;
    *v++ = (void *)DocumentColors;
    *v++ = (void *)DocumentExecute;
    v = server_vtbl;
    *v++ = (void *)OpenCb;
    *v++ = (void *)CreateCb;
    *v++ = (void *)TemplateCb;
    *v++ = (void *)EditCb;
    *v++ = (void *)ExitCb;
    *v++ = (void *)ServerRelease;
    *v++ = (void *)ServerExecute;
    the_object.vtbl = object_vtbl;
    the_document.vtbl = document_vtbl;
    the_server.vtbl = server_vtbl;
}

/* Handles this thread's messages for `ms`. */
static void pump_for(DWORD ms)
{
    DWORD start = GetTickCount();
    MSG m;
    do {
        while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessageA(&m);
        }
        Sleep(10);
    } while (GetTickCount() - start < ms);
}

static DWORD register_server(const char *class, DWORD use)
{
    DWORD r;
    the_server.handle = 0x1234;
    r = ole("OleRegisterServer", 5, (DWORD)class, (DWORD)&the_server,
            (DWORD)&the_server.handle, (DWORD)GetModuleHandleA(NULL), use,
            0, 0, 0, 0, 0);
    say("   class %s, use %lu: handle %08lX", (DWORD)class, use,
        the_server.handle, 0);
    if (r == OK)
        servers = 1;
    return r;
}

static DWORD register_document(const char *name)
{
    DWORD r;
    the_document.handle = 0x1234;
    r = ole("OleRegisterServerDoc", 4, the_server.handle, (DWORD)name,
            (DWORD)&the_document, (DWORD)&the_document.handle, 0, 0, 0, 0,
            0, 0);
    say("   document handle %08lX", the_document.handle, 0, 0, 0);
    if (r == OK)
        documents++;
    return r;
}

static DWORD unblock(void)
{
    BOOL more = 0x1234;
    DWORD r = OLE2("OleUnblockServer", the_server.handle, &more);
    say("   the flag is %08lX", more, 0, 0, 0);
    return r == OK ? more : 0;
}

/* ---- Part D ---- */

/* Calls function `f` of those that take a handle, with handle `h`. */
static void with_handle(int f, DWORD h)
{
    BOOL more = 0x1234;
    DWORD doc = 0x1234;
    switch (f) {
    case 0:
        OLE1("OleRevokeServer", h);
        break;
    case 1:
        OLE1("OleBlockServer", h);
        break;
    case 2:
        OLE2("OleUnblockServer", h, &more);
        say("   the flag is %08lX", more, 0, 0, 0);
        break;
    case 3:
        ole("OleRegisterServerDoc", 4, h, (DWORD)"other.doc",
            (DWORD)&the_document, (DWORD)&doc, 0, 0, 0, 0, 0, 0);
        say("   document handle %08lX", doc, 0, 0, 0);
        break;
    case 4:
        OLE1("OleRevokeServerDoc", h);
        break;
    case 5:
        OLE1("OleSavedServerDoc", h);
        break;
    case 6:
        OLE1("OleRevertServerDoc", h);
        break;
    case 7:
        OLE2("OleRenameServerDoc", h, "renamed.doc");
        break;
    }
}

/* One case of part D. The numbers from 5 up are the bad handles: for
 * each function, 0, 1234h, and a revoked handle of its own kind.
 */
int run_server_case(int n)
{
    DWORD h;
    int f;
    load_libraries();
    fill_tables();
    ctl->seq++;
    say("== case D %d", n, 0, 0, 0);
    switch (n) {
    case 0:
        register_server("OlePrbNone", 0);
        if (servers)
            OLE1("OleRevokeServer", the_server.handle);
        pump_for(500);
        register_server("OlePrbOne", 0);
        h = the_server.handle;
        register_server("OlePrbOne", 0);
        if (the_server.handle != h && the_server.handle != 0x1234)
            OLE1("OleRevokeServer", the_server.handle);
        OLE1("OleRevokeServer", h);
        pump_for(500);
        put("-- the same with SINGLE");
        register_server("OlePrbOne", 1);
        h = the_server.handle;
        register_server("OlePrbOne", 1);
        if (the_server.handle != h && the_server.handle != 0x1234)
            OLE1("OleRevokeServer", the_server.handle);
        OLE1("OleRevokeServer", h);
        break;
    case 1:
        if (register_server("OlePrbOne", 0))
            break;
        put("-- unblock without a block");
        unblock();
        put("-- block, unblock");
        OLE1("OleBlockServer", the_server.handle);
        pump_for(500);
        unblock();
        put("-- block twice, unblock three times");
        OLE1("OleBlockServer", the_server.handle);
        OLE1("OleBlockServer", the_server.handle);
        unblock();
        unblock();
        unblock();
        OLE1("OleRevokeServer", the_server.handle);
        break;
    case 2:
        if (register_server("OlePrbOne", 0) ||
            register_document(FILE_NAME))
            break;
        OLE1("OleSavedServerDoc", the_document.handle);
        OLE2("OleRenameServerDoc", the_document.handle, "D:\\OTHER.OPB");
        OLE1("OleRevertServerDoc", the_document.handle);
        pump_for(500);
        OLE1("OleRevokeServerDoc", the_document.handle);
        pump_for(500);
        OLE1("OleRevokeServer", the_server.handle);
        break;
    case 3:
        if (register_server("OlePrbOne", 0) ||
            register_document(FILE_NAME))
            break;
        put("-- revoke the server with its document open");
        OLE1("OleRevokeServer", the_server.handle);
        put("-- returned, messages next");
        break;
    case 4:
        if (register_server("OlePrbOne", 0))
            break;
        put("-- revoke the server with no document");
        OLE1("OleRevokeServer", the_server.handle);
        put("-- returned, messages next");
        break;
    default:
        f = (n - 5) / 3;
        h = (n - 5) % 3 == 1 ? 0x1234 : 0;
        if ((n - 5) % 3 == 2) {
            if (register_server("OlePrbOne", 0))
                break;
            h = the_server.handle;
            if (f >= 4) {
                if (register_document(FILE_NAME))
                    break;
                h = the_document.handle;
                OLE1("OleRevokeServerDoc", h);
                pump_for(500);
            }
            OLE1("OleRevokeServer", the_server.handle);
            pump_for(500);
        }
        say("-- function %d with handle %08lX", f, h, 0, 0);
        with_handle(f, h);
        break;
    }
    pump_for(500);
    put("== case end");
    return 0;
}

/* ---- Part E: the server process ---- */

static void notify(DWORD code)
{
    DWORD args[ARGS], r;
    void **client = (void **)the_object.client;
    int taken = -1, i;
    if (client == NULL || IsBadReadPtr(client, 4) ||
        IsBadReadPtr(*client, 4)) {
        say("no client to tell %lu", code, 0, 0, 0);
        return;
    }
    for (i = 0; i < ARGS; i++)
        args[i] = 0;
    args[0] = (DWORD)client;
    args[1] = code;
    args[2] = (DWORD)&the_object;
    say("-> the client's CallBack, code %lu", code, 0, 0, 0);
    r = raw_call(*(void **)*client, args, &taken);
    say("<- it gave %lu and takes %ld arguments", r, taken, 0, 0);
}

static void to_clipboard(HWND w, int link)
{
    WORD formats[3];
    HANDLE h, set;
    DWORD error;
    int i;
    /* The order tells the type: Native first is an embedded object, and
     * a link's formats start with OwnerLink.
     */
    formats[0] = link ? owner_format : native_format;
    formats[1] = link ? CF_METAFILEPICT : owner_format;
    formats[2] = link ? object_format : CF_METAFILEPICT;
    if (!OpenClipboard(w)) {
        say("OpenClipboard failed, error %lu", GetLastError(), 0, 0, 0);
        return;
    }
    EmptyClipboard();
    for (i = 0; i < 3; i++) {
        h = render(formats[i], GMEM_MOVEABLE | ctl->share);
        SetLastError(0);
        set = SetClipboardData(formats[i], h);
        error = GetLastError();
        say("server: SetClipboardData of format %04lX, %08lX gave %08lX "
            "error %lu", formats[i], (DWORD)h, (DWORD)set, error);
        if (i == 0)
            ctl->handle = (DWORD)h;
    }
    CloseClipboard();
}

static LRESULT CALLBACK server_proc(HWND w, UINT msg, WPARAM wp, LPARAM lp)
{
    switch (msg) {
    case M_SRV:
        say("server: command %lu", wp, 0, 0, 0);
        switch (wp) {
        case SRV_CHANGED:
            notify(N_CHANGED);
            break;
        case SRV_SAVED:
            OLE1("OleSavedServerDoc", the_document.handle);
            break;
        case SRV_CLOSED:
            notify(N_CLOSED);
            OLE1("OleRevokeServerDoc", the_document.handle);
            break;
        case SRV_BLOCK:
            OLE1("OleBlockServer", the_server.handle);
            break;
        case SRV_UNBLOCK:
            unblock();
            break;
        case SRV_REVOKE_DOC:
            OLE1("OleRevokeServerDoc", the_document.handle);
            break;
        case SRV_REVOKE_SERVER:
            if (servers && OLE1("OleRevokeServer", the_server.handle) > WAIT)
                PostQuitMessage(0);
            break;
        case SRV_CLIP_EMBED:
        case SRV_CLIP_LINK:
            to_clipboard(w, wp == SRV_CLIP_LINK);
            break;
        case SRV_LOOK:
            look("server", ctl->handle, 0, 0);
            break;
        case SRV_REVOKE_OBJECT:
            OLE1("OleRevokeObject", the_object.client);
            break;
        case SRV_QUIT:
            PostQuitMessage(0);
            break;
        }
        signal_event("OlePrbDone");
        return 0;
    case WM_TIMER:
        put("TIMEOUT: the server ends by itself");
        PostQuitMessage(0);
        return 0;
    }
    return DefWindowProcA(w, msg, wp, lp);
}

/* The server, started by the client library or by a case. Its line is
 * "/Embedding", or "/Embedding FILE" for a link, with "2" before it for
 * the second class.
 */
int run_ole_server(const char *line)
{
    const char *file;
    MSG m;
    load_libraries();
    fill_tables();
    server_class = line[0] == '2' ? "OlePrbTwo" : "OlePrbOne";
    quitting = 1;
    say("-- server started, line \"%s\"", (DWORD)line, 0, 0, 0);
    ctl->server = window("OlePrbServer", server_proc);
    ctl->server_pid = GetCurrentProcessId();
    SetTimer(ctl->server, 1, 50000, NULL);
    file = strstr(line, "mbedding") + 8;
    while (*file == ' ')
        file++;
    if (register_server(server_class, 0) == OK) {
        if (*file)
            register_document(file);
        signal_event("OlePrbServerReady");
        while (GetMessageA(&m, NULL, 0, 0) > 0) {
            TranslateMessage(&m);
            DispatchMessageA(&m);
        }
    }
    put("-- server ends");
    DestroyWindow(ctl->server);
    ctl->server = NULL;
    ctl->server_pid = 0;
    return 0;
}

/* Ends a server that a case left running, so the next one starts its
 * own. The main process calls it after every case.
 */
static void end_server(void)
{
    DWORD pid = ctl->server_pid;
    HANDLE p;
    if (pid == 0)
        return;
    p = OpenProcess(PROCESS_ALL_ACCESS, FALSE, pid);
    if (p != NULL) {
        if (WaitForSingleObject(p, 2000) != WAIT_OBJECT_0) {
            say("the server %08lX is still running: told to end", pid, 0, 0,
                0);
            PostMessageA(ctl->server, M_SRV, SRV_QUIT, 0);
            if (WaitForSingleObject(p, WAIT_MS) != WAIT_OBJECT_0) {
                put("TIMEOUT: the server didn't end, stopped");
                TerminateProcess(p, 93);
                WaitForSingleObject(p, WAIT_MS);
            }
        }
        CloseHandle(p);
    }
    ctl->server = NULL;
    ctl->server_pid = 0;
}

/* ---- Part E: the client ---- */

struct client {
    void **vtbl;
    int retries; /* how often OLE_QUERY_RETRY gets TRUE before FALSE */
};

struct stream {
    void **vtbl;
    DWORD at;
    DWORD size;
    BYTE data[4096];
};

static void *client_vtbl[1], *stream_vtbl[2];
static struct client the_client;
static struct stream the_stream;
static DWORD client_doc;
static void *object; /* the client's object */

static DWORD CALLBACK ClientCallBack(struct client *c, DWORD code, void *o)
{
    DWORD r = 1;
    in("client CallBack (code, object)", code, (DWORD)o, 0);
    if (code == N_RETRY)
        r = c->retries-- > 0;
    return out("client CallBack", r);
}

static DWORD CALLBACK StreamGet(struct stream *s, void *to, DWORD n)
{
    if (n > s->size - s->at)
        n = s->size - s->at;
    memcpy(to, s->data + s->at, n);
    s->at += n;
    return n;
}

static DWORD CALLBACK StreamPut(struct stream *s, const void *from, DWORD n)
{
    say("  stream Put of %lu bytes at %lu", n, s->at, 0, 0);
    if (n > sizeof s->data - s->at)
        return 0;
    memcpy(s->data + s->at, from, n);
    s->at += n;
    s->size = s->at;
    return n;
}

static void dump(void)
{
    char text[80];
    DWORD i, k;
    for (i = 0; i < the_stream.size && i < 1024; i += 16) {
        text[0] = 0;
        for (k = i; k < i + 16 && k < the_stream.size; k++)
            wsprintfA(text + lstrlenA(text), "%02X ", the_stream.data[k]);
        say("  %04lX: %s", i, (DWORD)text, 0, 0);
    }
}

static void status(void *o)
{
    OLE1("OleQueryReleaseStatus", o);
    OLE1("OleQueryReleaseMethod", o);
    OLE1("OleQueryReleaseError", o);
}

/* Waits until the object has no operation under way, then logs how the
 * last one ended. The polling isn't logged, only its result.
 */
static void wait_release(void *o)
{
    void *f = (void *)GetProcAddress(cli, "OleQueryReleaseStatus");
    DWORD args[ARGS], start = GetTickCount();
    int taken, i;
    for (i = 0; i < ARGS; i++)
        args[i] = 0;
    args[0] = (DWORD)o;
    while (raw_call(f, args, &taken) == BUSY) {
        if (GetTickCount() - start > WAIT_MS) {
            put("TIMEOUT: the object is still busy");
            break;
        }
        pump_for(20);
    }
    put("-- no longer busy");
    status(o);
}

/* Sends the server a command, and handles messages until it's done. */
static int command(DWORD what)
{
    HANDLE e = CreateEventA(NULL, FALSE, FALSE, "OlePrbDone");
    DWORD start = GetTickCount();
    int ok = 1;
    if (ctl->server == NULL) {
        say("no server for command %lu", what, 0, 0, 0);
        CloseHandle(e);
        return 0;
    }
    ResetEvent(e);
    PostMessageA(ctl->server, M_SRV, what, 0);
    while (WaitForSingleObject(e, 0) != WAIT_OBJECT_0) {
        if (GetTickCount() - start > WAIT_MS) {
            say("TIMEOUT: server command %lu", what, 0, 0, 0);
            ok = 0;
            break;
        }
        pump_for(10);
    }
    CloseHandle(e);
    pump_for(500);
    return ok;
}

static void open_client(void)
{
    client_vtbl[0] = (void *)ClientCallBack;
    stream_vtbl[0] = (void *)StreamGet;
    stream_vtbl[1] = (void *)StreamPut;
    the_client.vtbl = client_vtbl;
    the_stream.vtbl = stream_vtbl;
    ole("OleRegisterClientDoc", 4, (DWORD)"OlePrbClient",
        (DWORD)"D:\\CLIENT.DOC", 0, (DWORD)&client_doc, 0, 0, 0, 0, 0, 0);
}

/* Creates an embedded object of `class`, rendered by the library, and
 * waits for it: 1 if there is one.
 */
static int create(const char *class)
{
    DWORD r;
    object = NULL;
    r = ole("OleCreate", 8, (DWORD)EDIT, (DWORD)&the_client, (DWORD)class,
            client_doc, (DWORD)"object1", (DWORD)&object, 1, 0, 0, 0);
    say("   object %08lX", (DWORD)object, 0, 0, 0);
    if (r > WAIT || object == NULL)
        return 0;
    wait_release(object);
    return 1;
}

static void release(void)
{
    if (object == NULL)
        return;
    put("-- release the object");
    if (OLE1("OleRelease", object) == WAIT)
        wait_release(object);
    object = NULL;
}

static void activate(void)
{
    RECT r;
    r.left = r.top = 0;
    r.right = r.bottom = 100;
    if (ole("OleActivate", 6, (DWORD)object, 0, 1, 1, 0, (DWORD)&r, 0, 0,
            0, 0) == WAIT)
        wait_release(object);
}

static void query(void)
{
    LONG type = -1;
    DWORD size = 0;
    DWORD f = 0;
    HANDLE h = NULL;
    int i;
    OLE2("OleQueryType", object, &type);
    say("   type %ld", type, 0, 0, 0);
    OLE2("OleQuerySize", object, &size);
    say("   size %lu", size, 0, 0, 0);
    OLE1("OleQueryOpen", object);
    for (i = 0; i < 8; i++) {
        f = OLE2("OleEnumFormats", object, f) & 0xFFFF;
        if (f == 0)
            break;
    }
    ole("OleGetData", 3, (DWORD)object, native_format, (DWORD)&h, 0, 0, 0,
        0, 0, 0, 0);
    say("   native data %08lX", (DWORD)h, 0, 0, 0);
    if (h)
        look("client", (DWORD)h, 0, 0);
}

/* Starts a server with the linked file open, for the clipboard. */
static int start_server(void)
{
    HANDLE p;
    reset_event("OlePrbServerReady");
    p = start_self("/Embedding " FILE_NAME);
    if (p == NULL)
        return 0;
    CloseHandle(p);
    return wait_event("OlePrbServerReady", "the server");
}

/* What this process sees of the clipboard, before it's used. */
static void look_at_clipboard(void)
{
    UINT f = 0;
    HANDLE h;
    if (!OpenClipboard(NULL)) {
        put("client: OpenClipboard failed");
        return;
    }
    while ((f = EnumClipboardFormats(f)) != 0) {
        h = GetClipboardData(f);
        say("client: clipboard format %04lX, handle %08lX", f, (DWORD)h, 0,
            0);
        if (f == native_format || f == owner_format || f == object_format)
            look("client", (DWORD)h, 0, 0);
    }
    CloseClipboard();
}

static void clipboard_case(DWORD share, int link)
{
    DWORD r;
    ctl->share = share;
    if (!start_server() ||
        !command(link ? SRV_CLIP_LINK : SRV_CLIP_EMBED))
        return;
    look_at_clipboard();
    command(SRV_LOOK);
    object = NULL;
    if (!OpenClipboard(NULL)) {
        put("client: OpenClipboard failed");
        return;
    }
    if (link) {
        ole("OleQueryLinkFromClip", 3, (DWORD)EDIT, 1, 0, 0, 0, 0, 0, 0, 0,
            0);
        r = ole("OleCreateLinkFromClip", 7, (DWORD)EDIT, (DWORD)&the_client,
                client_doc, (DWORD)"object1", (DWORD)&object, 1, 0, 0, 0,
                0);
    } else {
        ole("OleQueryCreateFromClip", 3, (DWORD)EDIT, 1, 0, 0, 0, 0, 0, 0,
            0, 0);
        r = ole("OleCreateFromClip", 7, (DWORD)EDIT, (DWORD)&the_client,
                client_doc, (DWORD)"object1", (DWORD)&object, 1, 0, 0, 0,
                0);
    }
    CloseClipboard();
    say("   object %08lX", (DWORD)object, 0, 0, 0);
    if (r <= WAIT && object) {
        wait_release(object);
        query();
        release();
    }
}

static void stream_case(void)
{
    if (!create("OlePrbOne"))
        return;
    command(SRV_CHANGED);
    command(SRV_CLOSED);
    the_stream.at = the_stream.size = 0;
    OLE2("OleSaveToStream", object, &the_stream);
    dump();
    release();
    end_server();
    put("-- load it again");
    the_stream.at = 0;
    object = NULL;
    if (ole("OleLoadFromStream", 6, (DWORD)&the_stream, (DWORD)EDIT,
            (DWORD)&the_client, client_doc, (DWORD)"object1",
            (DWORD)&object, 0, 0, 0, 0) > WAIT || object == NULL)
        return;
    say("   object %08lX", (DWORD)object, 0, 0, 0);
    wait_release(object);
    query();
    activate();
    release();
}

static void link_case(void)
{
    DWORD r;
    object = NULL;
    r = ole("OleCreateLinkFromFile", 10, (DWORD)EDIT, (DWORD)&the_client,
            (DWORD)"OlePrbOne", (DWORD)FILE_NAME, (DWORD)"item1",
            client_doc, (DWORD)"object1", (DWORD)&object, 1, 0);
    say("   object %08lX", (DWORD)object, 0, 0, 0);
    if (r > WAIT || object == NULL)
        return;
    wait_release(object);
    query();
    put("-- activate, then update");
    activate();
    if (OLE1("OleUpdate", object) == WAIT)
        wait_release(object);
    put("-- the server revokes its document while the client is linked");
    command(SRV_REVOKE_DOC);
    status(object);
    release();
}

static void blocked_case(void)
{
    DWORD r;
    int i;
    if (!create("OlePrbOne"))
        return;
    the_client.retries = 3;
    command(SRV_BLOCK);
    put("-- activate while the server is blocked");
    r = ole("OleActivate", 6, (DWORD)object, 0, 1, 1, 0, 0, 0, 0, 0, 0);
    status(object);
    pump_for(500);
    for (i = 0; i < 6; i++) {
        say("-- unblock %d", i + 1, 0, 0, 0);
        command(SRV_UNBLOCK);
    }
    if (r == WAIT)
        wait_release(object);
    release();
}

static void busy_case(void)
{
    DWORD r;
    if (!create("OlePrbOne"))
        return;
    the_client.retries = 3;
    ctl->mode = MODE_BUSY;
    r = ole("OleActivate", 6, (DWORD)object, 0, 1, 1, 0, 0, 0, 0, 0, 0);
    put("-- a second call while the object is busy");
    ole("OleActivate", 6, (DWORD)object, 0, 1, 1, 0, 0, 0, 0, 0, 0);
    status(object);
    if (r == WAIT)
        wait_release(object);
    ctl->mode = MODE_OK;
    release();
}

static void handler_case(const char *key)
{
    say("-- handler under the key \"%s\"", (DWORD)key, 0, 0, 0);
    register_handler(key, 1);
    if (create("OlePrbTwo")) {
        query();
        command(SRV_CLOSED);
        the_stream.at = the_stream.size = 0;
        OLE2("OleSaveToStream", object, &the_stream);
        release();
        end_server();
        put("-- load it again, through the handler");
        the_stream.at = 0;
        object = NULL;
        if (ole("OleLoadFromStream", 6, (DWORD)&the_stream, (DWORD)EDIT,
                (DWORD)&the_client, client_doc, (DWORD)"object1",
                (DWORD)&object, 0, 0, 0, 0) <= WAIT && object) {
            wait_release(object);
            release();
        }
    }
    say("   HNDLRPRB.DLL at %08lX", (DWORD)GetModuleHandleA("HNDLRPRB.DLL"),
        0, 0, 0);
    register_handler(key, 0);
}

int run_client_case(int n)
{
    load_libraries();
    ctl->seq++;
    ctl->mode = MODE_OK;
    ctl->share = 0;
    say("== case E %d", n, 0, 0, 0);
    open_client();
    switch (n) {
    case 0:
        put("E1 and E2: create, change, save, close");
        if (create("OlePrbOne")) {
            query();
            put("-- activate it again");
            activate();
            command(SRV_CHANGED);
            command(SRV_SAVED);
            command(SRV_CLOSED);
            status(object);
            release();
        }
        break;
    case 1:
        put("E3: save to a stream and load");
        stream_case();
        break;
    case 2:
        put("E4: a link to a file");
        link_case();
        break;
    case 3:
        put("E5: a blocked server");
        blocked_case();
        break;
    case 4:
        put("E6 and E9: a server that is busy, calls on a busy object");
        busy_case();
        break;
    case 5:
        put("E7: an embedded object from the clipboard, no DDESHARE");
        clipboard_case(0, 0);
        break;
    case 6:
        put("E7: an embedded object from the clipboard, DDESHARE");
        clipboard_case(GMEM_DDESHARE, 0);
        break;
    case 7:
        put("E7: a link from the clipboard, DDESHARE");
        clipboard_case(GMEM_DDESHARE, 1);
        break;
    case 8:
        put("E8: a handler, key \"handler\"");
        handler_case("handler");
        break;
    case 9:
        put("E8: a handler, key \"handler32\"");
        handler_case("handler32");
        break;
    case 10:
        put("E2: OleRevokeObject with the client GetObject gave");
        if (create("OlePrbOne")) {
            command(SRV_REVOKE_OBJECT);
            status(object);
            release();
        }
        break;
    }
    put("-- revoke the client's document");
    OLE1("OleRevokeClientDoc", client_doc);
    pump_for(500);
    put("== case end");
    return 0;
}
