/* What Windows 98 SE's own MSXML (MSXML.DLL of Internet Explorer 5)
 * does for a program that uses its DOM through the vtables, as
 * Etherlords does: the classes and ProgIDs it registers, a new
 * document's properties, loadXML and load of good and bad XML, the
 * parse error's fields, whitespace, nodes, attributes, node lists,
 * selectNodes and getElementsByTagName, get_xml, and the HRESULTs.
 *
 * It writes its log to MSX.TXT in the current folder. When the folder
 * has a file named REG3, it first registers MSXML 3
 * (C:\WINDOWS\SYSTEM\MSXML3.DLL, put there for the run) with
 * regsvr32, as a game's setup does, and then logs only the
 * registrations and which DLL serves Microsoft.XMLDOM. WIN.INI's run=
 * line, which starts it, takes no arguments. */
#define COBJMACROS
#define NONAMELESSUNION
#include <windows.h>
#include <ole2.h>
#include <oleauto.h>
#include <msxml.h>
#include <stdio.h>
#include <string.h>

static FILE *out;

static const GUID CLSID_DOMDoc = {0x2933BF90, 0x7B36, 0x11D2,
                                  {0xB2, 0x0E, 0x00, 0xC0, 0x4F, 0x98, 0x3E, 0x60}};
static const GUID IID_Doc2 = {0x2933BF95, 0x7B36, 0x11D2,
                              {0xB2, 0x0E, 0x00, 0xC0, 0x4F, 0x98, 0x3E, 0x60}};
static const GUID IID_PersistStreamInit = {0x7FD52380, 0x4E07, 0x101B,
                                           {0xAE, 0x2D, 0x08, 0x00, 0x2B, 0x2E, 0xC7, 0x13}};
static const GUID IID_ObjectSafety = {0xCB5BDC81, 0x93C1, 0x11CF,
                                      {0x8F, 0x20, 0x00, 0x80, 0x5F, 0x2C, 0xD0, 0x64}};

static void guid_text(const GUID *g, char *buf)
{
    sprintf(buf, "{%08lX-%04X-%04X-%02X%02X-%02X%02X%02X%02X%02X%02X}", g->Data1, g->Data2,
            g->Data3, g->Data4[0], g->Data4[1], g->Data4[2], g->Data4[3], g->Data4[4],
            g->Data4[5], g->Data4[6], g->Data4[7]);
}

/* A BSTR made from ASCII text. */
static BSTR B(const char *s)
{
    int n = strlen(s), i;
    BSTR b = SysAllocStringLen(NULL, n);
    for (i = 0; i < n; i++)
        b[i] = (unsigned char)s[i];
    return b;
}

/* Print a wide string quoted, with \r, \n, \t and other characters as
 * escapes. */
static void put_wide(const WCHAR *s, int n)
{
    int i;
    fputc('"', out);
    for (i = 0; i < n; i++) {
        unsigned c = s[i];
        if (c == '\r')
            fputs("\\r", out);
        else if (c == '\n')
            fputs("\\n", out);
        else if (c == '\t')
            fputs("\\t", out);
        else if (c == '"' || c == '\\')
            fprintf(out, "\\%c", c);
        else if (c < 32 || c > 126)
            fprintf(out, "\\u%04X", c);
        else
            fputc(c, out);
    }
    fputc('"', out);
}

static void put_bstr(BSTR b)
{
    if (b == NULL)
        fputs("(null)", out);
    else
        put_wide(b, SysStringLen(b));
}

static void put_variant(VARIANT *v)
{
    fprintf(out, "vt %u ", V_VT(v));
    switch (V_VT(v)) {
    case VT_BSTR:
        put_bstr(V_BSTR(v));
        break;
    case VT_I4:
        fprintf(out, "%ld", V_I4(v));
        break;
    case VT_BOOL:
        fprintf(out, "%d", V_BOOL(v));
        break;
    case VT_DISPATCH:
    case VT_UNKNOWN:
        fprintf(out, "%s", V_DISPATCH(v) ? "object" : "null object");
        break;
    default:
        break;
    }
}

/* The log's line for a call that gives a BSTR. */
#define LOG_BSTR(label, call)                                                                  \
    do {                                                                                       \
        BSTR s_ = (BSTR)0x1234;                                                                \
        HRESULT hr_ = (call);                                                                  \
        fprintf(out, "%s: hr %08lX ", label, hr_);                                             \
        if (s_ == (BSTR)0x1234)                                                                \
            fputs("(untouched)", out);                                                         \
        else                                                                                   \
            put_bstr(s_);                                                                      \
        fputc('\n', out);                                                                      \
        if (s_ != (BSTR)0x1234)                                                                \
            SysFreeString(s_);                                                                 \
    } while (0)

#define LOG_LONG(label, call)                                                                  \
    do {                                                                                       \
        long l_ = 0x55AA55AA;                                                                  \
        HRESULT hr_ = (call);                                                                  \
        fprintf(out, "%s: hr %08lX %ld\n", label, hr_, l_);                                    \
    } while (0)

#define LOG_BOOL(label, call)                                                                  \
    do {                                                                                       \
        VARIANT_BOOL b_ = 0x55;                                                                \
        HRESULT hr_ = (call);                                                                  \
        fprintf(out, "%s: hr %08lX %d\n", label, hr_, b_);                                     \
    } while (0)

#define LOG_VARIANT(label, call)                                                               \
    do {                                                                                       \
        VARIANT v_;                                                                            \
        HRESULT hr_;                                                                           \
        VariantInit(&v_);                                                                      \
        V_VT(&v_) = 0x55;                                                                      \
        hr_ = (call);                                                                          \
        fprintf(out, "%s: hr %08lX ", label, hr_);                                             \
        put_variant(&v_);                                                                      \
        fputc('\n', out);                                                                      \
        if (V_VT(&v_) != 0x55)                                                                 \
            VariantClear(&v_);                                                                 \
    } while (0)

/* A call that gives an interface: its HRESULT and whether the pointer
 * is NULL, untouched or an object. The object stays in *p. */
static void log_ptr(const char *label, HRESULT hr, void *p)
{
    fprintf(out, "%s: hr %08lX %s\n", label, hr,
            p == (void *)0x1234 ? "(untouched)" : p ? "object" : "NULL");
}

static const char *type_names[] = {"invalid", "element", "attribute", "text", "cdata",
                                   "entityref", "entity", "pi", "comment", "document",
                                   "doctype", "fragment", "notation"};

