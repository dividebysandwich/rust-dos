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

/* A selected node's name, and for an element its id attribute, so that
 * the log tells apart nodes of the same name. */
static void put_node(IXMLDOMNode *n)
{
    BSTR name = NULL, id = SysAllocString(L"id");
    IXMLDOMElement *e = NULL;
    IXMLDOMNode_get_nodeName(n, &name);
    fputc(' ', out);
    put_bstr(name);
    SysFreeString(name);
    if (SUCCEEDED(IXMLDOMNode_QueryInterface(n, &IID_IXMLDOMElement, (void **)&e)) && e) {
        VARIANT v;
        VariantInit(&v);
        if (IXMLDOMElement_getAttribute(e, id, &v) == S_OK && V_VT(&v) == VT_BSTR) {
            fputs(" id ", out);
            put_bstr(V_BSTR(&v));
        }
        VariantClear(&v);
        IXMLDOMElement_Release(e);
    }
    SysFreeString(id);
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
            IXMLDOMNodeList_get_item(list, i, &c);
            if (c) {
                put_node(c);
                IXMLDOMNode_Release(c);
            }
        }
        IXMLDOMNodeList_Release(list);
    }
    fputc('\n', out);
    hr = IXMLDOMNode_selectSingleNode(n, p, &one);
    fprintf(out, "%s selectSingleNode(%s): hr %08lX", label, pattern, hr);
    if (one && one != (void *)0x1234) {
        put_node(one);
        IXMLDOMNode_Release(one);
    } else
        fputs(one ? " (untouched)" : " NULL", out);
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

/* One document for the filter cases: each element under the root with
 * its id as getAttribute gives it and its text, then what each pattern
 * selects from the root. */
static void filter_doc(const char *label, int preserve, const char *xml,
                       const char *const *patterns)
{
    IXMLDOMDocument *doc = new_doc();
    IXMLDOMElement *r;
    IXMLDOMNodeList *list = NULL;
    if (!doc)
        return;
    fprintf(out, "-- %s, preserveWhiteSpace %s\n", label, preserve ? "on" : "off");
    IXMLDOMDocument_put_preserveWhiteSpace(doc, preserve ? VARIANT_TRUE : VARIANT_FALSE);
    load_text(label, doc, xml);
    r = root_of(doc);
    if (r && IXMLDOMElement_get_childNodes(r, &list) == S_OK && list) {
        IXMLDOMNode *c = NULL;
        while (IXMLDOMNodeList_nextNode(list, &c) == S_OK && c) {
            BSTR text = NULL;
            fprintf(out, "%s element", label);
            put_node(c);
            IXMLDOMNode_get_text(c, &text);
            fputs(" text ", out);
            put_bstr(text);
            fputc('\n', out);
            SysFreeString(text);
            IXMLDOMNode_Release(c);
            c = NULL;
        }
        IXMLDOMNodeList_Release(list);
    }
    if (r) {
        for (; *patterns; patterns++)
            select_log(label, (IXMLDOMNode *)r, *patterns);
        IXMLDOMElement_Release(r);
    }
    IXMLDOMDocument_Release(doc);
}

/* Texts that strtod, VarR8FromStr and a whole-text reading take
 * differently: which of them equal 2, 20, 1000 and the others. */
static const char *const text_patterns[] = {
    "*[@id=2]", "*[@id!=2]", "*[@id=20]", "*[@id=1000]", "*[@id=-2]", "*[@id=0]",
    "*[@id=0.5]", "*[@id=0.25]", "*[@id=1]", "*[@id=2.5]", NULL};

/* White space around a number, in an attribute and in a child's text. */
static const char *const space_patterns[] = {"*[@id=2]", "*[@id!=2]", NULL};
static const char *const child_patterns[] = {
    "*[v=2]", "*[v!=2]", "*[v='2']", "*[v=' 2 ']", "*[text()=2]", "*[text()!=2]",
    "*[.=2]", "*[.='2']", "*[@id!=2]", "*[@id!=3]", "*[@id='']", "*[@id!='x']", NULL};

/* A right side that isn't a string or a number. */
static const char *const path_patterns[] = {
    "*[@id=inf]", "*[@id!=inf]", "*[@id=.]", "*[@id!=.]", "*[@id=@other]",
    "*[@id!=@other]", "*[@id=sub]", "*[@id=nan]", "*[@id=text()]", "*[@id=*]", NULL};

/* Numbers in the pattern. */
static const char *const pattern_numbers[] = {
    "*[@id=2e0]", "*[@id=2E1]", "*[@id=-.5]", "*[@id=- 2]", "*[@id=2x]", "*[@id=0.5]",
    "*[@id=2.50]", "*[@id=-0]", "*[@id=00]", "*[@id=2 ]", "*[@id=2147483648]",
    "*[@id=4294967298]", "*[@id=9007199254740993]", NULL};

/* The other operators of XSL Patterns. */
static const char *const operators[] = {
    "*[@id>1]", "*[@id $gt$ 1]", "*[@id<3]", "*[@id $lt$ 3]", "*[@id>=2]",
    "*[@id $ge$ 2]", "*[@id $eq$ 2]", "*[@id $ne$ 2]", "*[@id $ieq$ '2']",
    "*[@id=2 $or$ @id=20]", "*[@id=2 or @id=20]", "*[@id=2 $and$ @id='2']", NULL};

