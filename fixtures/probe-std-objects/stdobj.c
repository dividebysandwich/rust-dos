/* STDOBJ.EXE: whether Windows 98 SE makes OLE's standard picture and
   font objects (StdPicture, StdFont) through CoCreateInstance and
   OleLoadFromStream, as Visual Basic's runtime does for the pictures
   and fonts of the controls on a form, and what the new objects hold.
   Writes C:\PRB\PRB.TXT. Built without the C runtime (build.sh). */
#define COBJMACROS
#include <windows.h>
#include <ole2.h>
#include <olectl.h>

static HANDLE log;

static void put(const char *fmt, ...)
{
    char line[512];
    DWORD w;
    int n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(line, fmt, ap);
    va_end(ap);
    WriteFile(log, line, n, &w, 0);
}

static const GUID clsid_picture = {0x0BE35204, 0x8F91, 0x11CE,
                                   {0x9D, 0xE3, 0x00, 0xAA, 0x00, 0x4B, 0xB8, 0x51}};
static const GUID clsid_font = {0x0BE35203, 0x8F91, 0x11CE,
                                {0x9D, 0xE3, 0x00, 0xAA, 0x00, 0x4B, 0xB8, 0x51}};
static const GUID iid_unknown = {0x00000000, 0x0000, 0x0000,
                                 {0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
static const GUID iid_persist_stream = {0x00000109, 0x0000, 0x0000,
                                        {0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
static const GUID iid_class_factory = {0x00000001, 0x0000, 0x0000,
                                       {0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
static const GUID iid_picture = {0x7BF80980, 0xBF32, 0x101A,
                                 {0x8B, 0xBB, 0x00, 0xAA, 0x00, 0x30, 0x0C, 0xAB}};
static const GUID iid_picture_disp = {0x7BF80981, 0xBF32, 0x101A,
                                      {0x8B, 0xBB, 0x00, 0xAA, 0x00, 0x30, 0x0C, 0xAB}};
static const GUID iid_font = {0xBEF6E002, 0xA874, 0x101A,
                              {0x8B, 0xBA, 0x00, 0xAA, 0x00, 0x30, 0x0C, 0xAB}};
static const GUID iid_font_disp = {0xBEF6E003, 0xA874, 0x101A,
                                   {0x8B, 0xBA, 0x00, 0xAA, 0x00, 0x30, 0x0C, 0xAB}};

static int same(const GUID *a, const GUID *b)
{
    const DWORD *x = (const DWORD *)a, *y = (const DWORD *)b;
    return x[0] == y[0] && x[1] == y[1] && x[2] == y[2] && x[3] == y[3];
}

static void reg(const char *what, const char *key)
{
    char value[260];
    LONG size = sizeof(value);
    LONG r = RegQueryValueA(HKEY_CLASSES_ROOT, key, value, &size);
    if (r == 0)
        put("%s: %s = \"%s\"\r\n", what, key, value);
    else
        put("%s: %s: error %ld\r\n", what, key, r);
}

static void picture_info(const char *what, IPicture *p)
{
    SHORT type = -2;
    OLE_XSIZE_HIMETRIC w = -1;
    OLE_YSIZE_HIMETRIC h = -1;
    OLE_HANDLE handle = 0;
    DWORD attr = 0xFFFFFFFF;
    HRESULT ht = IPicture_get_Type(p, &type);
    HRESULT hw = IPicture_get_Width(p, &w);
    HRESULT hh = IPicture_get_Height(p, &h);
    HRESULT hd = IPicture_get_Handle(p, &handle);
    HRESULT ha = IPicture_get_Attributes(p, &attr);
    put("%s: get_Type %08lX type %d, get_Width %08lX %ld, get_Height %08lX %ld,"
        " get_Handle %08lX %s, get_Attributes %08lX %lX\r\n",
        what, ht, type, hw, w, hh, h, hd, handle ? "nonzero" : "zero", ha, attr);
}

static void font_info(const char *what, IFont *f)
{
    BSTR name = 0;
    CY size;
    BOOL bold = 7, italic = 7;
    SHORT weight = -1, charset = -1;
    HFONT hf = 0;
    char narrow[64];
    HRESULT hn = IFont_get_Name(f, &name);
    HRESULT hs, hb, hi, hw, hc, hh;
    size.int64 = -1;
    hs = IFont_get_Size(f, &size);
    hb = IFont_get_Bold(f, &bold);
    hi = IFont_get_Italic(f, &italic);
    hw = IFont_get_Weight(f, &weight);
    hc = IFont_get_Charset(f, &charset);
    hh = IFont_get_hFont(f, &hf);
    narrow[0] = 0;
    if (name)
        WideCharToMultiByte(CP_ACP, 0, name, -1, narrow, sizeof(narrow), 0, 0);
    put("%s: get_Name %08lX \"%s\", get_Size %08lX %ld, get_Bold %08lX %d,"
        " get_Italic %08lX %d, get_Weight %08lX %d, get_Charset %08lX %d,"
        " get_hFont %08lX %s\r\n",
        what, hn, narrow, hs, (LONG)size.int64, hb, bold, hi, italic, hw, weight, hc,
        charset, hh, hf ? "nonzero" : "zero");
    if (name)
        SysFreeString(name);
}

/* A 2 by 1, 24-bit BMP file, as VB keeps a picture: "lt", 0, 0, the
   file's length, then the file. */
static void write_picture_stream(IStream *s)
{
    static const BYTE bmp[] = {
        'B', 'M', 62, 0, 0, 0, 0, 0, 0, 0, 54, 0, 0, 0,
        40, 0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0, 1, 0, 24, 0, 0, 0, 0, 0,
        8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0x00, 0x00, 0xFF, 0x00, 0xFF, 0x00, 0, 0,
    };
    DWORD header[2] = {0x0000746C, sizeof(bmp)};
    WriteClassStm(s, &clsid_picture);
    IStream_Write(s, header, 8, 0);
    IStream_Write(s, bmp, sizeof(bmp), 0);
}

static void to_start(IStream *s)
{
    LARGE_INTEGER zero;
    zero.QuadPart = 0;
    IStream_Seek(s, zero, STREAM_SEEK_SET, 0);
}

static void position(const char *what, IStream *s)
{
    LARGE_INTEGER zero;
    ULARGE_INTEGER at;
    zero.QuadPart = 0;
    at.QuadPart = 0;
    IStream_Seek(s, zero, STREAM_SEEK_CUR, &at);
    put("%s: stream at %lu\r\n", what, at.LowPart);
}

static void create(const char *what, const GUID *clsid, const GUID *iid, DWORD ctx)
{
    IUnknown *u = 0;
    HRESULT hr = CoCreateInstance(clsid, 0, ctx, iid, (void **)&u);
    put("%s: CoCreateInstance ctx %lX: %08lX, %s\r\n", what, ctx, hr, u ? "object" : "null");
    if (u)
        IUnknown_Release(u);
}

void start(void)
{
    HRESULT hr;
    IUnknown *u;
    IPicture *pic;
    IFont *font;
    IStream *s;
    IClassFactory *cf;
    CLSID got;

    CreateDirectoryA("C:\\PRB", 0);
    log = CreateFileA("C:\\PRB\\PRB.TXT", GENERIC_WRITE, 0, 0, CREATE_ALWAYS, 0, 0);
    put("GetVersion %08lX\r\n", GetVersion());
    put("OleInitialize: %08lX\r\n", OleInitialize(0));

    reg("picture", "CLSID\\{0BE35204-8F91-11CE-9DE3-00AA004BB851}");
    reg("picture", "CLSID\\{0BE35204-8F91-11CE-9DE3-00AA004BB851}\\InprocServer32");
    reg("picture", "CLSID\\{0BE35204-8F91-11CE-9DE3-00AA004BB851}\\ProgID");
    reg("picture", "StdPicture\\CLSID");
    reg("font", "CLSID\\{0BE35203-8F91-11CE-9DE3-00AA004BB851}");
    reg("font", "CLSID\\{0BE35203-8F91-11CE-9DE3-00AA004BB851}\\InprocServer32");
    reg("font", "CLSID\\{0BE35203-8F91-11CE-9DE3-00AA004BB851}\\ProgID");
    reg("font", "StdFont\\CLSID");

    /* The interfaces a new object has, through each context. */
    create("picture IUnknown", &clsid_picture, &iid_unknown, CLSCTX_INPROC_SERVER);
    create("picture IPicture", &clsid_picture, &iid_picture, CLSCTX_INPROC_SERVER);
    create("picture IPictureDisp", &clsid_picture, &iid_picture_disp, CLSCTX_INPROC_SERVER);
    create("picture IPersistStream", &clsid_picture, &iid_persist_stream, CLSCTX_INPROC_SERVER);
    create("picture IPicture", &clsid_picture, &iid_picture, CLSCTX_INPROC_HANDLER);
    create("picture IPicture", &clsid_picture, &iid_picture, CLSCTX_LOCAL_SERVER);
    create("picture IPicture", &clsid_picture, &iid_picture, 0x15);
    create("font IUnknown", &clsid_font, &iid_unknown, CLSCTX_INPROC_SERVER);
    create("font IFont", &clsid_font, &iid_font, CLSCTX_INPROC_SERVER);
    create("font IFontDisp", &clsid_font, &iid_font_disp, CLSCTX_INPROC_SERVER);
    create("font IPersistStream", &clsid_font, &iid_persist_stream, CLSCTX_INPROC_SERVER);
    create("font IFont", &clsid_font, &iid_font, CLSCTX_LOCAL_SERVER);

    /* The class objects. */
    cf = 0;
    hr = CoGetClassObject(&clsid_picture, CLSCTX_INPROC_SERVER, 0, &iid_class_factory,
                          (void **)&cf);
    put("picture CoGetClassObject: %08lX, %s\r\n", hr, cf ? "object" : "null");
    if (cf) {
        pic = 0;
        hr = IClassFactory_CreateInstance(cf, 0, &iid_picture, (void **)&pic);
        put("picture factory CreateInstance: %08lX\r\n", hr);
        if (pic)
            IPicture_Release(pic);
        IClassFactory_Release(cf);
    }
    cf = 0;
    hr = CoGetClassObject(&clsid_font, CLSCTX_INPROC_SERVER, 0, &iid_class_factory,
                          (void **)&cf);
    put("font CoGetClassObject: %08lX, %s\r\n", hr, cf ? "object" : "null");
    if (cf)
        IClassFactory_Release(cf);

    /* What a new picture holds. */
    pic = 0;
    hr = CoCreateInstance(&clsid_picture, 0, CLSCTX_INPROC_SERVER, &iid_picture,
                          (void **)&pic);
    if (pic) {
        IPersistStream *ps = 0;
        picture_info("new picture", pic);
        IPicture_QueryInterface(pic, &iid_persist_stream, (void **)&ps);
        if (ps) {
            hr = IPersistStream_GetClassID(ps, &got);
            put("new picture GetClassID: %08lX, %s\r\n", hr,
                same(&got, &clsid_picture) ? "StdPicture" : "other");
            /* Load into the new object, as OleLoadFromStream does. */
            CreateStreamOnHGlobal(0, TRUE, &s);
            write_picture_stream(s);
            to_start(s);
            ReadClassStm(s, &got);
            hr = IPersistStream_Load(ps, s);
            put("new picture Load: %08lX\r\n", hr);
            position("new picture Load", s);
            picture_info("new picture after Load", pic);
            /* A second Load into the same object. */
            to_start(s);
            ReadClassStm(s, &got);
            hr = IPersistStream_Load(ps, s);
            put("new picture second Load: %08lX\r\n", hr);
            IStream_Release(s);
            IPersistStream_Release(ps);
        }
        IPicture_Release(pic);
    }

    /* OleLoadFromStream, as VB's runtime calls it. */
    CreateStreamOnHGlobal(0, TRUE, &s);
    write_picture_stream(s);
    to_start(s);
    pic = 0;
    hr = OleLoadFromStream(s, &iid_picture, (void **)&pic);
    put("OleLoadFromStream picture: %08lX, %s\r\n", hr, pic ? "object" : "null");
    position("OleLoadFromStream picture", s);
    if (pic) {
        picture_info("loaded picture", pic);
        IPicture_Release(pic);
    }
    IStream_Release(s);

    /* An empty picture: "lt" and a length of 0. */
    CreateStreamOnHGlobal(0, TRUE, &s);
    {
        DWORD header[2] = {0x0000746C, 0};
        WriteClassStm(s, &clsid_picture);
        IStream_Write(s, header, 8, 0);
    }
    to_start(s);
    pic = 0;
    hr = OleLoadFromStream(s, &iid_picture, (void **)&pic);
    put("OleLoadFromStream empty picture: %08lX, %s\r\n", hr, pic ? "object" : "null");
    if (pic) {
        picture_info("empty picture", pic);
        IPicture_Release(pic);
    }
    IStream_Release(s);

    /* What a new font holds. */
    font = 0;
    hr = CoCreateInstance(&clsid_font, 0, CLSCTX_INPROC_SERVER, &iid_font, (void **)&font);
    if (font) {
        font_info("new font", font);
        IFont_Release(font);
    }

    /* A font saved with OleSaveToStream and loaded back. */
    {
        FONTDESC fd;
        IPersistStream *ps = 0;
        CY size;
        size.int64 = 120000; /* 12 points */
        fd.cbSizeofstruct = sizeof(fd);
        fd.lpstrName = L"Arial";
        fd.cySize = size;
        fd.sWeight = FW_BOLD;
        fd.sCharset = ANSI_CHARSET;
        fd.fItalic = TRUE;
        fd.fUnderline = FALSE;
        fd.fStrikethrough = FALSE;
        font = 0;
        hr = OleCreateFontIndirect(&fd, &iid_font, (void **)&font);
        put("OleCreateFontIndirect: %08lX\r\n", hr);
        if (font) {
            IFont_QueryInterface(font, &iid_persist_stream, (void **)&ps);
            CreateStreamOnHGlobal(0, TRUE, &s);
            hr = OleSaveToStream(ps, s);
            put("OleSaveToStream font: %08lX\r\n", hr);
            position("OleSaveToStream font", s);
            IPersistStream_Release(ps);
            IFont_Release(font);
            to_start(s);
            font = 0;
            hr = OleLoadFromStream(s, &iid_font, (void **)&font);
            put("OleLoadFromStream font: %08lX, %s\r\n", hr, font ? "object" : "null");
            position("OleLoadFromStream font", s);
            if (font) {
                font_info("loaded font", font);
                IFont_Release(font);
            }
            IStream_Release(s);
        }
    }

    OleUninitialize();
    put("done\r\n");
    CloseHandle(log);
    ExitProcess(0);
}