/* One line for a node: its name, type, value and text. */
static void describe(const char *label, IXMLDOMNode *n)
{
    BSTR name = NULL, text = NULL, ts = NULL;
    DOMNodeType type = 0;
    VARIANT value;
    HRESULT hn, ht, hv, hx, hs;
    VariantInit(&value);
    hn = IXMLDOMNode_get_nodeName(n, &name);
    ht = IXMLDOMNode_get_nodeType(n, &type);
    hv = IXMLDOMNode_get_nodeValue(n, &value);
    hx = IXMLDOMNode_get_text(n, &text);
    hs = IXMLDOMNode_get_nodeTypeString(n, &ts);
    fprintf(out, "%s: name %08lX ", label, hn);
    put_bstr(name);
    fprintf(out, " type %08lX %d (%s) value %08lX ", ht, type,
            type >= 0 && type <= 12 ? type_names[type] : "?", hv);
    put_variant(&value);
    fprintf(out, " text %08lX ", hx);
    put_bstr(text);
    fprintf(out, " typestring %08lX ", hs);
    put_bstr(ts);
    fputc('\n', out);
    SysFreeString(name);
    SysFreeString(text);
    SysFreeString(ts);
    VariantClear(&value);
}

/* The children of `n`, one line each, and the list's out-of-range
 * items. */
static void children(const char *label, IXMLDOMNode *n)
{
    IXMLDOMNodeList *list = (IXMLDOMNodeList *)0x1234;
    HRESULT hr = IXMLDOMNode_get_childNodes(n, &list);
    long len = -1, i;
    char buf[80];
    log_ptr(label, hr, list);
    if (FAILED(hr) || list == NULL || list == (void *)0x1234)
        return;
    hr = IXMLDOMNodeList_get_length(list, &len);
    fprintf(out, "%s length: hr %08lX %ld\n", label, hr, len);
    for (i = 0; i < len; i++) {
        IXMLDOMNode *c = NULL;
        hr = IXMLDOMNodeList_get_item(list, i, &c);
        sprintf(buf, "%s[%ld] hr %08lX", label, i, hr);
        if (c) {
            describe(buf, c);
            IXMLDOMNode_Release(c);
        } else
            fprintf(out, "%s NULL\n", buf);
    }
    {
        IXMLDOMNode *c = (IXMLDOMNode *)0x1234;
        hr = IXMLDOMNodeList_get_item(list, len, &c);
        sprintf(buf, "%s item(length)", label);
        log_ptr(buf, hr, c);
        if (c && c != (void *)0x1234)
            IXMLDOMNode_Release(c);
        c = (IXMLDOMNode *)0x1234;
        hr = IXMLDOMNodeList_get_item(list, -1, &c);
        sprintf(buf, "%s item(-1)", label);
        log_ptr(buf, hr, c);
        if (c && c != (void *)0x1234)
            IXMLDOMNode_Release(c);
    }
    {
        IXMLDOMNode *c = (IXMLDOMNode *)0x1234;
        long count = 0;
        while ((hr = IXMLDOMNodeList_nextNode(list, &c)) == S_OK && c) {
            count++;
            IXMLDOMNode_Release(c);
            c = (IXMLDOMNode *)0x1234;
        }
        fprintf(out, "%s nextNode: %ld nodes, then hr %08lX %s\n", label, count, hr,
                c == (void *)0x1234 ? "(untouched)" : c ? "object" : "NULL");
        hr = IXMLDOMNodeList_reset(list);
        fprintf(out, "%s reset: hr %08lX\n", label, hr);
    }
    IXMLDOMNodeList_Release(list);
}

static void parse_error(const char *label, IXMLDOMDocument *doc)
{
    IXMLDOMParseError *e = (IXMLDOMParseError *)0x1234;
    HRESULT hr = IXMLDOMDocument_get_parseError(doc, &e);
    char buf[80];
    log_ptr(label, hr, e);
    if (FAILED(hr) || e == NULL || e == (void *)0x1234)
        return;
    sprintf(buf, "%s errorCode", label);
    LOG_LONG(buf, IXMLDOMParseError_get_errorCode(e, &l_));
    sprintf(buf, "%s reason", label);
    LOG_BSTR(buf, IXMLDOMParseError_get_reason(e, &s_));
    sprintf(buf, "%s line", label);
    LOG_LONG(buf, IXMLDOMParseError_get_line(e, &l_));
    sprintf(buf, "%s linepos", label);
    LOG_LONG(buf, IXMLDOMParseError_get_linepos(e, &l_));
    sprintf(buf, "%s filepos", label);
    LOG_LONG(buf, IXMLDOMParseError_get_filepos(e, &l_));
    sprintf(buf, "%s srcText", label);
    LOG_BSTR(buf, IXMLDOMParseError_get_srcText(e, &s_));
    sprintf(buf, "%s url", label);
    LOG_BSTR(buf, IXMLDOMParseError_get_url(e, &s_));
    IXMLDOMParseError_Release(e);
}

static IXMLDOMDocument *new_doc(void)
{
    IXMLDOMDocument *doc = NULL;
    HRESULT hr = CoCreateInstance(&CLSID_DOMDoc, NULL, CLSCTX_INPROC_SERVER,
                                  &IID_IXMLDOMDocument, (void **)&doc);
    if (FAILED(hr)) {
        fprintf(out, "CoCreateInstance: hr %08lX\n", hr);
        return NULL;
    }
    return doc;
}

/* The document element, or NULL. */
static IXMLDOMElement *root_of(IXMLDOMDocument *doc)
{
    IXMLDOMElement *e = NULL;
    IXMLDOMDocument_get_documentElement(doc, &e);
    return e;
}

static void load_text(const char *label, IXMLDOMDocument *doc, const char *xml)
{
    BSTR b = B(xml);
    VARIANT_BOOL ok = 0x55;
    HRESULT hr = IXMLDOMDocument_loadXML(doc, b, &ok);
    fprintf(out, "%s loadXML: hr %08lX %d\n", label, hr, ok);
    SysFreeString(b);
}

/* A bad document: loadXML's result, the parse error, and what is left
 * of the document. */
static void bad(const char *label, const char *xml)
{
    IXMLDOMDocument *doc = new_doc();
    IXMLDOMElement *e = (IXMLDOMElement *)0x1234;
    char buf[80];
    HRESULT hr;
    if (!doc)
        return;
    fprintf(out, "-- %s: ", label);
    put_wide(B(xml), strlen(xml));
    fputc('\n', out);
    load_text(label, doc, "<old><kept/></old>");
    load_text(label, doc, xml);
    parse_error(label, doc);
    hr = IXMLDOMDocument_get_documentElement(doc, &e);
    sprintf(buf, "%s documentElement", label);
    log_ptr(buf, hr, e);
    if (e && e != (void *)0x1234)
        IXMLDOMElement_Release(e);
    sprintf(buf, "%s xml", label);
    LOG_BSTR(buf, IXMLDOMDocument_get_xml(doc, &s_));
    IXMLDOMDocument_Release(doc);
}