static void filters(void)
{
    filter_doc("texts", 0,
               "<r><a id='2e1'/><b id='2x'/><c id='2 3'/><d id='2d0'/><e id='1,000'/>"
               "<f id='(2)'/><g id='&amp;H2'/><h id=''/><i id='inf'/><j id='1.#INF'/>"
               "<k id='nan'/><l id='0.5'/><m id='.5'/><n id='-0'/><o id='0x2'/>"
               "<p id='2.5e-1'/><q id=' '/><s id='1e400'/><t id='2E0'/><u id='$2'/>"
               "<v id='2-'/><w id='- 2'/><x id='2.5.1'/><y id='1e'/></r>",
               text_patterns);
    filter_doc("space", 0,
               "<r><a id='&#9;2&#10;'/><b id='\t2\n'/><c id='&#13;2'/><d id='&#160;2'/>"
               "<e id='\r\n2'/><f id='2&#32;'/></r>",
               space_patterns);
    filter_doc("child", 0,
               "<r><a id='2'><v>\t2\n</v></a><b id='3'><v> 2 </v></b><c><v>x</v></c>"
               "<d><v>2</v><v>3</v></d><e/><f id=''/><g id='3'/><h>2</h><i> 2 </i>"
               "<j>2<k/></j></r>",
               child_patterns);
    filter_doc("child", 1,
               "<r><a id='2'><v>\t2\n</v></a><b id='3'><v> 2 </v></b><c><v>x</v></c>"
               "<d><v>2</v><v>3</v></d><e/><f id=''/><g id='3'/><h>2</h><i> 2 </i>"
               "<j>2<k/></j></r>",
               child_patterns);
    filter_doc("paths", 0,
               "<r><n id='v'><inf>v</inf></n><m id='q'>q</m><o id='w' other='w'/>"
               "<p id='1' other='2'/><s id='z'><sub>y</sub><sub>z</sub></s>"
               "<t id='2'><inf>2</inf></t><u id='nan'><nan>nan</nan></u></r>",
               path_patterns);
    filter_doc("patnum", 0,
               "<r><a id='2'/><b id='20'/><c id='-0.5'/><d id='0.5'/><e id='2147483648'/>"
               "<f id='2147483649'/><g id='4294967298'/><h id='9007199254740992'/>"
               "<i id='9007199254740993'/><j id='2.5'/><k id='0'/><l id='1'/></r>",
               pattern_numbers);
    filter_doc("operators", 0,
               "<r><a id='2'/><b id='20'/><c id='1'/><d id='3'/><e id='x'/></r>", operators);
}

/* What OLE Automation's VarR8FromStr makes of the texts, in English
 * (United States), to compare with the filters' reading of them. A
 * value of 12345 is the sentinel, left as it was. */
static const char *const r8_texts[] = {
    "2", "02", " 2 ", "+2", "2e0", "2E0", "2e1", "2d0", "2D1", "2x", "2 3", "1,000", "(2)",
    "&H2", "&O7", "", " ", "inf", "1.#INF", "nan", "0.5", ".5", "-0", "0x2", "2.5e-1",
    "1e400", "$2", "2-", "- 2", "2.5.1", "1e", "\t2\n", "\r2", "\xA0" "2", "2.",
    "16777217", "100000001", "1000000001", "2147483649", "4294967298", "9007199254740993",
    "1.0000001", "1.00000001", "123456789012", NULL};

static void r8_from_str(void)
{
    const char *const *t;
    for (t = r8_texts; *t; t++) {
        BSTR b = B(*t);
        double d = 12345.0;
        HRESULT hr = VarR8FromStr(b, 0x409, 0, &d);
        fputs("VarR8FromStr ", out);
        put_bstr(b);
        fprintf(out, ": hr %08lX %.17g\n", hr, d);
        SysFreeString(b);
    }
}

/* Precision: texts one unit past a number in the pattern. */
static const char *const precision_patterns[] = {
    "*[@id=16777216]", "*[@id=100000000]", "*[@id=1000000000]", "*[@id=1]",
    "*[@id=123456789000]", "*[@id=2147483648]", "*[@id=1e400]", "*[@id=1e308]",
    "*[@id=- 2]", "*[@id=-2]", "*[@id=2d0]", "*[@id=.5e1]", NULL};

/* Which of several nodes a comparison takes, on the left and on the
 * right. */
static const char *const set_patterns[] = {
    "*[v=2]", "*[v!=2]", "*[v=3]", "*[v!=3]", "*[v='2']", "*[v!='2']", "*[@id=sub]",
    "*[@id!=sub]", "*[@id=inf]", "*[@id!=inf]", NULL};

/* Strings compared: white space around and inside them. */
static const char *const string_patterns[] = {
    "*[@id='2']", "*[@id=' 2 ']", "*[@id!='2']", "*[@id='a b']", "*[@id='a  b']",
    "*[v='2']", "*[v=' 2 ']", "*[v='a b']", "*[.='2']", NULL};

