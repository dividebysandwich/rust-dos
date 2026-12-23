/* What Windows' 16-bit OLESVR.DLL, the OLE 1 server library, does for a
 * server that no client talks to: its exports, registering a server and
 * its documents, blocking and unblocking the server, handle 0, and
 * revoking them with the Release callbacks that this makes. Appends to
 * C:\PRB\OLESVR.TXT, each line with the file closed after it. */
#include <windows.h>
#include <shellapi.h>
#include <ole.h>
#include <stdarg.h>
#include <stdio.h>
#include <string.h>

typedef struct {
    LPOLESERVERVTBL lpvtbl;
    char letter;
} SERVER;
typedef struct {
    LPOLESERVERDOCVTBL lpvtbl;
    char letter;
} DOCUMENT;

#define CLASS_SERVER "RdOleTest\\protocol\\StdFileEditing\\server"

static OLESERVERVTBL server_table;
static OLESERVERDOCVTBL document_table;
static SERVER server = {&server_table, 'S'}, second = {&server_table, 'T'};
static DOCUMENT one = {&document_table, 'D'}, two = {&document_table, 'E'},
                third = {&document_table, 'F'};
static OLESTATUS release_gives = OLE_OK;
static LHSERVER revoke_in_release;

static void say(const char *format, ...)
{
    static char line[200];
    va_list args;
    HFILE f = _lopen("C:\\PRB\\OLESVR.TXT", OF_WRITE);

    if (f == HFILE_ERROR)
        f = _lcreat("C:\\PRB\\OLESVR.TXT", 0);
    va_start(args, format);
    vsprintf(line, format, args);
    va_end(args);
    _llseek(f, 0, 2);
    _lwrite(f, line, strlen(line));
    _lwrite(f, "\r\n", 2);
    _lclose(f);
}

/* Release is the sixth callback of both tables, and both objects start
 * with the pointer to their table. */
OLESTATUS FAR PASCAL __export Released(SERVER FAR *object)
{
    LHSERVER h = revoke_in_release;
    say("  Release %c", object->letter);
    if (h) {
        revoke_in_release = 0;
        say("  OleRevokeServer in it = %d", OleRevokeServer(h));
    }
    return release_gives;
}

/* Any other callback, which nobody should call here. */
OLESTATUS FAR PASCAL __export Other(SERVER FAR *object)
{
    say("  another callback %c", object->letter);
    return OLE_OK;
}

static LHSERVER reg(const char *class_name, SERVER *object, int use,
                    HINSTANCE inst)
{
    LHSERVER h = 0x12345678;
    OLESTATUS s = OleRegisterServer(class_name, (LPOLESERVER)object, &h, inst,
                                    use);
    say("OleRegisterServer(%s, %c, use %d) = %d, handle %s", class_name,
        object->letter, use, s,
        h == 0x12345678 ? "left alone" : h ? "written" : "0");
    return h;
}

static LHSERVERDOC doc(LHSERVER h, const char *name, DOCUMENT *object)
{
    LHSERVERDOC d = 0x12345678;
    OLESTATUS s = OleRegisterServerDoc(h, name, (LPOLESERVERDOC)object, &d);
    say("OleRegisterServerDoc(%s, %s, %c) = %d, handle %s", h ? "server" : "0",
        name, object->letter, s,
        d == 0x12345678 ? "left alone" : d ? "written" : "0");
    return d;
}

static void unblock(LHSERVER h, BOOL before)
{
    BOOL flag = before;
    OLESTATUS s = OleUnblockServer(h, &flag);
    say("OleUnblockServer(%s) = %d, flag %d to %d", h ? "server" : "0", s,
        before, flag);
}

/* Which registry entries a class needs: `key` under its key, and its
 * value. The server that registers is revoked again. */
static void needs(const char *name, const char *key, const char *value,
                  HINSTANCE inst)
{
    char path[100];
    LONG set;
    LHSERVER h;

    sprintf(path, "%s%s", name, key);
    set = RegSetValue(HKEY_CLASSES_ROOT, path, REG_SZ, value, strlen(value));
    say("%s = \"%s\" (%ld)", path, value, set);
    h = reg(name, &server, OLE_SERVER_MULTI, inst);
    if (h != 0x12345678)
        say("  revoked = %d", OleRevokeServer(h));
    RegDeleteKey(HKEY_CLASSES_ROOT, name);
}