static void select_log(const char *label, IXMLDOMNode *n, const char *pattern)
{
    IXMLDOMNodeList *list = (IXMLDOMNodeList *)0x1234;
    IXMLDOMNode *one = (IXMLDOMNode *)0x1234;
    BSTR p = B(pattern);
    long len = -1, i;
    HRESULT hr = IXMLDOMNode_selectNodes(n, p, &list);
    fprintf(out, "%s selectNodes(%s): hr %08lX %s", label, pattern, hr,
            list == (void *)0x1234 ? "(untouched)" : list ? "list" : "NULL");
    if (SUCCEEDED(hr) && list && list != (void *)0x1234) {
        IXMLDOMNodeList_get_length(list, &len);
        fprintf(out, " length %ld:", len);
        for (i = 0; i < len; i++) {
            IXMLDOMNode *c = NULL;
            BSTR name = NULL;
            IXMLDOMNodeList_get_item(list, i, &c);
            if (c) {
                IXMLDOMNode_get_nodeName(c, &name);
                fputc(' ', out);
                put_bstr(name);
                SysFreeString(name);
                IXMLDOMNode_Release(c);
            }
        }
        IXMLDOMNodeList_Release(list);
    }
    fputc('\n', out);
    hr = IXMLDOMNode_selectSingleNode(n, p, &one);
    fprintf(out, "%s selectSingleNode(%s): hr %08lX ", label, pattern, hr);
    if (one && one != (void *)0x1234) {
        BSTR name = NULL;
        IXMLDOMNode_get_nodeName(one, &name);
        put_bstr(name);
        SysFreeString(name);
        IXMLDOMNode_Release(one);
    } else
        fputs(one ? "(untouched)" : "NULL", out);
    fputc('\n', out);
    SysFreeString(p);
}

/* The registry's keys under `root\path`, with their values, to `depth`
 * levels. */
static void dump_key(HKEY root, const char *path, int depth)
{
    HKEY k;
    DWORD i;
    char name[260], sub[600];
    BYTE data[600];
    if (RegOpenKeyEx(root, path, 0, KEY_READ, &k) != ERROR_SUCCESS)
        return;
    fprintf(out, "reg [%s]\n", path);
    for (i = 0;; i++) {
        DWORD nl = sizeof(name), dl = sizeof(data) - 2, type;
        if (RegEnumValue(k, i, name, &nl, NULL, &type, data, &dl) != ERROR_SUCCESS)
            break;
        data[dl] = 0;
        if (type == REG_SZ || type == REG_EXPAND_SZ)
            fprintf(out, "reg   \"%s\"=\"%s\"\n", nl ? name : "@", data);
        else if (type == REG_DWORD)
            fprintf(out, "reg   \"%s\"=dword:%08lX\n", nl ? name : "@", *(DWORD *)data);
        else
            fprintf(out, "reg   \"%s\"=type %lu, %lu bytes\n", nl ? name : "@", type, dl);
    }
    for (i = 0; depth > 0; i++) {
        if (RegEnumKey(k, i, name, sizeof(name)) != ERROR_SUCCESS)
            break;
        sprintf(sub, "%s\\%s", path, name);
        dump_key(root, sub, depth - 1);
    }
    RegCloseKey(k);
}

/* The default value of HKCR\path, or "" */
static void class_value(const char *path, char *buf, LONG size)
{
    buf[0] = 0;
    if (RegQueryValue(HKEY_CLASSES_ROOT, path, buf, &size) != ERROR_SUCCESS)
        buf[0] = 0;
}

static char clsids[64][40];
static int n_clsids;

/* Every class whose InprocServer32 names an MSXML DLL, and the
 * ProgIDs that name those classes. */
static void registrations(void)
{
    HKEY k;
    DWORD i;
    char name[260], path[400], value[400];
    int j;
    n_clsids = 0;
    if (RegOpenKeyEx(HKEY_CLASSES_ROOT, "CLSID", 0, KEY_READ, &k) == ERROR_SUCCESS) {
        for (i = 0; RegEnumKey(k, i, name, sizeof(name)) == ERROR_SUCCESS; i++) {
            sprintf(path, "CLSID\\%s\\InprocServer32", name);
            class_value(path, value, sizeof(value));
            strupr(value);
            if (strstr(value, "MSXML") && n_clsids < 64) {
                strcpy(clsids[n_clsids++], name);
                sprintf(path, "CLSID\\%s", name);
                dump_key(HKEY_CLASSES_ROOT, path, 3);
            }
        }
        RegCloseKey(k);
    }
    for (i = 0; RegEnumKey(HKEY_CLASSES_ROOT, i, name, sizeof(name)) == ERROR_SUCCESS; i++) {
        if (name[0] == '.' || !stricmp(name, "CLSID") || !stricmp(name, "Interface"))
            continue;
        sprintf(path, "%s\\CLSID", name);
        class_value(path, value, sizeof(value));
        for (j = 0; j < n_clsids; j++)
            if (value[0] && !stricmp(value, clsids[j]))
                dump_key(HKEY_CLASSES_ROOT, name, 3);
    }
    dump_key(HKEY_CLASSES_ROOT, "TypeLib\\{D63E0CE2-A0A2-11D0-9C02-00C04FC99C8E}", 4);
}

static void prog_id(const char *name)
{
    WCHAR w[100];
    CLSID c;
    char g[60];
    HRESULT hr;
    MultiByteToWideChar(CP_ACP, 0, name, -1, w, 100);
    memset(&c, 0x55, sizeof(c));
    hr = CLSIDFromProgID(w, &c);
    guid_text(&c, g);
    fprintf(out, "CLSIDFromProgID(%s): hr %08lX %s\n", name, hr, g);
}

/* Which DLL made Microsoft.XMLDOM's object. */
static void server(void)
{
    IXMLDOMDocument *doc = NULL;
    CLSID c;
    HRESULT hr = CLSIDFromProgID(L"Microsoft.XMLDOM", &c);
    if (SUCCEEDED(hr))
        hr = CoCreateInstance(&c, NULL, CLSCTX_INPROC_SERVER, &IID_IXMLDOMDocument,
                              (void **)&doc);
    fprintf(out, "Microsoft.XMLDOM made: hr %08lX; MSXML.DLL %s, MSXML3.DLL %s\n", hr,
            GetModuleHandle("MSXML.DLL") ? "loaded" : "not loaded",
            GetModuleHandle("MSXML3.DLL") ? "loaded" : "not loaded");
    if (doc) {
        VARIANT_BOOL ok = 0;
        BSTR b = B("<a> x </a>");
        IXMLDOMDocument_loadXML(doc, b, &ok);
        LOG_BSTR("its text of <a> x </a>", IXMLDOMDocument_get_text(doc, &s_));
        SysFreeString(b);
        IXMLDOMDocument_Release(doc);
    }
}

static void query(IUnknown *u, const char *label, const GUID *iid)
{
    void *p = (void *)0x1234;
    HRESULT hr = IUnknown_QueryInterface(u, iid, &p);
    fprintf(out, "QueryInterface(%s): hr %08lX %s%s\n", label, hr,
            p == (void *)0x1234 ? "(untouched)" : p ? "object" : "NULL",
            p == (void *)u ? ", the same pointer" : "");
    if (SUCCEEDED(hr) && p && p != (void *)0x1234)
        IUnknown_Release((IUnknown *)p);
}