/* Each operator, with numbers and with strings. */
static const char *const all_operators[] = {
    "*[@id $eq$ 2]", "*[@id $ne$ 2]", "*[@id $lt$ 3]", "*[@id $le$ 2]", "*[@id $gt$ 2]",
    "*[@id $ge$ 3]", "*[@id < 3]", "*[@id <= 2]", "*[@id > 2]", "*[@id >= 3]",
    "*[@id $ieq$ 'b']", "*[@id $ine$ 'b']", "*[@id $ilt$ 'b']", "*[@id $ile$ 'b']",
    "*[@id $igt$ 'b']", "*[@id $ige$ 'b']", "*[@id $eq$ 'b']", "*[@id $lt$ 'b']",
    "*[@id > 'b']", "*[@id >= '20']", "*[@id < '3']", "*[@id $ieq$ 2]", "*[@id $ilt$ 3]",
    "*[$not$ @id=2]", "*[@id='b' $and$ @id='B']", NULL};

static void filters2(void)
{
    r8_from_str();
    filter_doc("precision", 0,
               "<r><a id='16777217'/><b id='100000001'/><c id='1000000001'/>"
               "<d id='1.0000001'/><e id='1.00000001'/><f id='123456789012'/>"
               "<g id='2147483649'/><h id='-2'/><i id='2'/><j id='5'/><k id='x'/></r>",
               precision_patterns);
    filter_doc("sets", 0,
               "<r><a id='z'><v>3</v><v>2</v><sub>z</sub><sub>y</sub><inf>02</inf></a>"
               "<b id='y'><v>2</v><v>3</v><sub>z</sub><sub>y</sub></b>"
               "<c id='2'><inf>02</inf></c><d id='02'><inf>2</inf></d></r>",
               set_patterns);
    filter_doc("strings", 0,
               "<r><a id=' 2 '><v> 2 </v></a><b id='a  b'><v>a  b</v></b>"
               "<c id='2'><v>2</v></c><d> 2 </d><e id='a b'/></r>",
               string_patterns);
    filter_doc("strings", 1,
               "<r><a id=' 2 '><v> 2 </v></a><b id='a  b'><v>a  b</v></b>"
               "<c id='2'><v>2</v></c><d> 2 </d><e id='a b'/></r>",
               string_patterns);
    filter_doc("allops", 0,
               "<r><a id='2'/><b id='20'/><c id='1'/><d id='3'/><e id='x'/><f id='b'/>"
               "<g id='B'/><h id='a'/><i id='c'/><j id='C'/></r>",
               all_operators);
}

/* How close a text has to be to the pattern's number to be equal, and
 * whether the other comparisons take the same margin. */
static const char *const margin_patterns[] = {
    "*[@id=1]", "*[@id!=1]", "*[@id>1]", "*[@id<1]", "*[@id>=1]", "*[@id<=1]", NULL};

/* What the pattern takes as a number. */
static const char *const pattern_tokens[] = {
    "*[@id=2e-1]", "*[@id=2e+1]", "*[@id=2D1]", "*[@id=2e]", "*[@id=2-]", "*[@id=--2]",
    "*[@id=- -2]", "*[@id=2,0]", "*[@id=1e400]", "*[@id=2h]", "*[@id=2.e1]", "*[@id=0x2]",
    "*[@id=1e-400]", NULL};

/* The order of strings, against CompareStringA and lstrcmpA. */
static const char *const order_ids[] = {"co-op", "coop", "cop", "co op", "Coop", "_a", "a",
                                        "-", "1a", "a1", "\xE9", "e", "f", NULL};
static const char *const order_patterns[] = {
    "*[@id $lt$ 'coop']", "*[@id $gt$ 'coop']", "*[@id $eq$ 'coop']", "*[@id $ieq$ 'COOP']",
    "*[@id $lt$ 'a']", "*[@id $gt$ 'e']", "*[@id $ilt$ 'f']", NULL};

static void order(void)
{
    const char *const *t;
    char xml[600] = "<r>";
    int i = 0;
    for (t = order_ids; *t; t++) {
        CHAR a[8] = "coop", e[2] = "e";
        fprintf(out, "CompareStringA \"%s\": coop %d e %d ignorecase coop %d lstrcmpA coop %d\n",
                *t, CompareStringA(0x409, 0, *t, -1, a, -1),
                CompareStringA(0x409, 0, *t, -1, e, -1),
                CompareStringA(0x409, NORM_IGNORECASE, *t, -1, a, -1), lstrcmpA(*t, a));
        sprintf(xml + strlen(xml), "<%c id='%s'/>", 'a' + i++, *t);
    }
    strcat(xml, "</r>");
    filter_doc("order", 0, xml, order_patterns);
}

static void filters3(void)
{
    filter_doc("margin", 0,
               "<r><a id='1.0000002'/><b id='1.0000005'/><c id='1.000001'/><d id='1.000002'/>"
               "<e id='1.00001'/><f id='1.0001'/><g id='1.001'/><h id='1.01'/>"
               "<i id='0.9999999'/><j id='0.999999'/><k id='1.00000001'/>"
               "<l id='0.99999999'/><m id='1e400'/><n id='-1e400'/><o id='1'/></r>",
               margin_patterns);
    filter_doc("tokens", 0,
               "<r><a id='0.2'/><b id='20'/><c id='2'/><d id='-2'/><e id='1e400'/><f id='0x2'/>"
               "<g id='0'/></r>",
               pattern_tokens);
    order();
}