/* As OLESVRR.EXE, a copy: a document whose Release revokes its server. */
static void nested(HINSTANCE inst)
{
    LHSERVER h = reg("RdOleTest", &server, OLE_SERVER_MULTI, inst);
    LHSERVERDOC d = doc(h, "five.doc", &one), d2 = doc(h, "six.doc", &two);

    say("OleRevokeServerDoc(five.doc), whose Release revokes the server:");
    revoke_in_release = h;
    say("  = %d", OleRevokeServerDoc(d));
    say("OleSavedServerDoc of six.doc = %d", OleSavedServerDoc(d2));
    RegDeleteKey(HKEY_CLASSES_ROOT, "RdOleTest");
    say("done");
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    static const char *names[] = {
        "WEP", "OleRegisterServer", "OleRevokeServer", "OleBlockServer",
        "OleUnblockServer", "OleRegisterServerDoc", "OleRevokeServerDoc",
        "OleRenameServerDoc", "OleRevertServerDoc", "OleSavedServerDoc",
        "OleRevokeObject", "OleQueryServerVersion"};
    HMODULE module = GetModuleHandle("OLESVR");
    LHSERVER h, h2;
    LHSERVERDOC d, d2, d3;
    DWORD FAR *p;
    DWORD other, released;
    WORD i, n;
    static char path[144];

    say("version=%08lX", GetVersion());
    for (i = 0; i < sizeof names / sizeof *names; i++) {
        FARPROC at = GetProcAddress(module, names[i]);
        for (n = 1; at && n < 64; n++)
            if (GetProcAddress(module, MAKEINTRESOURCE(n)) == at)
                break;
        say("%s: ordinal %d", names[i], at ? n : 0);
    }
    for (n = 1; n < 64; n++)
        if (GetProcAddress(module, MAKEINTRESOURCE(n)))
            say("ordinal %u is there", n);
    say("OleQueryServerVersion() = %08lX", OleQueryServerVersion());

    /* The library calls these with its own data segment: the instance
     * thunks load this program's. */
    other = (DWORD)MakeProcInstance((FARPROC)Other, inst);
    released = (DWORD)MakeProcInstance((FARPROC)Released, inst);
    for (p = (DWORD FAR *)&server_table;
         p < (DWORD FAR *)(&server_table + 1); p++)
        *p = other;
    for (p = (DWORD FAR *)&document_table;
         p < (DWORD FAR *)(&document_table + 1); p++)
        *p = other;
    ((DWORD FAR *)&server_table)[5] = released;
    ((DWORD FAR *)&document_table)[5] = released;

    GetModuleFileName(inst, path, sizeof path);
    if (strstr(path, "SVRR")) {
        RegSetValue(HKEY_CLASSES_ROOT, CLASS_SERVER, REG_SZ, "olesvr16.exe",
                    12);
        nested(inst);
        return 0;
    }
    needs("RdOleA", "", "x", inst);
    needs("RdOleB", "\\protocol", "", inst);
    needs("RdOleC", "\\protocol\\StdFileEditing", "", inst);
    needs("RdOleD", "\\protocol\\StdFileEditing\\server", "", inst);
    needs("RdOleE", "\\protocol\\StdFileEditing\\server", "olesvr16.exe",
          inst);
    needs("RdOleH", "\\protocol\\StdFileEditing\\server",
          "c:\\nowhere\\nofile.exe", inst);
    needs("RdOleF", "\\protocol\\StdExecute\\server", "olesvr16.exe", inst);
    needs("RdOleG", "\\protocol\\StdFileEditing\\verb\\0", "Edit", inst);
    RegSetValue(HKEY_CLASSES_ROOT, CLASS_SERVER, REG_SZ, "olesvr16.exe", 12);
    reg("RdOleNotThere", &server, OLE_SERVER_MULTI, inst);
    h = reg("RdOleTest", &server, OLE_SERVER_MULTI, inst);
    h2 = reg("RdOleTest", &second, OLE_SERVER_SINGLE, inst);
    say("the two handles are %s", h == h2 ? "the same" : "different");

    say("OleBlockServer = %d", OleBlockServer(h));
    say("OleBlockServer again = %d", OleBlockServer(h));
    unblock(h, 7);
    unblock(h, 7);
    say("OleBlockServer after it = %d", OleBlockServer(h));
    unblock(h, 7);

    d = doc(h, "one.doc", &one);
    d2 = doc(h, "two.doc", &two);
    d3 = doc(h, "third.doc", &third);
    say("OleRenameServerDoc = %d", OleRenameServerDoc(d, "three.doc"));
    say("OleRevertServerDoc = %d", OleRevertServerDoc(d));
    say("OleSavedServerDoc = %d", OleSavedServerDoc(d));

    say("handle 0:");
    doc(0, "one.doc", &one);
    unblock(0, 7);
    say("OleBlockServer(0) = %d", OleBlockServer(0));
    say("OleRenameServerDoc(0) = %d", OleRenameServerDoc(0, "x"));
    say("OleRevertServerDoc(0) = %d", OleRevertServerDoc(0));
    say("OleSavedServerDoc(0) = %d", OleSavedServerDoc(0));
    say("OleRevokeServerDoc(0) = %d", OleRevokeServerDoc(0));
    say("OleRevokeServer(0) = %d", OleRevokeServer(0));

    say("OleRevokeServerDoc(one.doc):");
    say("  = %d", OleRevokeServerDoc(d));
    say("the same handle again:");
    say("  = %d", OleRevokeServerDoc(d));
    say("OleSavedServerDoc of it = %d", OleSavedServerDoc(d));
    release_gives = OLE_ERROR_GENERIC;
    d = doc(h, "four.doc", &one);
    say("OleRevokeServerDoc(four.doc), Release gives 19:");
    say("  = %d", OleRevokeServerDoc(d));
    say("OleRevokeServer, with two.doc and third.doc, Release gives 19:");
    say("  = %d", OleRevokeServer(h));
    say("OleSavedServerDoc of two.doc = %d", OleSavedServerDoc(d2));
    say("OleSavedServerDoc of third.doc = %d", OleSavedServerDoc(d3));
    release_gives = OLE_OK;
    say("OleRevokeServer of a server without documents:");
    say("  = %d", OleRevokeServer(h2));
    RegDeleteKey(HKEY_CLASSES_ROOT, "RdOleTest");
    say("done");
    return 0;
}