static void dispids(IDispatch *d, const char *label, const char *const *names)
{
    int i;
    for (i = 0; names[i]; i++) {
        WCHAR w[60];
        LPOLESTR p = w;
        DISPID id = 0x55AA;
        HRESULT hr;
        MultiByteToWideChar(CP_ACP, 0, names[i], -1, w, 60);
        hr = IDispatch_GetIDsOfNames(d, &IID_NULL, &p, 1, 0, &id);
        fprintf(out, "%s GetIDsOfNames(%s): hr %08lX %ld\n", label, names[i], hr, id);
    }
}

static const char *const doc_names[] = {
    "nodeName", "nodeValue", "nodeType", "parentNode", "childNodes", "firstChild",
    "lastChild", "previousSibling", "nextSibling", "attributes", "insertBefore",
    "replaceChild", "removeChild", "appendChild", "hasChildNodes", "ownerDocument",
    "cloneNode", "nodeTypeString", "text", "specified", "definition", "nodeTypedValue",
    "dataType", "xml", "transformNode", "selectNodes", "selectSingleNode", "parsed",
    "namespaceURI", "prefix", "baseName", "transformNodeToObject", "doctype",
    "implementation", "documentElement", "createElement", "createDocumentFragment",
    "createTextNode", "createComment", "createCDATASection", "createProcessingInstruction",
    "createAttribute", "createEntityReference", "getElementsByTagName", "createNode",
    "nodeFromID", "load", "readyState", "parseError", "url", "async", "abort", "loadXML",
    "save", "validateOnParse", "resolveExternals", "preserveWhiteSpace",
    "onreadystatechange", "ondataavailable", "ontransformnode", "NODENAME", "nosuch", NULL};
static const char *const element_names[] = {
    "tagName", "getAttribute", "setAttribute", "removeAttribute", "getAttributeNode",
    "setAttributeNode", "removeAttributeNode", "getElementsByTagName", "normalize", NULL};
static const char *const list_names[] = {"item", "length", "nextNode", "reset", "_newEnum",
                                         NULL};
static const char *const map_names[] = {"getNamedItem", "setNamedItem", "removeNamedItem",
                                        "item", "length", "getQualifiedItem",
                                        "removeQualifiedItem", "nextNode", "reset",
                                        "_newEnum", NULL};
static const char *const error_names[] = {"errorCode", "url", "reason", "srcText", "line",
                                          "linepos", "filepos", NULL};
static const char *const attr_names[] = {"name", "value", NULL};
static const char *const text_names[] = {"data", "length", "substringData", "appendData",
                                         "insertData", "deleteData", "replaceData",
                                         "splitText", NULL};

static const char GOOD[] =
    "<?xml version=\"1.0\"?>\r\n"
    "<root a=\"1\" b='x &amp; y'>\r\n"
    "  <point name=\"Target\" teg_name=\"\"> 0.000000 0.000000 0.000000 </point>\r\n"
    "  <e/>\r\n"
    "  <t>  hi  <b>there</b>  x </t>\r\n"
    "  <nodes><node id=\"1\"/><node id=\"2\"><b/></node></nodes>\r\n"
    "  <x>&lt;&#65;&#x42;&gt;&quot;&apos;</x>\r\n"
    "</root>\r\n";