/* A path on the right of the ordering operators: numbers or strings. */
static const char *const path_order_patterns[] = {
    "*[@id > inf]", "*[@id < inf]", "*[@id $ge$ inf]", "*[@id $ieq$ inf]", "*[@id != inf]",
    "*[. > 5]", "*[. $lt$ 'b']", NULL};

/* How OLE Automation reads "2d1" and numbers past a double's range. */
static const char *const automation_texts[] = {"2d1", "2D1", "1e400", "-1e400", "1e50", NULL};

static void automation(void)
{
    const char *const *t;
    for (t = automation_texts; *t; t++) {
        BSTR b = B(*t);
        NUMPARSE np;
        BYTE dig[30];
        float f = 12345.0f;
        VARIANT src, dst;
        HRESULT hr;
        int i;
        memset(&np, 0, sizeof(np));
        np.cDig = sizeof(dig);
        np.dwInFlags = NUMPRS_STD;
        hr = VarParseNumFromStr(b, 0x409, 0, &np, dig);
        fprintf(out, "VarParseNumFromStr \"%s\": hr %08lX cDig %d flags %08lX used %d pwr10 %d digits",
                *t, hr, np.cDig, np.dwOutFlags, np.cchUsed, np.nPwr10);
        for (i = 0; SUCCEEDED(hr) && i < np.cDig && i < 30; i++)
            fprintf(out, " %d", dig[i]);
        fputc('\n', out);
        hr = VarR4FromStr(b, 0x409, 0, &f);
        fprintf(out, "VarR4FromStr \"%s\": hr %08lX %.9g\n", *t, hr, f);
        VariantInit(&src);
        VariantInit(&dst);
        V_VT(&src) = VT_BSTR;
        V_BSTR(&src) = b;
        hr = VariantChangeType(&dst, &src, 0, VT_R8);
        fprintf(out, "VariantChangeType R8 \"%s\": hr %08lX vt %u %.17g\n", *t, hr, V_VT(&dst),
                V_VT(&dst) == VT_R8 ? V_R8(&dst) : 0.0);
        SysFreeString(b);
    }
}

static void filters4(void)
{
    filter_doc("pathorder", 0,
               "<r><a id='10'><inf>9</inf></a><b id='b'><inf>B</inf></b>"
               "<c id='9'><inf>10</inf></c><d id='a'>a</d><e id='6'>6</e></r>",
               path_order_patterns);
    automation();
}

/* Equality of strings that CompareString can find equal though they
 * differ, white space around a node on the right, "&O", and filters
 * that test a node alone. */
static const char *const equal_patterns[] = {
    "*[@id='ae']", "*[@id $ieq$ 'AE']", "*[@id='ss']", "*[@id='e']", "*[@id $ieq$ 'E']",
    "*[@id $lt$ 'af']", "*[@id=7]", "*[@id=inf]", "*[@id=@other]", "*[.]", "*[text()]",
    "*[@id]", NULL};

/* Joining comparisons. */
static const char *const join_patterns[] = {
    "*[@id=2 and @id=20]", "*[@id=2 or @id=3 and @id=20]", "*[@id=3 and @id=20 or @id=2]",
    "*[(@id=2 or @id=3) and @v='y']", "*[$not$ @id=2]", "*[$not$ @id='2']",
    "*[not(@id=2)]", "*[@id=2 or @id!=2]", "*[$not$ (@id=2 or @id=20)]",
    "*[@id $and$ @v]", "*[$not$ @v]", "*[@id=2 $or$ $not$ @v]", "*[@id=2 AND @id=2]",
    "*[@id=2 and]", "*[@id=20 $and$ $not$ @id=2]", "*[@id>1 and @id<5]",
    "*[$not$ $not$ @id=2]", NULL};

/* Shapes of filters no other case has. */
static const char *const shape_patterns[] = {
    "*[2=@id]", "*['2'=@id]", "*[@id $EQ$ 2]", "*[@id$gt$1]", "*[@id=-  2]", "*[@id=-\t2]",
    "*[node()=2]", "*[s/t=2]", "*[@id=s/t]", "*[@id=..]", "*[..=2]", "*[@id = 2 ]",
    "*[ @id=2]", NULL};