static void walk(IXMLDOMDocument *doc, const char *label)
{
    IXMLDOMElement *root = root_of(doc);
    IXMLDOMNode *rn, *n = NULL, *m;
    IXMLDOMNodeList *list;
    char buf[100];
    HRESULT hr;
    long len;
    if (!root) {
        fprintf(out, "%s: no documentElement\n", label);
        return;
    }
    rn = (IXMLDOMNode *)root;
    sprintf(buf, "%s doc", label);
    describe(buf, (IXMLDOMNode *)doc);
    sprintf(buf, "%s doc children", label);
    children(buf, (IXMLDOMNode *)doc);
    sprintf(buf, "%s root", label);
    describe(buf, rn);
    sprintf(buf, "%s root children", label);
    children(buf, rn);
    sprintf(buf, "%s root xml", label);
    LOG_BSTR(buf, IXMLDOMNode_get_xml(rn, &s_));
    sprintf(buf, "%s doc xml", label);
    LOG_BSTR(buf, IXMLDOMDocument_get_xml(doc, &s_));
    sprintf(buf, "%s tagName", label);
    LOG_BSTR(buf, IXMLDOMElement_get_tagName(root, &s_));
    {
        BSTR a = B("a"), b = B("b"), z = B("zz");
        IXMLDOMNamedNodeMap *map = (IXMLDOMNamedNodeMap *)0x1234;
        IXMLDOMNode *item = (IXMLDOMNode *)0x1234;
        IXMLDOMAttribute *attr = (IXMLDOMAttribute *)0x1234;
        sprintf(buf, "%s getAttribute(a)", label);
        LOG_VARIANT(buf, IXMLDOMElement_getAttribute(root, a, &v_));
        sprintf(buf, "%s getAttribute(b)", label);
        LOG_VARIANT(buf, IXMLDOMElement_getAttribute(root, b, &v_));
        sprintf(buf, "%s getAttribute(zz)", label);
        LOG_VARIANT(buf, IXMLDOMElement_getAttribute(root, z, &v_));
        hr = IXMLDOMElement_getAttributeNode(root, z, &attr);
        sprintf(buf, "%s getAttributeNode(zz)", label);
        log_ptr(buf, hr, attr);
        attr = (IXMLDOMAttribute *)0x1234;
        hr = IXMLDOMElement_getAttributeNode(root, a, &attr);
        sprintf(buf, "%s getAttributeNode(a)", label);
        log_ptr(buf, hr, attr);
        if (attr && attr != (void *)0x1234) {
            sprintf(buf, "%s attribute a", label);
            describe(buf, (IXMLDOMNode *)attr);
            sprintf(buf, "%s attribute a name", label);
            LOG_BSTR(buf, IXMLDOMAttribute_get_name(attr, &s_));
            sprintf(buf, "%s attribute a value", label);
            LOG_VARIANT(buf, IXMLDOMAttribute_get_value(attr, &v_));
            sprintf(buf, "%s attribute a xml", label);
            LOG_BSTR(buf, IXMLDOMAttribute_get_xml(attr, &s_));
            m = (IXMLDOMNode *)0x1234;
            hr = IXMLDOMAttribute_get_parentNode(attr, &m);
            sprintf(buf, "%s attribute a parentNode", label);
            log_ptr(buf, hr, m);
            if (m && m != (void *)0x1234)
                IXMLDOMNode_Release(m);
            sprintf(buf, "%s attribute a children", label);
            children(buf, (IXMLDOMNode *)attr);
            IXMLDOMAttribute_Release(attr);
        }
        hr = IXMLDOMNode_get_attributes(rn, &map);
        sprintf(buf, "%s root attributes", label);
        log_ptr(buf, hr, map);
        if (map && map != (void *)0x1234) {
            sprintf(buf, "%s attributes length", label);
            LOG_LONG(buf, IXMLDOMNamedNodeMap_get_length(map, &l_));
            hr = IXMLDOMNamedNodeMap_getNamedItem(map, b, &item);
            sprintf(buf, "%s getNamedItem(b) hr %08lX", label, hr);
            if (item && item != (void *)0x1234) {
                describe(buf, item);
                IXMLDOMNode_Release(item);
            } else
                log_ptr(buf, hr, item);
            item = (IXMLDOMNode *)0x1234;
            hr = IXMLDOMNamedNodeMap_getNamedItem(map, z, &item);
            sprintf(buf, "%s getNamedItem(zz)", label);
            log_ptr(buf, hr, item);
            item = (IXMLDOMNode *)0x1234;
            hr = IXMLDOMNamedNodeMap_get_item(map, 1, &item);
            sprintf(buf, "%s attributes item(1) hr %08lX", label, hr);
            if (item && item != (void *)0x1234) {
                describe(buf, item);
                IXMLDOMNode_Release(item);
            } else
                log_ptr(buf, hr, item);
            item = (IXMLDOMNode *)0x1234;
            hr = IXMLDOMNamedNodeMap_get_item(map, 2, &item);
            sprintf(buf, "%s attributes item(2)", label);
            log_ptr(buf, hr, item);
            IXMLDOMNamedNodeMap_Release(map);
        }
        SysFreeString(a);
        SysFreeString(b);
        SysFreeString(z);
    }
    /* The point element, as Etherlords' Effects.xml has it, and its
     * text node. */
    {
        BSTR p = B("point");
        hr = IXMLDOMElement_getElementsByTagName(root, p, &list);
        sprintf(buf, "%s getElementsByTagName(point)", label);
        log_ptr(buf, hr, list);
        if (SUCCEEDED(hr) && list) {
            IXMLDOMNodeList_get_item(list, 0, &n);
            IXMLDOMNodeList_Release(list);
        }
        SysFreeString(p);
    }
    if (n) {
        sprintf(buf, "%s point", label);
        describe(buf, n);
        sprintf(buf, "%s point children", label);
        children(buf, n);
        sprintf(buf, "%s point xml", label);
        LOG_BSTR(buf, IXMLDOMNode_get_xml(n, &s_));
        sprintf(buf, "%s point hasChildNodes", label);
        LOG_BOOL(buf, IXMLDOMNode_hasChildNodes(n, &b_));
        m = (IXMLDOMNode *)0x1234;
        hr = IXMLDOMNode_get_ownerDocument(n, (IXMLDOMDocument **)&m);
        fprintf(out, "%s point ownerDocument: hr %08lX %s\n", label, hr,
                m == (IXMLDOMNode *)doc ? "the document's pointer" : m ? "another" : "NULL");
        if (m && m != (void *)0x1234)
            IXMLDOMNode_Release(m);
        m = (IXMLDOMNode *)0x1234;
        hr = IXMLDOMNode_get_parentNode(n, &m);
        fprintf(out, "%s point parentNode: hr %08lX %s\n", label, hr,
                m == rn ? "the root's pointer" : m ? "another" : "NULL");
        if (m && m != (void *)0x1234)
            IXMLDOMNode_Release(m);
        IXMLDOMNode_Release(n);
        n = NULL;
    }
    {
        IXMLDOMElement *again = root_of(doc);
        fprintf(out, "%s documentElement twice: %s\n", label,
                again == root ? "the same pointer" : "different pointers");
        if (again)
            IXMLDOMElement_Release(again);
    }
    /* Siblings at the ends, and an empty element's children. */
    m = (IXMLDOMNode *)0x1234;
    hr = IXMLDOMNode_get_nextSibling(rn, &m);
    sprintf(buf, "%s root nextSibling", label);
    log_ptr(buf, hr, m);
    if (m && m != (void *)0x1234)
        IXMLDOMNode_Release(m);
    m = (IXMLDOMNode *)0x1234;
    hr = IXMLDOMNode_get_parentNode((IXMLDOMNode *)doc, &m);
    sprintf(buf, "%s doc parentNode", label);
    log_ptr(buf, hr, m);
    if (m && m != (void *)0x1234)
        IXMLDOMNode_Release(m);
    m = (IXMLDOMNode *)0x1234;
    hr = IXMLDOMNode_get_attributes((IXMLDOMNode *)doc, (IXMLDOMNamedNodeMap **)&m);
    sprintf(buf, "%s doc attributes", label);
    log_ptr(buf, hr, m);
    if (m && m != (void *)0x1234)
        IXMLDOMNode_Release(m);
    m = (IXMLDOMNode *)0x1234;
    hr = IXMLDOMNode_selectSingleNode(rn, B("e"), &n);
    if (n) {
        m = (IXMLDOMNode *)0x1234;
        hr = IXMLDOMNode_get_firstChild(n, &m);
        sprintf(buf, "%s e firstChild", label);
        log_ptr(buf, hr, m);
        sprintf(buf, "%s e text", label);
        LOG_BSTR(buf, IXMLDOMNode_get_text(n, &s_));
        sprintf(buf, "%s e hasChildNodes", label);
        LOG_BOOL(buf, IXMLDOMNode_hasChildNodes(n, &b_));
        sprintf(buf, "%s e xml", label);
        LOG_BSTR(buf, IXMLDOMNode_get_xml(n, &s_));
        IXMLDOMNode_Release(n);
        n = NULL;
    }
    hr = IXMLDOMNode_selectSingleNode(rn, B("t"), &n);
    if (n) {
        sprintf(buf, "%s t", label);
        describe(buf, n);
        sprintf(buf, "%s t children", label);
        children(buf, n);
        sprintf(buf, "%s t xml", label);
        LOG_BSTR(buf, IXMLDOMNode_get_xml(n, &s_));
        IXMLDOMNode_Release(n);
        n = NULL;
    }
    hr = IXMLDOMNode_selectSingleNode(rn, B("x"), &n);
    if (n) {
        sprintf(buf, "%s x", label);
        describe(buf, n);
        sprintf(buf, "%s x xml", label);
        LOG_BSTR(buf, IXMLDOMNode_get_xml(n, &s_));
        IXMLDOMNode_Release(n);
        n = NULL;
    }
    sprintf(buf, "%s root", label);
    select_log(buf, rn, "point");
    select_log(buf, rn, "nodes/node");
    select_log(buf, rn, "nodes");
    select_log(buf, rn, "nosuch");
    select_log(buf, rn, "*");
    select_log(buf, rn, "//b");
    select_log(buf, rn, ".//b");
    select_log(buf, rn, "@a");
    select_log(buf, rn, "nodes/node[@id='2']");
    select_log(buf, rn, "nodes/node[@id=2]");
    select_log(buf, rn, "nodes/node[@id = 2]");
    select_log(buf, rn, "nodes/node[@id=2.0]");
    select_log(buf, rn, "nodes/node[@id=02]");
    select_log(buf, rn, "nodes/node[@id!=2]");
    select_log(buf, rn, "nodes/node[@id=-1]");
    select_log(buf, rn, "nodes/node[1]");
    select_log(buf, rn, "nodes/node[0]");
    select_log(buf, rn, "nodes/node/@id");
    select_log(buf, rn, "..");
    select_log(buf, rn, ".");
    select_log(buf, rn, "/root/t");
    select_log(buf, rn, "POINT");
    select_log(buf, rn, "t/text()");
    select_log(buf, rn, "nodes/node/b/ancestor(nodes)");
    select_log(buf, rn, "[");
    sprintf(buf, "%s doc", label);
    select_log(buf, (IXMLDOMNode *)doc, "root/nodes/node");
    select_log(buf, (IXMLDOMNode *)doc, "root");
    select_log(buf, (IXMLDOMNode *)doc, "nodes");
    select_log(buf, (IXMLDOMNode *)doc, "//node");
    {
        static const char *const tags[] = {"b", "*", "node", "nosuch", "B"};
        BSTR names[5];
        int i;
        for (i = 0; i < 5; i++)
            names[i] = B(tags[i]);
        for (i = 0; i < 5; i++) {
            list = (IXMLDOMNodeList *)0x1234;
            hr = IXMLDOMDocument_getElementsByTagName(doc, names[i], &list);
            len = -1;
            if (SUCCEEDED(hr) && list && list != (void *)0x1234) {
                IXMLDOMNodeList_get_length(list, &len);
                IXMLDOMNodeList_Release(list);
            }
            fprintf(out, "%s doc getElementsByTagName(", label);
            put_bstr(names[i]);
            fprintf(out, "): hr %08lX length %ld\n", hr, len);
        }
    }
    IXMLDOMElement_Release(root);
}