/* VarNumFromParseNum and VariantChangeType to VT_BOOL of "1e400". */
static void overflow(void)
{
    BSTR b = B("1e400");
    NUMPARSE np;
    BYTE dig[30];
    VARIANT v, s;
    HRESULT hr;
    static const ULONG bits[] = {VTBIT_R8, VTBIT_R4 | VTBIT_R8, VTBIT_R4, VTBIT_I4 | VTBIT_R8,
                                 VTBIT_DECIMAL | VTBIT_R8};
    int i;
    for (i = 0; i < 5; i++) {
        memset(&np, 0, sizeof(np));
        np.cDig = sizeof(dig);
        np.dwInFlags = NUMPRS_STD;
        VarParseNumFromStr(b, 0x409, 0, &np, dig);
        VariantInit(&v);
        V_VT(&v) = 0x55;
        hr = VarNumFromParseNum(&np, dig, bits[i], &v);
        fprintf(out, "VarNumFromParseNum \"1e400\" bits %08lX: hr %08lX vt %u %.17g\n", bits[i], hr,
                V_VT(&v), V_VT(&v) == VT_R8 ? V_R8(&v) : 0.0);
    }
    VariantInit(&s);
    V_VT(&s) = VT_BSTR;
    V_BSTR(&s) = b;
    VariantInit(&v);
    hr = VariantChangeType(&v, &s, 0, VT_BOOL);
    fprintf(out, "VariantChangeType VT_BOOL \"1e400\": hr %08lX vt %u %d\n", hr, V_VT(&v),
            V_VT(&v) == VT_BOOL ? V_BOOL(&v) : 0);
    SysFreeString(b);
}

static void filters5(void)
{
    filter_doc("equal", 0,
               "<r><a id='\xE6'/><b id='\xC6'/><c id='\xDF'/><d id='e&#x301;'/><e id='\xE9'/>"
               "<f id='&amp;O7'/><g id='2'><inf> 2 </inf></g><h id='w' other=' w '/>"
               "<i id='ae'/><j/><k> </k><l>t</l></r>",
               equal_patterns);
    filter_doc("equal", 1,
               "<r><a id='\xE6'/><b id='\xC6'/><c id='\xDF'/><d id='e&#x301;'/><e id='\xE9'/>"
               "<f id='&amp;O7'/><g id='2'><inf> 2 </inf></g><h id='w' other=' w '/>"
               "<i id='ae'/><j/><k> </k><l>t</l></r>",
               equal_patterns);
    filter_doc("join", 0,
               "<r><a id='2' v='y'/><b id='20'/><c id='x'/><d id='3' v='y'/><e/><f id='2'/></r>",
               join_patterns);
    filter_doc("shapes", 0,
               "<r><a id='2'><s><t>2</t></s></a><b id='-2'/><c id='3'/><d id='1'>2</d></r>",
               shape_patterns);
    overflow();
}

/* Combining marks, letters outside code page 1252 and white space
 * around a string: a node compared with another node, so that the
 * pattern itself holds no such character. */
static const char *const mark_patterns[] = {
    "*[@id=@other]", "*[@id $lt$ @other]", "*[@id $gt$ @other]", "*[@id $ieq$ @other]",
    "*[@id='2']", NULL};

/* `..` as an operand, and alone. */
static const char *const parent_patterns[] = {"*[@id=..]", "*[..='x']", "*[..]", NULL};

/* Paths of two steps as an operand: which node is the first. */
static const char *const path2_patterns[] = {
    "*[s/t=2]", "*[@id=s/t]", "*[s/t='z']", "*[s/t!='y']", "*[s/t]", NULL};

/* An index and a condition on one step, in both orders. */
static const char *const mixed_patterns[] = {
    "*[0][@id=2]", "*[@id=2][0]", "*[@id=2][1]", "*[1][@id=2]", NULL};

/* More shapes: constants on the left, nodes alone, keywords and
 * operands with a filter or `//`. */
static const char *const shape2_patterns[] = {
    "*[2<@id]", "*[2!=@id]", "*[2 $eq$ @id]", "*['2' $ieq$ @id]", "*[node()]", "*[@id=node()]",
    "*[@id=2and @v]", "*[$not$ not(@id=2)]", "*[not (@id=2)]", "*[@id=s[0]]", "*[@id=.//t]",
    "*[.//t]", "*[2=s/t]", NULL};

/* VT_BOOL of fractions, and exponents past an i32 or with a sign
 * after "d". */
static const char *const bool_texts[] = {"0.4", "0.5", "-0.4", "1.5", "1e-400", "-1e400",
                                         "1e99999999999", "1e2147483648", "2d-1", "2d+1",
                                         NULL};

static void more_automation(void)
{
    const char *const *t;
    for (t = bool_texts; *t; t++) {
        BSTR b = B(*t);
        NUMPARSE np;
        BYTE dig[30];
        double d = 12345.0;
        VARIANT src, dst;
        HRESULT hr;
        memset(&np, 0, sizeof(np));
        np.cDig = sizeof(dig);
        np.dwInFlags = NUMPRS_STD;
        hr = VarParseNumFromStr(b, 0x409, 0, &np, dig);
        fprintf(out, "VarParseNumFromStr \"%s\": hr %08lX flags %08lX used %d pwr10 %d\n", *t,
                hr, np.dwOutFlags, np.cchUsed, np.nPwr10);
        hr = VarR8FromStr(b, 0x409, 0, &d);
        fprintf(out, "VarR8FromStr \"%s\": hr %08lX %.17g\n", *t, hr, d);
        VariantInit(&src);
        V_VT(&src) = VT_BSTR;
        V_BSTR(&src) = b;
        VariantInit(&dst);
        hr = VariantChangeType(&dst, &src, 0, VT_R8);
        fprintf(out, "VariantChangeType R8 \"%s\": hr %08lX vt %u %.17g\n", *t, hr, V_VT(&dst),
                V_VT(&dst) == VT_R8 ? V_R8(&dst) : 0.0);
        VariantInit(&dst);
        hr = VariantChangeType(&dst, &src, 0, VT_BOOL);
        fprintf(out, "VariantChangeType VT_BOOL \"%s\": hr %08lX vt %u %d\n", *t, hr, V_VT(&dst),
                V_VT(&dst) == VT_BOOL ? V_BOOL(&dst) : 0);
        SysFreeString(b);
    }
}