static void write_file(const char *path, const char *text)
{
    FILE *f = fopen(path, "wb");
    fwrite(text, 1, strlen(text), f);
    fclose(f);
}

static void load_file(const char *label, VARIANT source, int async)
{
    IXMLDOMDocument *doc = new_doc();
    VARIANT_BOOL ok = 0x55;
    HRESULT hr;
    long state = -1;
    char buf[80];
    IXMLDOMElement *e;
    if (!doc)
        return;
    if (async >= 0)
        IXMLDOMDocument_put_async(doc, async ? VARIANT_TRUE : VARIANT_FALSE);
    hr = IXMLDOMDocument_load(doc, source, &ok);
    IXMLDOMDocument_get_readyState(doc, &state);
    e = root_of(doc);
    fprintf(out, "%s load: hr %08lX %d, readyState %ld, documentElement %s\n", label, hr, ok,
            state, e ? "there" : "NULL");
    if (e)
        IXMLDOMElement_Release(e);
    sprintf(buf, "%s url", label);
    LOG_BSTR(buf, IXMLDOMDocument_get_url(doc, &s_));
    parse_error(label, doc);
    IXMLDOMDocument_Release(doc);
}

/* Texts compared with a number in a filter: which ids read as 2, -0.5
   and 0.5, and the patterns whose numbers can't be read. Each element's
   name tells which id it has. */
static void numbers(void)
{
    IXMLDOMDocument *doc = new_doc();
    IXMLDOMElement *r;
    if (!doc)
        return;
    load_text("numbers", doc,
              "<r><a id='02'/><b id=' 2 '/><c id='2.0'/><d id='+2'/><e id='2e0'/>"
              "<f id='x'/><g id='2'/><h id='-.5'/><i id='.5'/><j id='2.'/>"
              "<k id='\t2\n'/></r>");
    r = root_of(doc);
    if (r) {
        IXMLDOMNode *n = (IXMLDOMNode *)r;
        select_log("numbers", n, "*[@id=2]");
        select_log("numbers", n, "*[@id!=2]");
        select_log("numbers", n, "*[@id=-0.5]");
        select_log("numbers", n, "*[@id=.5]");
        select_log("numbers", n, "*[@id=2.]");
        select_log("numbers", n, "*[@id=+2]");
        select_log("numbers", n, "*[@id=1.2.3]");
        select_log("numbers", n, "*[@id=-]");
        select_log("numbers", n, "*[@id=.]");
        select_log("numbers", n, "*[@id=inf]");
        IXMLDOMElement_Release(r);
    }
    IXMLDOMDocument_Release(doc);
}