static void filters6(void)
{
    filter_doc("marks", 0,
               "<r><a id='e&#x301;' other='\xE9'/><b id='e&#x300;' other='e&#x301;'/>"
               "<c id='&#x3B1;' other='&#x3B2;'/><d id='&#x416;&#x443;&#x43A;' "
               "other='&#x417;&#x443;&#x431;'/><e id='e' other='e&#x301;'/>"
               "<f id='&#13;2'/><g id='&#160;2'/><h id='2&#13;'/></r>",
               mark_patterns);
    filter_doc("parent", 0, "<r><a id='x'/>x</r>", parent_patterns);
    filter_doc("paths2", 0,
               "<r><a id='2'><s>x<t>2</t></s></a><b><s/><s><t>2</t></s></b>"
               "<c id='y'><s><t>y</t></s><s><t>z</t></s></c></r>",
               path2_patterns);
    filter_doc("mixed", 0, "<r><a id='1'/><b id='2'/><c id='2'/></r>", mixed_patterns);
    filter_doc("shapes2", 0,
               "<r><a id='2' v='y'>2</a><b id='3'><s><t>3</t></s></b><c id='1'/></r>",
               shape2_patterns);
    more_automation();
}

/* Paths of two steps with two nodes under one, a path on the right
 * that matches only on a later node, and a condition on an operand's
 * last step. */
static const char *const path3_patterns[] = {
    "*[s/t='z']", "*[s/t!='y']", "*[@id=.//t]", "*[@id=s/t]", "*[@id!=s/t]",
    "*[@id=s[@v='1']]", NULL};

/* Constants on the left of each ordering operator, with the margin. */
static const char *const margin2_patterns[] = {
    "*[1<@id]", "*[1<=@id]", "*[1>=@id]", "*[1>@id]", "*[1=@id]", "*[0=@id]", "*['b'<@id]",
    "*['b'>@id]", "*[1 $gt$ @id]", "*[1 $ge$ @id]", "*['b' $ilt$ @id]", NULL};

static char deep33[100], deep64[160];
static const char *shape3_patterns[] = {
    "*[2=s/t]", "*[$not$ not (@id=2)]", "*[$not$ (not(@id=5))]", deep33, deep64, NULL};

static void parse_flags(const char *t, ULONG flags)
{
    BSTR b = B(t);
    NUMPARSE np;
    BYTE dig[30];
    HRESULT hr;
    memset(&np, 0, sizeof(np));
    np.cDig = sizeof(dig);
    np.dwInFlags = flags;
    hr = VarParseNumFromStr(b, 0x409, 0, &np, dig);
    fprintf(out, "VarParseNumFromStr \"%s\" in %08lX: hr %08lX cDig %d flags %08lX used %d pwr10 %d\n",
            t, flags, hr, np.cDig, np.dwOutFlags, np.cchUsed, np.nPwr10);
    SysFreeString(b);
}

static void bytes8(const char *label, const char *t, HRESULT hr, double d)
{
    const unsigned char *p = (const unsigned char *)&d;
    int i;
    fprintf(out, "%s \"%s\": hr %08lX bytes", label, t, hr);
    for (i = 7; i >= 0; i--)
        fprintf(out, " %02X", p[i]);
    fputc('\n', out);
}

static const char *const zero_texts[] = {"-0", "-0.0", "-1e-400", NULL};
static const char *const bool2_texts[] = {"True", "false", " TRUE ", "#TRUE#", "\xA0True",
                                          "1e-310", "1e-320", "4.9e-324", NULL};

static void numbers8(void)
{
    const char *const *t;
    BSTR b;
    VARIANT src, dst;
    HRESULT hr;
    for (t = zero_texts; *t; t++) {
        double d = 12345.0;
        b = B(*t);
        hr = VarR8FromStr(b, 0x409, 0, &d);
        bytes8("VarR8FromStr", *t, hr, d);
        VariantInit(&src);
        V_VT(&src) = VT_BSTR;
        V_BSTR(&src) = b;
        VariantInit(&dst);
        hr = VariantChangeType(&dst, &src, 0, VT_R8);
        bytes8("VariantChangeType R8", *t, hr, V_VT(&dst) == VT_R8 ? V_R8(&dst) : 0.0);
        SysFreeString(b);
    }
    parse_flags("1e99999999999", NUMPRS_STD & ~NUMPRS_USE_ALL);
    parse_flags("1e2147483648", NUMPRS_STD & ~NUMPRS_USE_ALL);
    parse_flags("1e-99999999999", NUMPRS_STD);
    parse_flags("0.1e-2147483648", NUMPRS_STD);
    parse_flags("10e2147483647", NUMPRS_STD);
    b = B("1e99999999999");
    VariantInit(&src);
    V_VT(&src) = VT_BSTR;
    V_BSTR(&src) = b;
    VariantInit(&dst);
    hr = VariantChangeType(&dst, &src, 0, VT_I4);
    fprintf(out, "VariantChangeType VT_I4 \"1e99999999999\": hr %08lX vt %u\n", hr, V_VT(&dst));
    SysFreeString(b);
    for (t = bool2_texts; *t; t++) {
        double d = 12345.0;
        b = B(*t);
        hr = VarR8FromStr(b, 0x409, 0, &d);
        /* Bytes: Open Watcom's printf doesn't print subnormals. */
        bytes8("VarR8FromStr", *t, hr, d);
        VariantInit(&src);
        V_VT(&src) = VT_BSTR;
        V_BSTR(&src) = b;
        VariantInit(&dst);
        hr = VariantChangeType(&dst, &src, 0, VT_BOOL);
        fprintf(out, "VariantChangeType VT_BOOL \"%s\": hr %08lX vt %u %d\n", *t, hr, V_VT(&dst),
                V_VT(&dst) == VT_BOOL ? V_BOOL(&dst) : 0);
        SysFreeString(b);
    }
}