static void dom(void)
{
    IXMLDOMDocument *doc = new_doc();
    IXMLDOMElement *e = (IXMLDOMElement *)0x1234;
    IXMLDOMNode *n;
    HRESULT hr;
    VARIANT v;
    if (!doc)
        return;
    query((IUnknown *)doc, "IUnknown", &IID_IUnknown);
    query((IUnknown *)doc, "IDispatch", &IID_IDispatch);
    query((IUnknown *)doc, "IXMLDOMNode", &IID_IXMLDOMNode);
    query((IUnknown *)doc, "IXMLDOMDocument", &IID_IXMLDOMDocument);
    query((IUnknown *)doc, "IXMLDOMDocument2", &IID_Doc2);
    query((IUnknown *)doc, "IXMLDOMElement", &IID_IXMLDOMElement);
    query((IUnknown *)doc, "IPersistStreamInit", &IID_PersistStreamInit);
    query((IUnknown *)doc, "IPersistStream", &IID_IPersistStream);
    query((IUnknown *)doc, "IObjectSafety", &IID_ObjectSafety);
    query((IUnknown *)doc, "IXTLRuntime", &IID_IXTLRuntime);
    {
        UINT count = 0x55;
        hr = IDispatch_GetTypeInfoCount((IDispatch *)doc, &count);
        fprintf(out, "GetTypeInfoCount: hr %08lX %u\n", hr, count);
    }
    dispids((IDispatch *)doc, "document", doc_names);
    LOG_BOOL("new async", IXMLDOMDocument_get_async(doc, &b_));
    LOG_BOOL("new validateOnParse", IXMLDOMDocument_get_validateOnParse(doc, &b_));
    LOG_BOOL("new resolveExternals", IXMLDOMDocument_get_resolveExternals(doc, &b_));
    LOG_BOOL("new preserveWhiteSpace", IXMLDOMDocument_get_preserveWhiteSpace(doc, &b_));
    LOG_LONG("new readyState", IXMLDOMDocument_get_readyState(doc, &l_));
    LOG_BSTR("new url", IXMLDOMDocument_get_url(doc, &s_));
    LOG_BSTR("new xml", IXMLDOMDocument_get_xml(doc, &s_));
    LOG_BSTR("new text", IXMLDOMDocument_get_text(doc, &s_));
    hr = IXMLDOMDocument_get_documentElement(doc, &e);
    log_ptr("new documentElement", hr, e);
    describe("new document", (IXMLDOMNode *)doc);
    children("new children", (IXMLDOMNode *)doc);
    n = (IXMLDOMNode *)0x1234;
    hr = IXMLDOMDocument_get_firstChild(doc, &n);
    log_ptr("new firstChild", hr, n);
    parse_error("new parseError", doc);

    load_text("good", doc, GOOD);
    parse_error("good parseError", doc);
    LOG_LONG("good readyState", IXMLDOMDocument_get_readyState(doc, &l_));
    LOG_BSTR("good url", IXMLDOMDocument_get_url(doc, &s_));
    walk(doc, "good");
    {
        IXMLDOMElement *r = root_of(doc);
        if (r) {
            IXMLDOMNode *c = NULL;
            IXMLDOMNamedNodeMap *map = NULL;
            IXMLDOMNodeList *list = NULL;
            IXMLDOMParseError *pe = NULL;
            IXMLDOMNode_get_firstChild((IXMLDOMNode *)r, &c);
            query((IUnknown *)r, "element IXMLDOMElement", &IID_IXMLDOMElement);
            query((IUnknown *)r, "element IXMLDOMNode", &IID_IXMLDOMNode);
            query((IUnknown *)r, "element IDispatch", &IID_IDispatch);
            query((IUnknown *)r, "element IXMLDOMText", &IID_IXMLDOMText);
            query((IUnknown *)r, "element IXMLDOMDocument", &IID_IXMLDOMDocument);
            dispids((IDispatch *)r, "element", element_names);
            if (c) {
                query((IUnknown *)c, "text IXMLDOMText", &IID_IXMLDOMText);
                query((IUnknown *)c, "text IXMLDOMCharacterData", &IID_IXMLDOMCharacterData);
                query((IUnknown *)c, "text IXMLDOMElement", &IID_IXMLDOMElement);
                dispids((IDispatch *)c, "text", text_names);
                IXMLDOMNode_Release(c);
            }
            IXMLDOMNode_get_attributes((IXMLDOMNode *)r, &map);
            if (map) {
                query((IUnknown *)map, "map IXMLDOMNamedNodeMap", &IID_IXMLDOMNamedNodeMap);
                dispids((IDispatch *)map, "map", map_names);
                IXMLDOMNamedNodeMap_Release(map);
            }
            IXMLDOMNode_get_childNodes((IXMLDOMNode *)r, &list);
            if (list) {
                query((IUnknown *)list, "list IXMLDOMNodeList", &IID_IXMLDOMNodeList);
                dispids((IDispatch *)list, "list", list_names);
                IXMLDOMNodeList_Release(list);
            }
            IXMLDOMDocument_get_parseError(doc, &pe);
            if (pe) {
                query((IUnknown *)pe, "parseError IXMLDOMParseError", &IID_IXMLDOMParseError);
                dispids((IDispatch *)pe, "parseError", error_names);
                IXMLDOMParseError_Release(pe);
            }
            {
                BSTR a = B("a");
                IXMLDOMAttribute *at = NULL;
                IXMLDOMElement_getAttributeNode(r, a, &at);
                if (at) {
                    query((IUnknown *)at, "attribute IXMLDOMAttribute", &IID_IXMLDOMAttribute);
                    dispids((IDispatch *)at, "attribute", attr_names);
                    IXMLDOMAttribute_Release(at);
                }
                SysFreeString(a);
            }
            /* IDispatch::Invoke of a property and a method. */
            {
                DISPID id = 0;
                LPOLESTR name = L"nodeName";
                DISPPARAMS none = {NULL, NULL, 0, 0};
                VARIANT res;
                VariantInit(&res);
                IDispatch_GetIDsOfNames((IDispatch *)r, &IID_NULL, &name, 1, 0, &id);
                hr = IDispatch_Invoke((IDispatch *)r, id, &IID_NULL, 0, DISPATCH_PROPERTYGET,
                                      &none, &res, NULL, NULL);
                fprintf(out, "Invoke(nodeName): hr %08lX ", hr);
                put_variant(&res);
                fputc('\n', out);
                VariantClear(&res);
                name = L"getAttribute";
                IDispatch_GetIDsOfNames((IDispatch *)r, &IID_NULL, &name, 1, 0, &id);
                {
                    VARIANT arg;
                    DISPPARAMS one;
                    one.rgvarg = &arg;
                    one.rgdispidNamedArgs = NULL;
                    one.cArgs = 1;
                    one.cNamedArgs = 0;
                    V_VT(&arg) = VT_BSTR;
                    V_BSTR(&arg) = B("a");
                    hr = IDispatch_Invoke((IDispatch *)r, id, &IID_NULL, 0, DISPATCH_METHOD,
                                          &one, &res, NULL, NULL);
                    fprintf(out, "Invoke(getAttribute a): hr %08lX ", hr);
                    put_variant(&res);
                    fputc('\n', out);
                    VariantClear(&res);
                    VariantClear(&arg);
                }
                name = L"childNodes";
                IDispatch_GetIDsOfNames((IDispatch *)r, &IID_NULL, &name, 1, 0, &id);
                hr = IDispatch_Invoke((IDispatch *)r, id, &IID_NULL, 0, DISPATCH_PROPERTYGET,
                                      &none, &res, NULL, NULL);
                fprintf(out, "Invoke(childNodes): hr %08lX ", hr);
                put_variant(&res);
                fputc('\n', out);
                VariantClear(&res);
            }
            IXMLDOMElement_Release(r);
        }
    }
    IXMLDOMDocument_Release(doc);

    /* The same with preserveWhiteSpace. */
    doc = new_doc();
    if (doc) {
        IXMLDOMDocument_put_preserveWhiteSpace(doc, VARIANT_TRUE);
        load_text("white", doc, GOOD);
        walk(doc, "white");
        IXMLDOMDocument_Release(doc);
    }

    /* Building a document. */
    doc = new_doc();
    if (doc) {
        IXMLDOMElement *a = NULL, *b = NULL;
        IXMLDOMText *t = NULL;
        IXMLDOMNode *out_node = NULL;
        BSTR na = B("a"), nb = B("b"), tx = B(" t&<> "), an = B("k");
        VARIANT val;
        hr = IXMLDOMDocument_createElement(doc, na, &a);
        log_ptr("createElement", hr, a);
        hr = IXMLDOMDocument_createElement(doc, nb, &b);
        hr = IXMLDOMDocument_createTextNode(doc, tx, &t);
        log_ptr("createTextNode", hr, t);
        V_VT(&val) = VT_BSTR;
        V_BSTR(&val) = B("v\"'<&");
        hr = IXMLDOMElement_setAttribute(b, an, val);
        fprintf(out, "setAttribute: hr %08lX\n", hr);
        hr = IXMLDOMElement_appendChild(b, (IXMLDOMNode *)t, &out_node);
        log_ptr("appendChild text", hr, out_node);
        if (out_node)
            IXMLDOMNode_Release(out_node);
        out_node = NULL;
        hr = IXMLDOMElement_appendChild(a, (IXMLDOMNode *)b, &out_node);
        log_ptr("appendChild b", hr, out_node);
        if (out_node)
            IXMLDOMNode_Release(out_node);
        out_node = NULL;
        hr = IXMLDOMDocument_appendChild(doc, (IXMLDOMNode *)a, &out_node);
        log_ptr("appendChild a", hr, out_node);
        if (out_node)
            IXMLDOMNode_Release(out_node);
        LOG_BSTR("built xml", IXMLDOMDocument_get_xml(doc, &s_));
        LOG_BSTR("built text", IXMLDOMDocument_get_text(doc, &s_));
        V_VT(&v) = VT_BSTR;
        V_BSTR(&v) = B("C:\\MSX\\SAVED.XML");
        hr = IXMLDOMDocument_save(doc, v);
        fprintf(out, "save: hr %08lX\n", hr);
        {
            FILE *f = fopen("C:\\MSX\\SAVED.XML", "rb");
            char data[400];
            int len = f ? fread(data, 1, sizeof(data), f) : -1;
            int i;
            fprintf(out, "saved file: %d bytes:", len);
            for (i = 0; i < len; i++)
                fprintf(out, " %02X", (unsigned char)data[i]);
            fputc('\n', out);
            if (f)
                fclose(f);
        }
        if (a)
            IXMLDOMElement_Release(a);
        if (b)
            IXMLDOMElement_Release(b);
        if (t)
            IXMLDOMText_Release(t);
        IXMLDOMDocument_Release(doc);
    }

    bad("empty", "");
    bad("spaces", "  \r\n ");
    bad("unclosed", "<a>");
    bad("unclosed nested", "<a>\r\n  <b>\r\n</a>");
    bad("mismatch", "<a></b>");
    bad("unquoted", "<a b=1/>");
    bad("entity", "<a>&foo;</a>");
    bad("text only", "text");
    bad("two roots", "<a/><b/>");
    bad("duplicate attribute", "<?xml version=\"1.0\"?><a x='1' x='2'/>");
    bad("bad name", "<a><1/></a>");
    bad("lt in attribute", "<a x='<'/>");
    bad("text after root", "<a/>x");
    bad("decl late", " <?xml version=\"1.0\"?><a/>");
    bad("long line", "<root><first/><second/><third></fourth></root>");
    bad("comment ok", "<!-- c --><a><!--x--></a>");
    bad("cdata ok", "<a><![CDATA[<x>]]></a>");
    bad("doctype ok", "<!DOCTYPE a><a/>");
    bad("pi ok", "<?xml version=\"1.0\"?><?pi data?><a/>");

    write_file("C:\\MSX\\GOOD.XML", GOOD);
    write_file("C:\\MSX\\BAD.XML", "<?xml version=\"1.0\"?>\r\n<a>\r\n <b>\r\n</a>\r\n");
    V_VT(&v) = VT_BSTR;
    V_BSTR(&v) = B("C:\\MSX\\GOOD.XML");
    load_file("file sync", v, 0);
    load_file("file default async", v, -1);
    V_BSTR(&v) = B("GOOD.XML");
    load_file("file relative", v, 0);
    V_BSTR(&v) = B("C:\\MSX\\BAD.XML");
    load_file("file bad", v, 0);
    V_BSTR(&v) = B("C:\\MSX\\NOSUCH.XML");
    load_file("file missing", v, 0);
    V_BSTR(&v) = B("C:\\NODIR\\NOSUCH.XML");
    load_file("file missing dir", v, 0);
    V_BSTR(&v) = B("");
    load_file("file empty name", v, 0);
    V_VT(&v) = VT_I4;
    V_I4(&v) = 5;
    load_file("file VT_I4", v, 0);
    doc = new_doc();
    if (doc) {
        IXMLDOMDocument_put_async(doc, VARIANT_FALSE);
        V_VT(&v) = VT_BSTR;
        V_BSTR(&v) = B("C:\\MSX\\GOOD.XML");
        IXMLDOMDocument_load(doc, v, NULL);
        walk(doc, "file");
        IXMLDOMDocument_Release(doc);
    }
}