static void filters7(void)
{
    int i;
    char *p = deep33;
    *p++ = '*';
    *p++ = '[';
    for (i = 0; i < 33; i++)
        *p++ = '(';
    strcpy(p, "@id");
    p += 3;
    for (i = 0; i < 33; i++)
        *p++ = ')';
    strcpy(p, "]");
    p = deep64;
    *p++ = '*';
    *p++ = '[';
    for (i = 0; i < 64; i++)
        *p++ = '(';
    strcpy(p, "@id");
    p += 3;
    for (i = 0; i < 64; i++)
        *p++ = ')';
    strcpy(p, "]");
    filter_doc("paths3", 0,
               "<r><c id='z'><s><t>y</t><t>z</t></s></c>"
               "<d id='z'><s><t>y</t></s><s><t>z</t></s></d>"
               "<e id='y'><s><t>y</t></s><s><t>z</t></s></e>"
               "<x id='2'><s v='0'>1</s><s v='1'>2</s></x></r>",
               path3_patterns);
    filter_doc("margin2", 0,
               "<r><a id='1e400'/><b id='-1e400'/><c id='1.0000005'/><d id='b'/><e id='a'/>"
               "<f id='0.9999995'/><g id='2'/></r>",
               margin2_patterns);
    filter_doc("shapes3", 0, "<r><x id='5'><s><t>2</t></s></x><y id='3'/></r>",
               (const char *const *)shape3_patterns);
    numbers8();
}

/* A path on the right under "//" whose first node in document order
 * isn't the shallowest, longer paths beside a constant on the left,
 * left paths of "./", "../" and ".//" steps, and a finite margin. */
static const char *const path4_patterns[] = {
    "*[@id=.//t]", "*[2=s/t]", "*[1=s/t]", "*[./v=3]", "*[.//t='z']", "*[../q=7]",
    "*[1000000=@id]", "*[@id=1000000]", NULL};

static char deep100[220], deep128[280], deep129[280], deep200[420], deep1000[2020],
    nest40[420];
static const char *depth_patterns[] = {deep100, deep128, deep129, deep200, deep1000, nest40,
                                       NULL};

static void deep_parens(char *p, int n)
{
    int i;
    *p++ = '*';
    *p++ = '[';
    for (i = 0; i < n; i++)
        *p++ = '(';
    strcpy(p, "@id");
    p += 3;
    for (i = 0; i < n; i++)
        *p++ = ')';
    strcpy(p, "]");
}

static void bytes4(const char *label, const char *t, HRESULT hr, float f)
{
    const unsigned char *p = (const unsigned char *)&f;
    int i;
    fprintf(out, "%s \"%s\": hr %08lX bytes", label, t, hr);
    for (i = 3; i >= 0; i--)
        fprintf(out, " %02X", p[i]);
    fputc('\n', out);
}

static const char *const exp_texts[] = {"12e2147483647", "1.5e-2147483648", "1e2147483647",
                                        "0e99999999999", "1.0e-2147483648", "1e-99999999999",
                                        "0.1e-2147483648", "10e2147483647", "&H123x", NULL};
static const char *const zero4_texts[] = {"-0", "-1e-400", "(0)", "0-", NULL};
static const char *const bool3_texts[] = {"#FALSE#", "#false#", "#true#", "TRUE", "FALSE",
                                          NULL};

static void numbers10(void)
{
    const char *const *t;
    BSTR b;
    VARIANT src, dst;
    HRESULT hr;
    for (t = exp_texts; *t; t++) {
        double d = 12345.0;
        parse_flags(*t, NUMPRS_STD & ~NUMPRS_USE_ALL);
        parse_flags(*t, NUMPRS_STD);
        b = B(*t);
        hr = VarR8FromStr(b, 0x409, 0, &d);
        bytes8("VarR8FromStr", *t, hr, d);
        SysFreeString(b);
    }
    {
        /* Too many hexadecimal digits for the room, then a stray letter. */
        BSTR h = B("&H123456x");
        NUMPARSE np;
        BYTE dig[2];
        memset(&np, 0, sizeof(np));
        np.cDig = 2;
        np.dwInFlags = NUMPRS_STD;
        hr = VarParseNumFromStr(h, 0x409, 0, &np, dig);
        fprintf(out, "VarParseNumFromStr \"&H123456x\" cDig 2 in %08lX: hr %08lX flags %08lX used %d\n",
                (ULONG)NUMPRS_STD, hr, np.dwOutFlags, np.cchUsed);
        SysFreeString(h);
        h = B("&H1234567890ABCDEF1234567890ABCDEx");
        {
            LONG l = 12345;
            hr = VarI4FromStr(h, 0x409, 0, &l);
            fprintf(out, "VarI4FromStr \"&H1234567890ABCDEF1234567890ABCDEx\": hr %08lX\n", hr);
        }
        SysFreeString(h);
    }
    for (t = zero4_texts; *t; t++) {
        float f = 12345.0f;
        double d = 12345.0;
        b = B(*t);
        hr = VarR4FromStr(b, 0x409, 0, &f);
        bytes4("VarR4FromStr", *t, hr, f);
        hr = VarR8FromStr(b, 0x409, 0, &d);
        bytes8("VarR8FromStr", *t, hr, d);
        VariantInit(&src);
        V_VT(&src) = VT_BSTR;
        V_BSTR(&src) = b;
        VariantInit(&dst);
        hr = VariantChangeType(&dst, &src, 0, VT_R4);
        bytes4("VariantChangeType R4", *t, hr, V_VT(&dst) == VT_R4 ? V_R4(&dst) : 0.0f);
        SysFreeString(b);
    }
    for (t = bool3_texts; *t; t++) {
        b = B(*t);
        VariantInit(&src);
        V_VT(&src) = VT_BSTR;
        V_BSTR(&src) = b;
        VariantInit(&dst);
        hr = VariantChangeType(&dst, &src, 0, VT_BOOL);
        fprintf(out, "VariantChangeType VT_BOOL \"%s\": hr %08lX vt %u %d\n", *t, hr, V_VT(&dst),
                V_VT(&dst) == VT_BOOL ? V_BOOL(&dst) : 0);
        SysFreeString(b);
    }
}

static void filters8(void)
{
    int i;
    char *p;
    deep_parens(deep100, 100);
    deep_parens(deep128, 128);
    deep_parens(deep129, 129);
    deep_parens(deep200, 200);
    deep_parens(deep1000, 1000);
    /* Filters nested 40 deep: *[s[s[...[s]...]]]. */
    p = nest40;
    *p++ = '*';
    for (i = 0; i < 40; i++) {
        *p++ = '[';
        *p++ = 's';
    }
    for (i = 0; i < 40; i++)
        *p++ = ']';
    *p = 0;
    filter_doc("paths4", 0,
               "<r><x id='1'><u><t>1</t></u><t>2</t></x>"
               "<c><s><t>1</t><t>2</t></s></c>"
               "<d><s><t>1</t></s><s><t>2</t></s></d>"
               "<b><v>2</v><v>3</v></b>"
               "<e><s><t>y</t><t>z</t></s></e>"
               "<g id='999999'/><h id='1000001'/></r>",
               path4_patterns);
    filter_doc("depth", 0, "<r><x id='5'><s><s/></s></x><y id='3'/></r>",
               (const char *const *)depth_patterns);
    numbers10();
}

/* Where an exponent stops being read. */
static const char *const exp2_texts[] = {
    "1e2147483646", "1e2147483640", "1e2147483639", "1e2147483638", "1e999999999",
    "1e214748364", "1e214748365", "1e2000000000", "1e-2147483647", "1e-2147483640",
    "1e-2147483639", "1e-999999999", "1e-214748365", "1.5e-214748364", "0.1e2147483639",
    "10e2147483638", "1e0000000000002", NULL};

static void numbers11(void)
{
    const char *const *t;
    const char *const hex[] = {"&H123456", "&H123456x", NULL};
    for (t = exp2_texts; *t; t++)
        parse_flags(*t, NUMPRS_STD & ~NUMPRS_USE_ALL);
    for (t = hex; *t; t++) {
        BSTR h = B(*t);
        NUMPARSE np;
        BYTE dig[2];
        ULONG f;
        for (f = 0; f < 2; f++) {
            HRESULT hr;
            memset(&np, 0, sizeof(np));
            np.cDig = 2;
            np.dwInFlags = f ? NUMPRS_STD : (NUMPRS_STD & ~NUMPRS_USE_ALL);
            hr = VarParseNumFromStr(h, 0x409, 0, &np, dig);
            fprintf(out, "VarParseNumFromStr \"%s\" cDig 2 in %08lX: hr %08lX cDig %d flags %08lX used %d pwr10 %d\n",
                    *t, np.dwInFlags, hr, np.cDig, np.dwOutFlags, np.cchUsed, np.nPwr10);
        }
        SysFreeString(h);
    }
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
        filters();
        filters2();
        filters3();
        filters4();
        filters5();
        filters6();
        filters7();
        filters8();
        numbers11();
    }
    fprintf(out, "done\n");
    fclose(out);
    CoUninitialize();
    return 0;
}