int main(void)
{
    char g[60];
    int reg3 = GetFileAttributes("C:\\MSX\\REG3") != 0xFFFFFFFF;
    out = fopen("C:\\MSX\\MSX.TXT", "w");
    if (!out)
        return 1;
    CoInitialize(NULL);
    guid_text(&IID_IXMLDOMDocument, g);
    fprintf(out, "IID_IXMLDOMDocument %s\n", g);
    guid_text(&IID_IXMLDOMParseError, g);
    fprintf(out, "IID_IXMLDOMParseError %s\n", g);
    guid_text(&IID_IXMLDOMNodeList, g);
    fprintf(out, "IID_IXMLDOMNodeList %s\n", g);
    guid_text(&IID_IXMLDOMNamedNodeMap, g);
    fprintf(out, "IID_IXMLDOMNamedNodeMap %s\n", g);
    guid_text(&IID_IXMLDOMDocumentFragment, g);
    fprintf(out, "IID_IXMLDOMDocumentFragment %s\n", g);
    guid_text(&IID_IXTLRuntime, g);
    fprintf(out, "IID_IXTLRuntime %s\n", g);
    if (reg3) {
        STARTUPINFO si;
        PROCESS_INFORMATION pi;
        char line[] = "C:\\WINDOWS\\SYSTEM\\REGSVR32.EXE /s C:\\WINDOWS\\SYSTEM\\MSXML3.DLL";
        DWORD code = 0x55;
        memset(&si, 0, sizeof(si));
        si.cb = sizeof(si);
        if (CreateProcess(NULL, line, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) {
            WaitForSingleObject(pi.hProcess, 60000);
            GetExitCodeProcess(pi.hProcess, &code);
            CloseHandle(pi.hProcess);
            CloseHandle(pi.hThread);
        }
        fprintf(out, "regsvr32 msxml3: exit code %lu\n", code);
    }
    prog_id("Microsoft.XMLDOM");
    prog_id("Microsoft.XMLDOM.1.0");
    prog_id("MSXML.DOMDocument");
    prog_id("Microsoft.FreeThreadedXMLDOM");
    prog_id("Msxml2.DOMDocument");
    prog_id("Msxml2.DOMDocument.3.0");
    prog_id("Microsoft.XMLHTTP");
    prog_id("Msxml");
    registrations();
    server();
    if (!reg3) {
        dom();
        numbers();
    }
    fprintf(out, "done\n");
    fclose(out);
    CoUninitialize();
    return 0;
}
