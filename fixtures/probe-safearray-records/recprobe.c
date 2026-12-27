/* What OLEAUT32 does with records, with arrays of records and with the
 * other SafeArray and VARIANT cases that #3995 changes, where Wine's
 * safearray.c doesn't look. It logs to C:\PRB\RI.TXT and needs no
 * input. The sections:
 *
 * - "dummy": a counting IRecordInfo of the probe's own, which logs each
 *   call made to it, under SafeArrayCreateEx, GetRecordInfo,
 *   SetRecordInfo, PutElement, GetElement, Copy, CopyData, Redim,
 *   DestroyData, Destroy and DestroyDescriptor, and in VARIANTs of
 *   VT_RECORD (VariantClear, VariantCopy, VariantCopyInd).
 * - "desc": SafeArrayAllocDescriptorEx's element size and features for
 *   each VARTYPE, SafeArrayCreate for 64-bit and other types, and how
 *   an array from AllocDescriptorEx treats BSTRs, VARIANTs and
 *   interfaces put in it.
 * - "vt": VariantClear, VariantCopy and VariantChangeType over types a
 *   VARIANT may or may not have.
 * - "chg": VariantChangeType of arrays.
 * - "cpd": SafeArrayCopyData's rules; "cpy": SafeArrayCopy's features
 *   and data; "poi": SafeArrayPtrOfIndex with no indices.
 * - "tlb": a type library made with CreateTypeLib2, and OLEAUT32's own
 *   IRecordInfo over its records: GetRecordInfoFromTypeInfo and
 *   GetRecordInfoFromGuids, each method, arrays of its records and a
 *   VARIANT holding one.
 *
 * Values that depend on where memory is are logged only as whether two
 * pointers are the same, or NULL. */
#define COBJMACROS
#include <windows.h>
#include <ole2.h>
#include <oleauto.h>
#include <stddef.h>

/* No C library: the few functions GCC and the probe call. */
void *memset(void *d, int c, size_t n)
{
    unsigned char *p = d;
    while (n--)
        *p++ = (unsigned char)c;
    return d;
}
void *memmove(void *d, const void *s, size_t n)
{
    unsigned char *p = d;
    const unsigned char *q = s;
    if (p < q)
        while (n--)
            *p++ = *q++;
    else
        while (n--)
            p[n] = q[n];
    return d;
}
void *memcpy(void *d, const void *s, size_t n) { return memmove(d, s, n); }
/* Windows 9x's lstrcmpW does nothing: the probe compares itself. */
static int wcs_cmp(const WCHAR *a, const WCHAR *b)
{
    while (*a && *a == *b)
        a++, b++;
    return *a - *b;
}

int memcmp(const void *a, const void *b, size_t n)
{
    const unsigned char *p = a, *q = b;
    for (; n; n--, p++, q++)
        if (*p != *q)
            return *p - *q;
    return 0;
}

static HANDLE log_file;

static void out(const char *fmt, ...)
{
    char buf[1024];
    DWORD n;
    va_list ap;
    va_start(ap, fmt);
    n = wvsprintfA(buf, fmt, ap);
    va_end(ap);
    WriteFile(log_file, buf, n, &n, NULL);
    WriteFile(log_file, "\r\n", 2, &n, NULL);
    /* Windows 98 writes it out late; a crash would lose the lines. */
    FlushFileBuffers(log_file);
}

static const char *same(const void *a, const void *b)
{
    if (!a)
        return "NULL";
    return a == b ? "same" : "other";
}

/* A counted IUnknown. */
typedef struct {
    IUnknownVtbl *vtbl;
    LONG refs;
} Counted;

static HRESULT STDMETHODCALLTYPE c_qi(IUnknown *t, REFIID r, void **p)
{
    *p = t;
    ((Counted *)t)->refs++;
    return S_OK;
}
static ULONG STDMETHODCALLTYPE c_addref(IUnknown *t) { return ++((Counted *)t)->refs; }
static ULONG STDMETHODCALLTYPE c_release(IUnknown *t) { return --((Counted *)t)->refs; }
static IUnknownVtbl counted_vtbl = {c_qi, c_addref, c_release};

/* The probe's own IRecordInfo: records of 8 bytes, two longs. It logs
 * each call; RecordCopy copies the bytes, RecordClear and RecordInit
 * fill the record with 0. */
typedef struct {
    IRecordInfoVtbl *vtbl;
    LONG refs;
    char name;
} Dummy;

#define D(t) ((Dummy *)(t))
static const char *tag(void *p);

static HRESULT STDMETHODCALLTYPE d_qi(IRecordInfo *t, REFIID r, void **p)
{
    out("    %c QueryInterface", D(t)->name);
    *p = t;
    D(t)->refs++;
    return S_OK;
}
static ULONG STDMETHODCALLTYPE d_addref(IRecordInfo *t)
{
    out("    %c AddRef -> %ld", D(t)->name, D(t)->refs + 1);
    return ++D(t)->refs;
}
static ULONG STDMETHODCALLTYPE d_release(IRecordInfo *t)
{
    out("    %c Release -> %ld", D(t)->name, D(t)->refs - 1);
    return --D(t)->refs;
}
static HRESULT STDMETHODCALLTYPE d_init(IRecordInfo *t, PVOID r)
{
    out("    %c RecordInit(%s)", D(t)->name, tag(r));
    if (!IsBadWritePtr(r, 8))
        memset(r, 0, 8);
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE d_clear(IRecordInfo *t, PVOID r)
{
    out("    %c RecordClear(%s)", D(t)->name, tag(r));
    if (!IsBadWritePtr(r, 8))
        memset(r, 0, 8);
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE d_copy(IRecordInfo *t, PVOID from, PVOID to)
{
    out("    %c RecordCopy(%s, %s)", D(t)->name, tag(from), tag(to));
    if (IsBadReadPtr(from, 8) || IsBadWritePtr(to, 8))
        out("      (an address that can't be read or written)");
    else
        memmove(to, from, 8);
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE d_guid(IRecordInfo *t, GUID *g)
{
    out("    %c GetGuid", D(t)->name);
    memset(g, 0x11, sizeof *g);
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE d_name(IRecordInfo *t, BSTR *n)
{
    out("    %c GetName", D(t)->name);
    *n = NULL;
    return E_NOTIMPL;
}
static HRESULT STDMETHODCALLTYPE d_size(IRecordInfo *t, ULONG *n)
{
    out("    %c GetSize", D(t)->name);
    *n = 8;
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE d_ti(IRecordInfo *t, ITypeInfo **p)
{
    out("    %c GetTypeInfo", D(t)->name);
    *p = NULL;
    return E_NOTIMPL;
}
static HRESULT STDMETHODCALLTYPE d_getf(IRecordInfo *t, PVOID r, LPCOLESTR n, VARIANT *v)
{
    out("    %c GetField", D(t)->name);
    return E_NOTIMPL;
}
static HRESULT STDMETHODCALLTYPE d_getfnc(IRecordInfo *t, PVOID r, LPCOLESTR n, VARIANT *v,
                                          PVOID *p)
{
    out("    %c GetFieldNoCopy", D(t)->name);
    return E_NOTIMPL;
}
static HRESULT STDMETHODCALLTYPE d_putf(IRecordInfo *t, ULONG f, PVOID r, LPCOLESTR n, VARIANT *v)
{
    out("    %c PutField", D(t)->name);
    return E_NOTIMPL;
}
static HRESULT STDMETHODCALLTYPE d_putfnc(IRecordInfo *t, ULONG f, PVOID r, LPCOLESTR n,
                                          VARIANT *v)
{
    out("    %c PutFieldNoCopy", D(t)->name);
    return E_NOTIMPL;
}
static HRESULT STDMETHODCALLTYPE d_names(IRecordInfo *t, ULONG *c, BSTR *n)
{
    out("    %c GetFieldNames", D(t)->name);
    return E_NOTIMPL;
}
static BOOL STDMETHODCALLTYPE d_match(IRecordInfo *t, IRecordInfo *o)
{
    out("    %c IsMatchingType", D(t)->name);
    return TRUE;
}
static PVOID STDMETHODCALLTYPE d_create(IRecordInfo *t)
{
    out("    %c RecordCreate", D(t)->name);
    return NULL;
}
static HRESULT STDMETHODCALLTYPE d_createcopy(IRecordInfo *t, PVOID from, PVOID *to)
{
    out("    %c RecordCreateCopy(%s)", D(t)->name, tag(from));
    *to = NULL;
    return E_NOTIMPL;
}
static HRESULT STDMETHODCALLTYPE d_destroy(IRecordInfo *t, PVOID r)
{
    out("    %c RecordDestroy(%s)", D(t)->name, tag(r));
    return S_OK;
}
static IRecordInfoVtbl dummy_vtbl = {
    d_qi,   d_addref, d_release, d_init,  d_clear,   d_copy,   d_guid,   d_name,
    d_size, d_ti,     d_getf,    d_getfnc, d_putf,   d_putfnc, d_names,  d_match,
    d_create, d_createcopy, d_destroy};

/* Records the dummy's calls name: the probe's own buffers by name, an
 * array's elements by index, anything else as "other". */
static char rec_a[8], rec_b[8], rec_out[8], rec_static[16];
static SAFEARRAY *named_array[3];

static const char *tag(void *p)
{
    static char buf[4][16];
    static int i;
    char *b = buf[i++ & 3];
    int k;
    if (p == rec_a)
        return "a";
    if (p == rec_b)
        return "b";
    if (p == rec_out)
        return "out";
    if (p == rec_static)
        return "static[0]";
    if (p == rec_static + 8)
        return "static[1]";
    for (k = 0; k < 3; k++) {
        SAFEARRAY *s = named_array[k];
        if (s && s->pvData && (char *)p >= (char *)s->pvData &&
            (char *)p < (char *)s->pvData + 8 * s->rgsabound[0].cElements) {
            wsprintfA(b, "%c[%d]", 'P' + k, (int)(((char *)p - (char *)s->pvData) / 8));
            return b;
        }
    }
    return p ? "other" : "NULL";
}

static Dummy dummy1 = {&dummy_vtbl, 1, 'X'};
static Dummy dummy2 = {&dummy_vtbl, 1, 'Y'};

static void features(const char *what, SAFEARRAY *s)
{
    if (!s) {
        out("  %s: NULL", what);
        return;
    }
    out("  %s: fFeatures %04X cbElements %lu cDims %u pvData %s", what, s->fFeatures,
        s->cbElements, s->cDims, s->pvData ? "set" : "NULL");
}

/* A malloc spy that says when the block `watched` is freed through the
   task allocator. It is found with GetProcAddress, so a system without
   CoRegisterMallocSpy runs the rest. */
static void *watched;
static int watched_freed;

static HRESULT STDMETHODCALLTYPE spy_qi(IMallocSpy *t, REFIID r, void **o)
{
    if (IsEqualIID(r, &IID_IUnknown) || IsEqualIID(r, &IID_IMallocSpy)) {
        *o = t;
        return S_OK;
    }
    *o = NULL;
    return E_NOINTERFACE;
}
static ULONG STDMETHODCALLTYPE spy_ref(IMallocSpy *t) { return 2; }
static SIZE_T STDMETHODCALLTYPE spy_prealloc(IMallocSpy *t, SIZE_T n) { return n; }
static void *STDMETHODCALLTYPE spy_postalloc(IMallocSpy *t, void *p) { return p; }
static void *STDMETHODCALLTYPE spy_prefree(IMallocSpy *t, void *p, BOOL s)
{
    if (p && p == watched)
        watched_freed++;
    return p;
}
static void STDMETHODCALLTYPE spy_postfree(IMallocSpy *t, BOOL s) {}
static SIZE_T STDMETHODCALLTYPE spy_prerealloc(IMallocSpy *t, void *p, SIZE_T n, void **o, BOOL s)
{
    *o = p;
    return n;
}
static void *STDMETHODCALLTYPE spy_postrealloc(IMallocSpy *t, void *p, BOOL s) { return p; }
static void *STDMETHODCALLTYPE spy_pregetsize(IMallocSpy *t, void *p, BOOL s) { return p; }
static SIZE_T STDMETHODCALLTYPE spy_postgetsize(IMallocSpy *t, SIZE_T n, BOOL s) { return n; }
static void *STDMETHODCALLTYPE spy_predidalloc(IMallocSpy *t, void *p, BOOL s) { return p; }
static int STDMETHODCALLTYPE spy_postdidalloc(IMallocSpy *t, void *p, BOOL s, int a) { return a; }
static void STDMETHODCALLTYPE spy_premin(IMallocSpy *t) {}
static void STDMETHODCALLTYPE spy_postmin(IMallocSpy *t) {}
static IMallocSpyVtbl spy_vtbl = {
    spy_qi, spy_ref, spy_ref, spy_prealloc, spy_postalloc, spy_prefree, spy_postfree,
    spy_prerealloc, spy_postrealloc, spy_pregetsize, spy_postgetsize, spy_predidalloc,
    spy_postdidalloc, spy_premin, spy_postmin};
static IMallocSpy spy = {&spy_vtbl};
static int have_spy;

static void start_spy(void)
{
    HRESULT(WINAPI * reg)(IMallocSpy *);
    reg = (void *)GetProcAddress(GetModuleHandleA("OLE32.DLL"), "CoRegisterMallocSpy");
    have_spy = reg && SUCCEEDED(reg(&spy));
    out("spy: CoRegisterMallocSpy %s", have_spy ? "registered" : "not there");
}

/* Whether the task allocator freed `p` while `what` ran. */
#define FREED(p, what) (watched = (p), watched_freed = 0, (what), watched = NULL, \
                        have_spy ? (watched_freed ? "freed" : "not freed") : "unknown")

static void child(int n);

static void dummy_section(void)
{
    SAFEARRAYBOUND b2 = {2, 0}, b1 = {1, 0};
    SAFEARRAY *p, *q = NULL, *d;
    IRecordInfo *got = NULL;
    LONG i0 = 0;
    HRESULT hr;
    VARIANT v, w;

    out("dummy: SafeArrayCreateEx(VT_RECORD, 1, [2], X)");
    p = SafeArrayCreateEx(VT_RECORD, 1, &b2, &dummy1);
    named_array[0] = p;
    features("P", p);
    out("  X refs %ld", dummy1.refs);
    hr = SafeArrayGetRecordInfo(p, &got);
    out("dummy: GetRecordInfo %08lX %s, X refs %ld", hr, same(got, &dummy1), dummy1.refs);
    if (got)
        IRecordInfo_Release(got);
    out("dummy: SetRecordInfo(P, Y)");
    hr = SafeArraySetRecordInfo(p, (IRecordInfo *)&dummy2);
    out("  %08lX, X refs %ld, Y refs %ld", hr, dummy1.refs, dummy2.refs);
    out("dummy: SetRecordInfo(P, X)");
    hr = SafeArraySetRecordInfo(p, (IRecordInfo *)&dummy1);
    out("  %08lX, X refs %ld, Y refs %ld", hr, dummy1.refs, dummy2.refs);

    memset(rec_a, 0x41, 8);
    out("dummy: PutElement(P, 0, a)");
    hr = SafeArrayPutElement(p, &i0, rec_a);
    out("  %08lX", hr);
    out("dummy: PutElement(P, 0, a) again");
    hr = SafeArrayPutElement(p, &i0, rec_a);
    out("  %08lX", hr);
    memset(rec_out, 0x55, 8);
    out("dummy: GetElement(P, 0, out)");
    hr = SafeArrayGetElement(p, &i0, rec_out);
    out("  %08lX, out[0] %02X", hr, (BYTE)rec_out[0]);

    out("dummy: SafeArrayCopy(P)");
    hr = SafeArrayCopy(p, &q);
    named_array[1] = q;
    out("  %08lX", hr);
    features("Q", q);
    out("  X refs %ld", dummy1.refs);
    out("dummy: SafeArrayCopyData(P, Q)");
    hr = SafeArrayCopyData(p, q);
    out("  %08lX", hr);
    out("dummy: SafeArrayRedim(P, [1])");
    hr = SafeArrayRedim(p, &b1);
    out("  %08lX", hr);
    out("dummy: SafeArrayRedim(P, [2])");
    hr = SafeArrayRedim(p, &b2);
    out("  %08lX", hr);
    out("dummy: SafeArrayDestroyData(Q)");
    hr = SafeArrayDestroyData(q);
    out("  %08lX, pvData %s, X refs %ld", hr, q->pvData ? "set" : "NULL", dummy1.refs);
    out("dummy: SafeArrayDestroy(Q)");
    hr = SafeArrayDestroy(q);
    named_array[1] = NULL;
    out("  %08lX, X refs %ld", hr, dummy1.refs);
    out("dummy: SafeArrayDestroy(P)");
    hr = SafeArrayDestroy(p);
    named_array[0] = NULL;
    out("  %08lX, X refs %ld", hr, dummy1.refs);

    out("dummy: AllocDescriptorEx(VT_RECORD, 1), SetRecordInfo X, DestroyDescriptor");
    hr = SafeArrayAllocDescriptorEx(VT_RECORD, 1, &d);
    out("  %08lX", hr);
    features("D", d);
    hr = SafeArraySetRecordInfo(d, (IRecordInfo *)&dummy1);
    out("  SetRecordInfo %08lX, X refs %ld", hr, dummy1.refs);
    hr = SafeArrayDestroyDescriptor(d);
    out("  DestroyDescriptor %08lX, X refs %ld", hr, dummy1.refs);

    /* Windows 98 SE copies records from where no data is: it may
       fault, so this runs in a process of its own. */
    out("dummy: a descriptor of records with no data, SafeArrayCopy (in a process of its own)");
    child(4);
    hr = SafeArrayAllocDescriptorEx(VT_RECORD, 1, &d);
    d->cbElements = 8;
    d->rgsabound[0] = b2;
    SafeArraySetRecordInfo(d, (IRecordInfo *)&dummy1);

    out("dummy: a FADF_STATIC descriptor of records, DestroyData");
    d->fFeatures |= FADF_STATIC;
    d->pvData = rec_static;
    memset(rec_static, 0x33, 16);
    hr = SafeArrayDestroyData(d);
    out("  %08lX, pvData %s, static bytes %02X %02X", hr, d->pvData ? "same" : "NULL",
        (BYTE)rec_static[0], (BYTE)rec_static[8]);
    d->fFeatures &= ~FADF_STATIC;
    d->pvData = NULL;
    SafeArrayDestroyDescriptor(d);
    out("  X refs %ld", dummy1.refs);

    out("dummy: VARIANT VT_RECORD of a, X: VariantCopy");
    VariantInit(&v);
    VariantInit(&w);
    V_VT(&v) = VT_RECORD;
    V_RECORD(&v) = rec_a;
    V_RECORDINFO(&v) = (IRecordInfo *)&dummy1;
    hr = VariantCopy(&w, &v);
    out("  %08lX, vt %04X, pvRecord %s, pRecInfo %s, X refs %ld", hr, V_VT(&w),
        same(V_RECORD(&w), rec_a), same(V_RECORDINFO(&w), &dummy1), dummy1.refs);
    out("dummy: VariantClear of the copy");
    {
        const char *f = FREED(V_RECORD(&w), hr = VariantClear(&w));
        out("  %08lX, vt %04X, X refs %ld, the copy's block %s", hr, V_VT(&w), dummy1.refs, f);
    }
    out("dummy: VariantClear of VT_RECORD a, X (not a copy)");
    dummy1.refs++;
    {
        const char *f = FREED(rec_a, hr = VariantClear(&v));
        out("  %08lX, vt %04X, X refs %ld, a %s", hr, V_VT(&v), dummy1.refs, f);
    }
    out("dummy: VariantCopyInd of VT_BYREF|VT_RECORD");
    V_VT(&v) = VT_BYREF | VT_RECORD;
    V_RECORD(&v) = rec_a;
    V_RECORDINFO(&v) = (IRecordInfo *)&dummy1;
    hr = VariantCopyInd(&w, &v);
    out("  %08lX, vt %04X, X refs %ld", hr, V_VT(&w), dummy1.refs);
    out("dummy: VariantCopy of VT_RECORD a with no IRecordInfo");
    V_VT(&v) = VT_RECORD;
    V_RECORD(&v) = rec_a;
    V_RECORDINFO(&v) = NULL;
    VariantInit(&w);
    hr = VariantCopy(&w, &v);
    out("  %08lX, vt %04X", hr, V_VT(&w));
    out("dummy: VariantCopy of VT_RECORD|VT_BYREF a, X");
    V_VT(&v) = VT_RECORD | VT_BYREF;
    V_RECORDINFO(&v) = (IRecordInfo *)&dummy1;
    VariantInit(&w);
    hr = VariantCopy(&w, &v);
    out("  %08lX, vt %04X, X refs %ld", hr, V_VT(&w), dummy1.refs);
    out("dummy: VariantClear of VT_RECORD with no IRecordInfo");
    V_VT(&v) = VT_RECORD;
    V_RECORD(&v) = rec_a;
    V_RECORDINFO(&v) = NULL;
    hr = VariantClear(&v);
    out("  %08lX, vt %04X", hr, V_VT(&v));
}

static void desc_section(void)
{
    static const VARTYPE extra[] = {VT_I8, VT_UI8, VT_R8, VT_DECIMAL, VT_INT, VT_UINT, VT_I1,
                                    VT_RECORD, VT_VARIANT, VT_UNKNOWN};
    SAFEARRAYBOUND b2 = {2, 0};
    SAFEARRAY *s;
    HRESULT hr;
    LONG i0 = 0;
    VARTYPE vt, got;
    int k;
    Counted obj = {&counted_vtbl, 1};
    IUnknown *pu = NULL;
    BSTR str, back = NULL;
    VARIANT v, vb;

    for (vt = 0; vt <= 73; vt++) {
        s = NULL;
        hr = SafeArrayAllocDescriptorEx(vt, 1, &s);
        got = 0xFFFF;
        if (s)
            SafeArrayGetVartype(s, &got);
        out("desc: AllocDescriptorEx(%u) %08lX fFeatures %04X cbElements %lu vartype %u", vt, hr,
            s ? s->fFeatures : 0, s ? s->cbElements : 0, got);
        if (s)
            SafeArrayDestroyDescriptor(s);
    }
    for (k = 0; k < (int)(sizeof extra / sizeof extra[0]); k++) {
        s = SafeArrayCreate(extra[k], 1, &b2);
        out("desc: SafeArrayCreate(%u) %s fFeatures %04X cbElements %lu", extra[k],
            s ? "made" : "NULL", s ? s->fFeatures : 0, s ? s->cbElements : 0);
        if (s)
            SafeArrayDestroy(s);
    }

    out("desc: AllocDescriptorEx(VT_UNKNOWN), cbElements 4, AllocData");
    SafeArrayAllocDescriptorEx(VT_UNKNOWN, 1, &s);
    s->cbElements = 4;
    s->rgsabound[0] = b2;
    hr = SafeArrayAllocData(s);
    out("  AllocData %08lX fFeatures %04X", hr, s->fFeatures);
    hr = SafeArrayPutElement(s, &i0, &obj);
    out("  PutElement %08lX, refs %ld", hr, obj.refs);
    hr = SafeArrayGetElement(s, &i0, &pu);
    out("  GetElement %08lX, %s, refs %ld", hr, same(pu, &obj), obj.refs);
    hr = SafeArrayDestroy(s);
    out("  Destroy %08lX, refs %ld", hr, obj.refs);

    out("desc: AllocDescriptorEx(VT_BSTR), cbElements 4, AllocData");
    SafeArrayAllocDescriptorEx(VT_BSTR, 1, &s);
    s->cbElements = 4;
    s->rgsabound[0] = b2;
    hr = SafeArrayAllocData(s);
    out("  AllocData %08lX fFeatures %04X", hr, s->fFeatures);
    str = SysAllocString(L"abcd");
    hr = SafeArrayPutElement(s, &i0, str);
    out("  PutElement %08lX, element %s", hr,
        same(((BSTR *)s->pvData)[0], str));
    hr = SafeArrayGetElement(s, &i0, &back);
    out("  GetElement %08lX, %s, %s", hr, same(back, str),
        back && back != str && !IsBadReadPtr(back, 8) && !wcs_cmp(back, L"abcd") ? "abcd"
                                                                                  : "not abcd");
    SafeArrayDestroy(s);

    out("desc: AllocDescriptorEx(VT_VARIANT), cbElements 16, AllocData");
    SafeArrayAllocDescriptorEx(VT_VARIANT, 1, &s);
    s->cbElements = 16;
    s->rgsabound[0] = b2;
    hr = SafeArrayAllocData(s);
    out("  AllocData %08lX fFeatures %04X", hr, s->fFeatures);
    V_VT(&v) = VT_UNKNOWN;
    V_UNKNOWN(&v) = (IUnknown *)&obj;
    hr = SafeArrayPutElement(s, &i0, &v);
    out("  PutElement %08lX, refs %ld", hr, obj.refs);
    VariantInit(&vb);
    hr = SafeArrayGetElement(s, &i0, &vb);
    out("  GetElement %08lX, vt %u, refs %ld", hr, V_VT(&vb), obj.refs);
    hr = SafeArrayDestroy(s);
    out("  Destroy %08lX, refs %ld", hr, obj.refs);
}

static void vt_section(void)
{
    static const VARTYPE types[] = {
        VT_EMPTY | VT_BYREF, VT_NULL | VT_BYREF, VT_EMPTY | VT_ARRAY, VT_NULL | VT_ARRAY, 15,
        15 | VT_BYREF, VT_I4 | VT_RESERVED, VT_I4 | VT_VECTOR, VT_RECORD, VT_RECORD | VT_BYREF,
        VT_RECORD | VT_ARRAY, VT_CLSID, VT_CLSID | VT_BYREF, VT_I8, VT_UI8, VT_I8 | VT_BYREF,
        VT_INT, VT_UINT, VT_I1, VT_UI2, VT_UI4, VT_VOID, VT_HRESULT, VT_PTR, VT_SAFEARRAY,
        VT_CARRAY, VT_USERDEFINED, VT_LPSTR, VT_LPWSTR, 37, 38, VT_FILETIME, VT_BLOB, VT_CF,
        VT_BSTR_BLOB, VT_I4 | VT_ARRAY | VT_BYREF, VT_DECIMAL | VT_BYREF, VT_VARIANT,
        VT_VARIANT | VT_BYREF, VT_VARIANT | VT_ARRAY};
    VARIANT v, w, one;
    HRESULT hc, hp, ht, hf;
    int k;

    for (k = 0; k < (int)(sizeof types / sizeof types[0]); k++) {
        static BYTE zeros[32];
        memset(&v, 0, sizeof v);
        V_VT(&v) = types[k];
        /* A reference points at zeros, an array is NULL. */
        if (types[k] & VT_BYREF)
            V_BYREF(&v) = zeros;
        memset(&w, 0, sizeof w);
        hp = VariantCopy(&w, &v);
        if (V_VT(&w) & VT_ARRAY && !(V_VT(&w) & VT_BYREF) && V_ARRAY(&w))
            out("  (copy holds an array)");
        memset(&w, 0, sizeof w);
        V_VT(&one) = VT_I4;
        V_I4(&one) = 1;
        ht = VariantChangeType(&w, &one, 0, types[k]);
        if (SUCCEEDED(ht))
            VariantClear(&w);
        memset(&w, 0, sizeof w);
        hf = VariantChangeType(&w, &v, 0, VT_I4);
        hc = VariantClear(&v);
        out("vt %04X: Clear %08lX (vt then %04X) Copy %08lX ChangeType to it %08lX from it %08lX",
            types[k], hc, V_VT(&v), hp, ht, hf);
    }
}

static SAFEARRAY *ui1_array(const char *bytes, ULONG n)
{
    SAFEARRAYBOUND b = {n, 0};
    SAFEARRAY *s = SafeArrayCreate(VT_UI1, 1, &b);
    memcpy(s->pvData, bytes, n);
    return s;
}

static void chg_section(void)
{
    VARIANT v, w, ref;
    HRESULT hr;
    SAFEARRAY *s, *t;
    SAFEARRAYBOUND b2[2] = {{2, 0}, {2, 0}};
    LONG lo = 99, hi = 99;

    VariantInit(&w);
    V_VT(&v) = VT_BSTR;
    V_BSTR(&v) = SysAllocString(L"abc");
    hr = VariantChangeType(&w, &v, 0, VT_ARRAY | VT_UI1);
    out("chg: BSTR \"abc\" to VT_ARRAY|VT_UI1: %08lX vt %04X", hr, V_VT(&w));
    if (SUCCEEDED(hr)) {
        s = V_ARRAY(&w);
        SafeArrayGetLBound(s, 1, &lo);
        SafeArrayGetUBound(s, 1, &hi);
        out("  dims %u bounds %ld..%ld bytes %02X %02X %02X %02X %02X %02X", SafeArrayGetDim(s),
            lo, hi, ((BYTE *)s->pvData)[0], ((BYTE *)s->pvData)[1], ((BYTE *)s->pvData)[2],
            ((BYTE *)s->pvData)[3], ((BYTE *)s->pvData)[4], ((BYTE *)s->pvData)[5]);
        VariantClear(&w);
    }
    VariantClear(&v);

    V_VT(&v) = VT_ARRAY | VT_UI1;
    V_ARRAY(&v) = ui1_array("abc", 3);
    hr = VariantChangeType(&w, &v, 0, VT_BSTR);
    out("chg: UI1 array \"abc\" to VT_BSTR: %08lX vt %04X", hr, V_VT(&w));
    if (SUCCEEDED(hr) && V_VT(&w) == VT_BSTR) {
        out("  byte length %u, bytes %02X %02X %02X %02X", SysStringByteLen(V_BSTR(&w)),
            ((BYTE *)V_BSTR(&w))[0], ((BYTE *)V_BSTR(&w))[1], ((BYTE *)V_BSTR(&w))[2],
            ((BYTE *)V_BSTR(&w))[3]);
        VariantClear(&w);
    }
    VariantClear(&v);

    V_VT(&v) = VT_ARRAY | VT_I4;
    V_ARRAY(&v) = SafeArrayCreate(VT_I4, 1, b2);
    hr = VariantChangeType(&w, &v, 0, VT_BSTR);
    out("chg: I4 array to VT_BSTR: %08lX vt %04X", hr, V_VT(&w));
    if (SUCCEEDED(hr))
        VariantClear(&w);
    hr = VariantChangeType(&w, &v, 0, VT_ARRAY | VT_I2);
    out("chg: I4 array to VT_ARRAY|VT_I2: %08lX vt %04X", hr, V_VT(&w));
    if (SUCCEEDED(hr))
        VariantClear(&w);
    hr = VariantChangeType(&w, &v, 0, VT_ARRAY | VT_I4);
    out("chg: I4 array to its own type, another VARIANT: %08lX vt %04X array %s", hr, V_VT(&w),
        same(V_ARRAY(&w), V_ARRAY(&v)));
    if (SUCCEEDED(hr))
        VariantClear(&w);
    s = V_ARRAY(&v);
    hr = VariantChangeType(&v, &v, 0, VT_ARRAY | VT_I4);
    out("chg: I4 array to its own type in place: %08lX vt %04X array %s", hr, V_VT(&v),
        same(V_ARRAY(&v), s));

    t = V_ARRAY(&v);
    V_VT(&ref) = VT_BYREF | VT_ARRAY | VT_I4;
    V_ARRAYREF(&ref) = &t;
    hr = VariantChangeType(&ref, &ref, 0, VT_ARRAY | VT_I4);
    out("chg: VT_BYREF I4 array to VT_ARRAY|VT_I4 in place: %08lX vt %04X array %s", hr,
        V_VT(&ref), V_VT(&ref) == (VT_ARRAY | VT_I4) ? same(V_ARRAY(&ref), t) : "-");
    if (SUCCEEDED(hr) && V_VT(&ref) == (VT_ARRAY | VT_I4) && V_ARRAY(&ref) != t)
        VariantClear(&ref);
    V_VT(&ref) = VT_BYREF | VT_ARRAY | VT_I4;
    V_ARRAYREF(&ref) = &t;
    VariantInit(&w);
    hr = VariantChangeType(&w, &ref, 0, VT_ARRAY | VT_I4);
    out("chg: VT_BYREF I4 array to VT_ARRAY|VT_I4, another VARIANT: %08lX vt %04X array %s", hr,
        V_VT(&w), same(V_ARRAY(&w), t));
    if (SUCCEEDED(hr))
        VariantClear(&w);
    VariantClear(&v);

    V_VT(&v) = VT_I4;
    V_I4(&v) = 5;
    hr = VariantChangeType(&w, &v, 0, VT_ARRAY | VT_I4);
    out("chg: VT_I4 to VT_ARRAY|VT_I4: %08lX vt %04X", hr, V_VT(&w));
    if (SUCCEEDED(hr))
        VariantClear(&w);

    SafeArrayAllocDescriptor(1, &s);
    s->cbElements = 1;
    s->fFeatures = FADF_HAVEVARTYPE;
    s->rgsabound[0].cElements = 3;
    V_VT(&v) = VT_ARRAY | VT_UI1;
    V_ARRAY(&v) = s;
    hr = VariantChangeType(&w, &v, 0, VT_BSTR);
    out("chg: UI1 array with no data to VT_BSTR: %08lX vt %04X byte length %u", hr, V_VT(&w),
        SUCCEEDED(hr) && V_VT(&w) == VT_BSTR ? SysStringByteLen(V_BSTR(&w)) : 0);
    if (SUCCEEDED(hr))
        VariantClear(&w);
    SafeArrayDestroyDescriptor(s);

    s = SafeArrayCreate(VT_UI1, 2, b2);
    memcpy(s->pvData, "abcd", 4);
    V_ARRAY(&v) = s;
    hr = VariantChangeType(&w, &v, 0, VT_BSTR);
    out("chg: 2x2 UI1 array to VT_BSTR: %08lX vt %04X len %u", hr, V_VT(&w),
        SUCCEEDED(hr) && V_VT(&w) == VT_BSTR ? SysStringByteLen(V_BSTR(&w)) : 0);
    if (SUCCEEDED(hr))
        VariantClear(&w);
    SafeArrayDestroy(s);

    V_VT(&v) = VT_ARRAY | VT_UI1;
    V_ARRAY(&v) = ui1_array("xy", 2);
    V_VT(&ref) = VT_BYREF | VT_VARIANT;
    V_VARIANTREF(&ref) = &v;
    hr = VariantChangeType(&w, &ref, 0, VT_BSTR);
    out("chg: VT_BYREF|VT_VARIANT of a UI1 array to VT_BSTR: %08lX vt %04X", hr, V_VT(&w));
    if (SUCCEEDED(hr))
        VariantClear(&w);
    VariantClear(&v);
}

/* A case that may fault runs in a process of its own, which logs to the
 * same file; the probe logs how that process ended. */
static LONG WINAPI faulted(EXCEPTION_POINTERS *e)
{
    out("  the call faulted: exception %08lX", e->ExceptionRecord->ExceptionCode);
    ExitProcess(2);
    return EXCEPTION_EXECUTE_HANDLER;
}

static void child_case(int n)
{
    SAFEARRAYBOUND b2 = {2, 0};
    SAFEARRAY *a = SafeArrayCreate(VT_I4, 1, &b2), *c;
    HRESULT hr;
    SetUnhandledExceptionFilter(faulted);
    SafeArrayAllocDescriptorEx(VT_I4, 1, &c);
    c->cbElements = 4;
    c->rgsabound[0] = b2;
    if (n == 4) {
        SAFEARRAY *d, *q = NULL;
        SafeArrayAllocDescriptorEx(VT_RECORD, 1, &d);
        d->cbElements = 8;
        d->rgsabound[0] = b2;
        SafeArraySetRecordInfo(d, (IRecordInfo *)&dummy1);
        hr = SafeArrayCopy(d, &q);
        out("  %08lX", hr);
        features("copy", q);
        out("  X refs %ld", dummy1.refs);
        return;
    }
    if (n == 1) {
        hr = SafeArrayCopyData(a, c);
    } else if (n == 2) {
        hr = SafeArrayCopyData(c, a);
    } else {
        SAFEARRAY *copy = NULL;
        hr = SafeArrayCopy(c, &copy);
        out("  %08lX", hr);
        features("copy", copy);
        return;
    }
    out("  %08lX", hr);
}

static void child(int n)
{
    char line[MAX_PATH + 16];
    char self[MAX_PATH];
    STARTUPINFOA si;
    PROCESS_INFORMATION pi;
    DWORD code = 0;
    GetModuleFileNameA(NULL, self, sizeof self);
    wsprintfA(line, "\"%s\" child %d", self, n);
    memset(&si, 0, sizeof si);
    si.cb = sizeof si;
    if (!CreateProcessA(NULL, line, NULL, NULL, FALSE, 0, NULL, NULL, &si, &pi)) {
        out("  CreateProcess failed: %lu", GetLastError());
        return;
    }
    WaitForSingleObject(pi.hProcess, 60000);
    GetExitCodeProcess(pi.hProcess, &code);
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
    SetFilePointer(log_file, 0, NULL, FILE_END);
    out("  the process ended with %lu", code);
}

static void cpd_section(void)
{
    SAFEARRAYBOUND b2 = {2, 0}, b2at1 = {2, 1}, b3 = {3, 0};
    SAFEARRAY *a, *b;
    HRESULT hr;
    LONG i0 = 0;
    Counted oa = {&counted_vtbl, 1}, ob = {&counted_vtbl, 1};
    GUID iid;

    a = SafeArrayCreate(VT_I4, 1, &b2);
    b = SafeArrayCreate(VT_R4, 1, &b2);
    hr = SafeArrayCopyData(a, b);
    out("cpd: VT_I4 into VT_R4, same size: %08lX", hr);
    SafeArrayDestroy(b);
    b = SafeArrayCreate(VT_I4, 1, &b2at1);
    hr = SafeArrayCopyData(a, b);
    out("cpd: lower bound 0 into lower bound 1: %08lX", hr);
    SafeArrayDestroy(b);
    b = SafeArrayCreate(VT_I4, 1, &b3);
    hr = SafeArrayCopyData(a, b);
    out("cpd: 2 elements into 3: %08lX", hr);
    SafeArrayDestroy(b);
    b = SafeArrayCreate(VT_I4, 1, &b2);
    SafeArrayLock(b);
    hr = SafeArrayCopyData(a, b);
    out("cpd: into a locked array: %08lX", hr);
    SafeArrayUnlock(b);
    SafeArrayDestroy(b);
    SafeArrayDestroy(a);
    out("cpd: into a descriptor with no data (in a process of its own)");
    child(1);
    out("cpd: from a descriptor with no data (in a process of its own)");
    child(2);

    a = SafeArrayCreate(VT_UNKNOWN, 1, &b2);
    b = SafeArrayCreateEx(VT_UNKNOWN, 1, &b2, (void *)&IID_IDispatch);
    SafeArrayPutElement(a, &i0, &oa);
    SafeArrayPutElement(b, &i0, &ob);
    out("cpd: VT_UNKNOWN arrays: target features %04X", b->fFeatures);
    hr = SafeArrayCopyData(a, b);
    memset(&iid, 0, sizeof iid);
    SafeArrayGetIID(b, &iid);
    out("  %08lX, source object refs %ld, target object refs %ld, target features %04X, IID %s",
        hr, oa.refs, ob.refs, b->fFeatures,
        IsEqualGUID(&iid, &IID_IDispatch) ? "IDispatch" : "other");
    SafeArrayDestroy(a);
    SafeArrayDestroy(b);
    out("  after both destroyed: source object refs %ld, target object refs %ld", oa.refs,
        ob.refs);
}

static void cpy_section(void)
{
    static const USHORT flags[] = {0, FADF_AUTO, FADF_STATIC, FADF_EMBEDDED, FADF_FIXEDSIZE,
                                   FADF_HAVEVARTYPE};
    static LONG data[2] = {7, 8};
    SAFEARRAYBOUND b2 = {2, 0};
    SAFEARRAY *s, *c;
    HRESULT hr;
    int k, with;

    out("cpy: no data, 2 elements (in a process of its own)");
    child(3);
    for (with = 1; with < 2; with++) {
        for (k = 0; k < (int)(sizeof flags / sizeof flags[0]); k++) {
            SafeArrayAllocDescriptorEx(VT_I4, 1, &s);
            s->cbElements = 4;
            s->rgsabound[0] = b2;
            s->fFeatures |= flags[k];
            s->pvData = with ? data : NULL;
            c = NULL;
            hr = SafeArrayCopy(s, &c);
            out("cpy: %s data, features %04X: %08lX copy features %04X pvData %s", with ? "with" : "no",
                s->fFeatures, hr, c ? c->fFeatures : 0,
                c ? (c->pvData ? (c->pvData == data ? "same" : "new") : "NULL") : "-");
            if (c)
                SafeArrayDestroy(c);
            s->fFeatures = FADF_HAVEVARTYPE;
            s->pvData = NULL;
            SafeArrayDestroyDescriptor(s);
        }
    }
}

static void poi_section(void)
{
    SAFEARRAYBOUND b2 = {2, 0};
    SAFEARRAY *s = SafeArrayCreate(VT_I4, 1, &b2);
    void *p = (void *)1;
    HRESULT hr = SafeArrayPtrOfIndex(s, NULL, &p);
    out("poi: PtrOfIndex(s, NULL, &p): %08lX, p %s", hr, p == (void *)1 ? "unchanged" : p ? "set" : "NULL");
    SafeArrayDestroy(s);
}

/* The type library. */
static const GUID LIBID_R = {0x5ec0d0a0, 0x7a3e, 0x4b6e, {0x91, 0x2c, 0x3d, 0x40, 0x21, 0x50, 0x6b, 0x01}};
static const GUID GUID_REC = {0x5ec0d0a1, 0x7a3e, 0x4b6e, {0x91, 0x2c, 0x3d, 0x40, 0x21, 0x50, 0x6b, 0x01}};
static const GUID GUID_INNER = {0x5ec0d0a2, 0x7a3e, 0x4b6e, {0x91, 0x2c, 0x3d, 0x40, 0x21, 0x50, 0x6b, 0x01}};
static const GUID GUID_IFACE = {0x5ec0d0a3, 0x7a3e, 0x4b6e, {0x91, 0x2c, 0x3d, 0x40, 0x21, 0x50, 0x6b, 0x01}};
static const GUID GUID_OTHER = {0x5ec0d0a9, 0x7a3e, 0x4b6e, {0x91, 0x2c, 0x3d, 0x40, 0x21, 0x50, 0x6b, 0x01}};

/* Rec's layout, as the probe lays it out: the offsets are checked
 * against those the library gives. */
typedef struct {
    LONG x;
    BSTR t;
} Inner;
typedef struct {
    LONG a;
    BSTR s;
    VARIANT v;
    SAFEARRAY *arr;
    IUnknown *u;
    Inner in;
    LONG c[2];
    BSTR cs[2];
    IUnknown *ip;
} Rec;

static HRESULT add_var(ICreateTypeInfo *cti, UINT i, LPOLESTR name, TYPEDESC *td)
{
    VARDESC vd;
    HRESULT hr;
    memset(&vd, 0, sizeof vd);
    vd.memid = 0x40000000 + i;
    vd.varkind = VAR_PERINSTANCE;
    vd.elemdescVar.tdesc = *td;
    hr = ICreateTypeInfo_AddVarDesc(cti, i, &vd);
    if (SUCCEEDED(hr))
        hr = ICreateTypeInfo_SetVarName(cti, i, name);
    if (FAILED(hr))
        out("  AddVarDesc %u %08lX", i, hr);
    return hr;
}

static HRESULT make_tlb(void)
{
    ICreateTypeLib2 *ctl;
    ICreateTypeInfo *irec, *iinner, *iface, *ialias, *ing1, *ing2, *ienum;
    ITypeLib *stdole;
    ITypeInfo *unk, *ti;
    HREFTYPE h_unk, h_inner, h_iface, h_rec;
    TYPEDESC td, sub, sub2;
    ARRAYDESC *ad;
    VARDESC vd;
    VARIANT val;
    HRESULT hr;

    hr = CreateTypeLib2(SYS_WIN32, L"C:\\PRB\\R.TLB", &ctl);
    out("tlb: CreateTypeLib2 %08lX", hr);
    if (FAILED(hr))
        return hr;
    ICreateTypeLib2_SetGuid(ctl, &LIBID_R);
    ICreateTypeLib2_SetVersion(ctl, 1, 0);
    ICreateTypeLib2_SetName(ctl, L"RProbe");
    ICreateTypeLib2_SetLcid(ctl, 0);

    hr = ICreateTypeLib2_CreateTypeInfo(ctl, L"Inner", TKIND_RECORD, &iinner);
    ICreateTypeInfo_SetGuid(iinner, &GUID_INNER);
    td.vt = VT_I4;
    add_var(iinner, 0, L"x", &td);
    td.vt = VT_BSTR;
    add_var(iinner, 1, L"t", &td);

    ICreateTypeLib2_CreateTypeInfo(ctl, L"IProbe", TKIND_INTERFACE, &iface);
    ICreateTypeInfo_SetGuid(iface, &GUID_IFACE);
    hr = LoadRegTypeLib(&IID_StdOle, 2, 0, 0, &stdole);
    out("tlb: LoadRegTypeLib(stdole 2.0) %08lX", hr);
    hr = ITypeLib_GetTypeInfoOfGuid(stdole, &IID_IUnknown, &unk);
    hr = ICreateTypeInfo_AddRefTypeInfo(iface, unk, &h_unk);
    hr = ICreateTypeInfo_AddImplType(iface, 0, h_unk);
    out("tlb: IProbe's base IUnknown %08lX", hr);

    ICreateTypeLib2_CreateTypeInfo(ctl, L"Rec", TKIND_RECORD, &irec);
    ICreateTypeInfo_SetGuid(irec, &GUID_REC);
    td.vt = VT_I4;
    add_var(irec, 0, L"a", &td);
    td.vt = VT_BSTR;
    add_var(irec, 1, L"s", &td);
    td.vt = VT_VARIANT;
    add_var(irec, 2, L"v", &td);
    sub.vt = VT_I4;
    td.vt = VT_SAFEARRAY;
    td.lptdesc = &sub;
    add_var(irec, 3, L"arr", &td);
    td.vt = VT_UNKNOWN;
    add_var(irec, 4, L"u", &td);
    ITypeLib_Release(stdole);
    ICreateTypeInfo_QueryInterface(iinner, &IID_ITypeInfo, (void **)&ti);
    ICreateTypeInfo_AddRefTypeInfo(irec, ti, &h_inner);
    ITypeInfo_Release(ti);
    td.vt = VT_USERDEFINED;
    td.hreftype = h_inner;
    add_var(irec, 5, L"in", &td);
    ad = HeapAlloc(GetProcessHeap(), HEAP_ZERO_MEMORY, sizeof(ARRAYDESC));
    ad->tdescElem.vt = VT_I4;
    ad->cDims = 1;
    ad->rgbounds[0].cElements = 2;
    td.vt = VT_CARRAY;
    td.lpadesc = ad;
    add_var(irec, 6, L"c", &td);
    ad = HeapAlloc(GetProcessHeap(), HEAP_ZERO_MEMORY, sizeof(ARRAYDESC));
    ad->tdescElem.vt = VT_BSTR;
    ad->cDims = 1;
    ad->rgbounds[0].cElements = 2;
    td.lpadesc = ad;
    add_var(irec, 7, L"cs", &td);
    ICreateTypeInfo_QueryInterface(iface, &IID_ITypeInfo, (void **)&ti);
    ICreateTypeInfo_AddRefTypeInfo(irec, ti, &h_iface);
    ITypeInfo_Release(ti);
    sub2.vt = VT_USERDEFINED;
    sub2.hreftype = h_iface;
    td.vt = VT_PTR;
    td.lptdesc = &sub2;
    add_var(irec, 8, L"ip", &td);

    ICreateTypeLib2_CreateTypeInfo(ctl, L"RecAlias", TKIND_ALIAS, &ialias);
    ICreateTypeInfo_QueryInterface(irec, &IID_ITypeInfo, (void **)&ti);
    ICreateTypeInfo_AddRefTypeInfo(ialias, ti, &h_rec);
    ITypeInfo_Release(ti);
    td.vt = VT_USERDEFINED;
    td.hreftype = h_rec;
    hr = ICreateTypeInfo_SetTypeDescAlias(ialias, &td);
    out("tlb: RecAlias %08lX", hr);

    ICreateTypeLib2_CreateTypeInfo(ctl, L"NoGuid1", TKIND_RECORD, &ing1);
    td.vt = VT_I4;
    add_var(ing1, 0, L"a", &td);
    ICreateTypeLib2_CreateTypeInfo(ctl, L"NoGuid2", TKIND_RECORD, &ing2);
    add_var(ing2, 0, L"a", &td);
    add_var(ing2, 1, L"b", &td);

    ICreateTypeLib2_CreateTypeInfo(ctl, L"Colour", TKIND_ENUM, &ienum);
    memset(&vd, 0, sizeof vd);
    vd.memid = 0x40000000;
    vd.varkind = VAR_CONST;
    vd.elemdescVar.tdesc.vt = VT_I4;
    V_VT(&val) = VT_I4;
    V_I4(&val) = 1;
    vd.lpvarValue = &val;
    ICreateTypeInfo_AddVarDesc(ienum, 0, &vd);
    ICreateTypeInfo_SetVarName(ienum, 0, L"Red");

    hr = ICreateTypeInfo_LayOut(iinner);
    out("tlb: LayOut Inner %08lX", hr);
    hr = ICreateTypeInfo_LayOut(iface);
    out("tlb: LayOut IProbe %08lX", hr);
    hr = ICreateTypeInfo_LayOut(irec);
    out("tlb: LayOut Rec %08lX", hr);
    hr = ICreateTypeInfo_LayOut(ialias);
    out("tlb: LayOut RecAlias %08lX", hr);
    ICreateTypeInfo_LayOut(ing1);
    ICreateTypeInfo_LayOut(ing2);
    ICreateTypeInfo_LayOut(ienum);
    hr = ICreateTypeLib2_SaveAllChanges(ctl);
    out("tlb: SaveAllChanges %08lX", hr);
    ICreateTypeLib2_Release(ctl);
    return hr;
}

static ITypeInfo *type_named(ITypeLib *tl, LPOLESTR name)
{
    UINT i, n = ITypeLib_GetTypeInfoCount(tl);
    ITypeInfo *ti;
    BSTR got;
    for (i = 0; i < n; i++) {
        if (FAILED(ITypeLib_GetTypeInfo(tl, i, &ti)))
            continue;
        if (SUCCEEDED(ITypeInfo_GetDocumentation(ti, MEMBERID_NIL, &got, NULL, NULL, NULL))) {
            if (!wcs_cmp(got, name)) {
                SysFreeString(got);
                return ti;
            }
            SysFreeString(got);
        }
        ITypeInfo_Release(ti);
    }
    return NULL;
}

static TYPEKIND kind_of(ITypeInfo *ti)
{
    TYPEATTR *ta;
    TYPEKIND k = (TYPEKIND)-1;
    if (ti && SUCCEEDED(ITypeInfo_GetTypeAttr(ti, &ta))) {
        k = ta->typekind;
        ITypeInfo_ReleaseTypeAttr(ti, ta);
    }
    return k;
}

static void field_offsets(ITypeInfo *ti)
{
    TYPEATTR *ta;
    VARDESC *vd;
    UINT i;
    char line[512];
    int n;
    if (FAILED(ITypeInfo_GetTypeAttr(ti, &ta)))
        return;
    n = wsprintfA(line, "  size %lu align %u, fields:", ta->cbSizeInstance, ta->cbAlignment);
    for (i = 0; i < ta->cVars; i++) {
        if (SUCCEEDED(ITypeInfo_GetVarDesc(ti, i, &vd))) {
            n += wsprintfA(line + n, " %lu", vd->oInst);
            ITypeInfo_ReleaseVarDesc(ti, vd);
        }
    }
    ITypeInfo_ReleaseTypeAttr(ti, ta);
    out("%s", line);
}

static Counted ou = {&counted_vtbl, 1}, oip = {&counted_vtbl, 1}, ov = {&counted_vtbl, 1};

static void fill(Rec *r)
{
    SAFEARRAYBOUND b2 = {2, 0};
    memset(r, 0, sizeof *r);
    r->a = 1;
    r->s = SysAllocString(L"hi");
    V_VT(&r->v) = VT_UNKNOWN;
    V_UNKNOWN(&r->v) = (IUnknown *)&ov;
    ov.refs++;
    r->arr = SafeArrayCreate(VT_I4, 1, &b2);
    r->u = (IUnknown *)&ou;
    ou.refs++;
    r->in.x = 5;
    r->in.t = SysAllocString(L"in");
    r->c[0] = 7;
    r->c[1] = 8;
    r->cs[0] = SysAllocString(L"c0");
    r->cs[1] = SysAllocString(L"c1");
    r->ip = (IUnknown *)&oip;
    oip.refs++;
}

static void refs(const char *when)
{
    out("  refs %s: u %ld, v %ld, ip %ld", when, ou.refs, ov.refs, oip.refs);
}

static void compare(const char *what, Rec *from, Rec *to)
{
    out("  %s: a %ld s %s v.vt %u arr %s u %s in.x %ld in.t %s c %ld %ld cs[0] %s ip %s", what,
        to->a, same(to->s, from->s), V_VT(&to->v), same(to->arr, from->arr),
        same(to->u, from->u), to->in.x, same(to->in.t, from->in.t), to->c[0], to->c[1],
        same(to->cs[0], from->cs[0]), same(to->ip, from->ip));
}

static void field(IRecordInfo *ri, Rec *r, LPOLESTR name, const char *label)
{
    VARIANT v;
    PVOID p = NULL;
    HRESULT hr;
    VariantInit(&v);
    hr = IRecordInfo_GetField(ri, r, name, &v);
    out("tlb: GetField %s: %08lX vt %04X", label, hr, V_VT(&v));
    if (SUCCEEDED(hr)) {
        if (V_VT(&v) == VT_BSTR)
            out("  BSTR %s the field's", same(V_BSTR(&v), r->s));
        VariantClear(&v);
    }
    VariantInit(&v);
    hr = IRecordInfo_GetFieldNoCopy(ri, r, name, &v, &p);
    out("tlb: GetFieldNoCopy %s: %08lX vt %04X, pointer %s", label, hr, V_VT(&v),
        p ? (p == (PVOID)&r->s ? "to s" : "set") : "NULL");
}

static void tlb_section(void)
{
    ITypeLib *tl;
    ITypeInfo *trec, *talias, *tng1, *tng2, *tenum, *tiface, *got_ti;
    IRecordInfo *ri = NULL, *ri2 = NULL, *ra = NULL, *rn1 = NULL, *rn2 = NULL, *rx = NULL;
    HRESULT hr;
    ULONG size = 0, count = 0, k;
    BSTR name = NULL, names[16];
    GUID g;
    Rec src, dst;
    VARIANT v, w;
    PVOID p, p2;
    IMalloc *malloc;
    SAFEARRAYBOUND b2 = {2, 0};
    SAFEARRAY *s;
    LONG i0 = 0;
    char line[256];
    int n;

    if (FAILED(LoadTypeLib(L"C:\\PRB\\R.TLB", &tl))) {
        make_tlb();
        hr = LoadTypeLib(L"C:\\PRB\\R.TLB", &tl);
        out("tlb: LoadTypeLib %08lX", hr);
        if (FAILED(hr))
            return;
    } else {
        out("tlb: R.TLB was there already");
    }
    hr = RegisterTypeLib(tl, L"C:\\PRB\\R.TLB", NULL);
    out("tlb: RegisterTypeLib %08lX", hr);
    CoGetMalloc(1, &malloc);
    trec = type_named(tl, L"Rec");
    talias = type_named(tl, L"RecAlias");
    tng1 = type_named(tl, L"NoGuid1");
    tng2 = type_named(tl, L"NoGuid2");
    tenum = type_named(tl, L"Colour");
    tiface = type_named(tl, L"IProbe");
    out("tlb: types found: Rec %s RecAlias %s NoGuid1 %s NoGuid2 %s Colour %s IProbe %s",
        trec ? "yes" : "no", talias ? "yes" : "no", tng1 ? "yes" : "no", tng2 ? "yes" : "no",
        tenum ? "yes" : "no", tiface ? "yes" : "no");
    if (!trec)
        return;
    field_offsets(trec);
    out("  the probe's Rec: size %u, offsets a 0 s %u v %u arr %u u %u in %u c %u cs %u ip %u",
        sizeof(Rec), offsetof(Rec, s), offsetof(Rec, v), offsetof(Rec, arr), offsetof(Rec, u),
        offsetof(Rec, in), offsetof(Rec, c), offsetof(Rec, cs), offsetof(Rec, ip));

    hr = GetRecordInfoFromTypeInfo(trec, &ri);
    out("tlb: GetRecordInfoFromTypeInfo(Rec) %08lX", hr);
    if (FAILED(hr))
        return;
    hr = GetRecordInfoFromTypeInfo(trec, &ri2);
    out("tlb: again %08lX, %s", hr, same(ri2, ri));
    hr = IRecordInfo_GetSize(ri, &size);
    out("tlb: GetSize %08lX %lu", hr, size);
    hr = IRecordInfo_GetName(ri, &name);
    out("tlb: GetName %08lX %s", hr, name && !wcs_cmp(name, L"Rec") ? "Rec" : "other");
    SysFreeString(name);
    hr = IRecordInfo_GetGuid(ri, &g);
    out("tlb: GetGuid %08lX %s", hr, IsEqualGUID(&g, &GUID_REC) ? "Rec's" : "other");
    got_ti = NULL;
    hr = IRecordInfo_GetTypeInfo(ri, &got_ti);
    out("tlb: GetTypeInfo %08lX %s", hr, same(got_ti, trec));
    if (got_ti)
        ITypeInfo_Release(got_ti);
    count = 0;
    hr = IRecordInfo_GetFieldNames(ri, &count, NULL);
    out("tlb: GetFieldNames(NULL) %08lX count %lu", hr, count);
    count = 3;
    memset(names, 0, sizeof names);
    hr = IRecordInfo_GetFieldNames(ri, &count, names);
    n = wsprintfA(line, "tlb: GetFieldNames(3) %08lX count %lu:", hr, count);
    for (k = 0; k < 16; k++)
        if (names[k]) {
            n += wsprintfA(line + n, " %ls", names[k]);
            SysFreeString(names[k]);
        }
    out("%s", line);
    count = 16;
    memset(names, 0, sizeof names);
    hr = IRecordInfo_GetFieldNames(ri, &count, names);
    out("tlb: GetFieldNames(16) %08lX count %lu", hr, count);
    for (k = 0; k < 16; k++)
        SysFreeString(names[k]);

    memset(&dst, 0xCC, sizeof dst);
    hr = IRecordInfo_RecordInit(ri, &dst);
    n = wsprintfA(line, "tlb: RecordInit %08lX, bytes:", hr);
    for (k = 0; k < sizeof dst; k += 4)
        n += wsprintfA(line + n, " %08lX", *(DWORD *)((char *)&dst + k));
    out("%s", line);

    fill(&src);
    refs("after filling the source");
    memset(&dst, 0, sizeof dst);
    hr = IRecordInfo_RecordCopy(ri, &src, &dst);
    out("tlb: RecordCopy into zeros %08lX", hr);
    compare("copy", &src, &dst);
    refs("after the copy");
    hr = IRecordInfo_RecordCopy(ri, &src, &dst);
    out("tlb: RecordCopy over the copy %08lX", hr);
    refs("after copying over it");
    hr = IRecordInfo_RecordClear(ri, &dst);
    out("tlb: RecordClear %08lX", hr);
    out("  a %ld s %s v.vt %u arr %s u %s in.x %ld in.t %s c %ld cs[0] %s ip %s", dst.a,
        dst.s ? "set" : "NULL", V_VT(&dst.v), dst.arr ? "set" : "NULL", dst.u ? "set" : "NULL",
        dst.in.x, dst.in.t ? "set" : "NULL", dst.c[0], dst.cs[0] ? "set" : "NULL",
        dst.ip ? "set" : "NULL");
    refs("after the clear");

    field(ri, &src, L"a", "a");
    field(ri, &src, L"s", "s");
    field(ri, &src, L"v", "v");
    field(ri, &src, L"arr", "arr");
    field(ri, &src, L"u", "u");
    field(ri, &src, L"in", "in");
    field(ri, &src, L"c", "c");
    field(ri, &src, L"ip", "ip");
    field(ri, &src, L"S", "S (upper case)");
    field(ri, &src, L"zz", "zz");

    V_VT(&v) = VT_I2;
    V_I2(&v) = -1;
    hr = IRecordInfo_PutField(ri, INVOKE_PROPERTYPUT, &src, L"a", &v);
    out("tlb: PutField(PUT, a, VT_I2 -1) %08lX, a %ld", hr, src.a);
    src.a = 1;
    hr = IRecordInfo_PutField(ri, INVOKE_PROPERTYPUTREF, &src, L"a", &v);
    out("tlb: PutField(PUTREF, a) %08lX, a %ld", hr, src.a);
    src.a = 1;
    hr = IRecordInfo_PutField(ri, 0, &src, L"a", &v);
    out("tlb: PutField(0, a) %08lX, a %ld", hr, src.a);
    src.a = 1;
    hr = IRecordInfo_PutField(ri, INVOKE_PROPERTYPUT | INVOKE_PROPERTYPUTREF, &src, L"a", &v);
    out("tlb: PutField(PUT|PUTREF, a) %08lX, a %ld", hr, src.a);
    src.a = 1;
    hr = IRecordInfo_PutField(ri, INVOKE_PROPERTYPUT | 1, &src, L"a", &v);
    out("tlb: PutField(PUT|METHOD, a) %08lX, a %ld", hr, src.a);
    src.a = 1;
    hr = IRecordInfo_PutField(ri, INVOKE_PROPERTYPUT, &src, L"zz", &v);
    out("tlb: PutField(zz) %08lX", hr);
    hr = IRecordInfo_PutField(ri, INVOKE_PROPERTYPUT, &src, L"A", &v);
    out("tlb: PutField(A, upper case) %08lX, a %ld", hr, src.a);
    src.a = 1;
    V_VT(&v) = VT_I4;
    V_I4(&v) = 5;
    p = src.s;
    hr = IRecordInfo_PutField(ri, INVOKE_PROPERTYPUT, &src, L"s", &v);
    out("tlb: PutField(s, VT_I4 5) %08lX, s %s, %ls", hr, same(src.s, p), src.s ? src.s : L"-");
    V_VT(&v) = VT_ARRAY | VT_I4;
    V_ARRAY(&v) = SafeArrayCreate(VT_I4, 1, &b2);
    p = src.arr;
    hr = IRecordInfo_PutField(ri, INVOKE_PROPERTYPUT, &src, L"arr", &v);
    out("tlb: PutField(arr, an I4 array) %08lX, arr %s, the VARIANT's %s", hr,
        same(src.arr, p), same(src.arr, V_ARRAY(&v)));
    VariantClear(&v);
    V_VT(&v) = VT_ARRAY | VT_I2;
    V_ARRAY(&v) = SafeArrayCreate(VT_I2, 1, &b2);
    hr = IRecordInfo_PutField(ri, INVOKE_PROPERTYPUT, &src, L"arr", &v);
    out("tlb: PutField(arr, an I2 array) %08lX", hr);
    VariantClear(&v);
    V_VT(&v) = VT_BSTR;
    V_BSTR(&v) = SysAllocString(L"nc");
    p = V_BSTR(&v);
    hr = IRecordInfo_PutFieldNoCopy(ri, INVOKE_PROPERTYPUT, &src, L"s", &v);
    out("tlb: PutFieldNoCopy(s, BSTR) %08lX, s %s the VARIANT's", hr, same(src.s, p));
    V_VT(&v) = VT_UNKNOWN;
    V_UNKNOWN(&v) = (IUnknown *)&ou;
    hr = IRecordInfo_PutField(ri, INVOKE_PROPERTYPUT, &src, L"u", &v);
    out("tlb: PutField(u, the same object) %08lX", hr);
    refs("after it");

    hr = GetRecordInfoFromTypeInfo(talias, &ra);
    out("tlb: GetRecordInfoFromTypeInfo(RecAlias) %08lX", hr);
    if (ra) {
        got_ti = NULL;
        IRecordInfo_GetTypeInfo(ra, &got_ti);
        name = NULL;
        IRecordInfo_GetName(ra, &name);
        out("  GetTypeInfo kind %d (alias %d, record %d), GetName %ls, %s, matches Rec's %d",
            kind_of(got_ti), TKIND_ALIAS, TKIND_RECORD, name ? name : L"-", same(ra, ri),
            IRecordInfo_IsMatchingType(ra, ri));
        SysFreeString(name);
        if (got_ti)
            ITypeInfo_Release(got_ti);
    }
    hr = GetRecordInfoFromTypeInfo(tng1, &rn1);
    out("tlb: GetRecordInfoFromTypeInfo(NoGuid1) %08lX", hr);
    hr = GetRecordInfoFromTypeInfo(tng2, &rn2);
    out("tlb: GetRecordInfoFromTypeInfo(NoGuid2) %08lX", hr);
    if (rn1 && rn2)
        out("  IsMatchingType(NoGuid1, NoGuid2) %d, (NoGuid1, Rec) %d",
            IRecordInfo_IsMatchingType(rn1, rn2), IRecordInfo_IsMatchingType(rn1, ri));
    out("tlb: IsMatchingType(Rec, Rec again) %d, (Rec, dummy X) %d",
        IRecordInfo_IsMatchingType(ri, ri2), IRecordInfo_IsMatchingType(ri, (IRecordInfo *)&dummy1));
    rx = NULL;
    hr = GetRecordInfoFromTypeInfo(tenum, &rx);
    out("tlb: GetRecordInfoFromTypeInfo(Colour, an enum) %08lX %s", hr, rx ? "set" : "NULL");
    rx = NULL;
    hr = GetRecordInfoFromTypeInfo(tiface, &rx);
    out("tlb: GetRecordInfoFromTypeInfo(IProbe, an interface) %08lX %s", hr, rx ? "set" : "NULL");
    rx = NULL;
    hr = GetRecordInfoFromGuids(&LIBID_R, 1, 0, 0, &GUID_REC, &rx);
    out("tlb: GetRecordInfoFromGuids(Rec) %08lX, matches %d", hr,
        rx ? IRecordInfo_IsMatchingType(rx, ri) : -1);
    rx = NULL;
    hr = GetRecordInfoFromGuids(&LIBID_R, 1, 0, 0, &GUID_OTHER, &rx);
    out("tlb: GetRecordInfoFromGuids(no such type) %08lX", hr);
    rx = NULL;
    hr = GetRecordInfoFromGuids(&GUID_OTHER, 1, 0, 0, &GUID_REC, &rx);
    out("tlb: GetRecordInfoFromGuids(no such library) %08lX", hr);
    rx = NULL;
    hr = GetRecordInfoFromGuids(&LIBID_R, 1, 0, 0, &GUID_IFACE, &rx);
    out("tlb: GetRecordInfoFromGuids(IProbe) %08lX", hr);

    p = IRecordInfo_RecordCreate(ri);
    out("tlb: RecordCreate %s, the task allocator's %d", p ? "set" : "NULL",
        p ? IMalloc_DidAlloc(malloc, p) : -2);
    p2 = NULL;
    hr = IRecordInfo_RecordCreateCopy(ri, &src, &p2);
    out("tlb: RecordCreateCopy %08lX %s, the task allocator's %d", hr, p2 ? "set" : "NULL",
        p2 ? IMalloc_DidAlloc(malloc, p2) : -2);
    refs("after it");
    hr = IRecordInfo_RecordDestroy(ri, p2);
    out("tlb: RecordDestroy(the copy) %08lX", hr);
    refs("after it");
    hr = IRecordInfo_RecordDestroy(ri, p);
    out("tlb: RecordDestroy %08lX", hr);
    hr = IRecordInfo_RecordDestroy(ri, NULL);
    out("tlb: RecordDestroy(NULL) %08lX", hr);

    out("tlb: an array of Rec");
    s = SafeArrayCreateEx(VT_RECORD, 1, &b2, ri);
    features("  array", s);
    hr = SafeArrayPutElement(s, &i0, &src);
    out("  PutElement %08lX", hr);
    refs("after it");
    hr = SafeArrayPutElement(s, &i0, &src);
    out("  PutElement again %08lX", hr);
    refs("after it");
    fill(&dst);
    refs("after filling another record");
    hr = SafeArrayGetElement(s, &i0, &dst);
    out("  GetElement into the filled record %08lX", hr);
    refs("after it");
    IRecordInfo_RecordClear(ri, &dst);
    refs("after clearing it");
    hr = SafeArrayDestroy(s);
    out("  Destroy %08lX", hr);
    refs("after it");

    out("tlb: a VARIANT of VT_RECORD of Rec");
    V_VT(&v) = VT_RECORD;
    V_RECORD(&v) = &src;
    V_RECORDINFO(&v) = ri;
    VariantInit(&w);
    hr = VariantCopy(&w, &v);
    out("  VariantCopy %08lX vt %04X, record %s, task allocator's %d, info %s", hr, V_VT(&w),
        same(V_RECORD(&w), &src), V_RECORD(&w) ? IMalloc_DidAlloc(malloc, V_RECORD(&w)) : -2,
        same(V_RECORDINFO(&w), ri));
    if (V_RECORD(&w) && V_RECORD(&w) != &src)
        compare("the copy", &src, (Rec *)V_RECORD(&w));
    refs("after it");
    {
        const char *f = FREED(V_RECORD(&w), hr = VariantClear(&w));
        out("  VariantClear of the copy %08lX, its block %s", hr, f);
    }
    refs("after it");
    IRecordInfo_RecordClear(ri, &src);
    refs("after clearing the source");
}

int WINAPI start(void)
{
    const char *cmd = GetCommandLineA();
    const char *arg = cmd;
    for (; *cmd; cmd++)
        if (cmd[0] == 'c' && cmd[1] == 'h' && cmd[2] == 'i' && cmd[3] == 'l' && cmd[4] == 'd')
            arg = cmd;
    if (arg[0] == 'c' && arg[5] == ' ') {
        log_file = CreateFileA("C:\\PRB\\RI.TXT", GENERIC_WRITE,
                               FILE_SHARE_READ | FILE_SHARE_WRITE, NULL, OPEN_ALWAYS, 0, NULL);
        SetFilePointer(log_file, 0, NULL, FILE_END);
        CoInitialize(NULL);
        child_case(arg[6] - '0');
        CloseHandle(log_file);
        ExitProcess(0);
    }
    log_file = CreateFileA("C:\\PRB\\RI.TXT", GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE,
                           NULL, CREATE_ALWAYS, 0, NULL);
    CoInitialize(NULL);
    out("OLEAUT32 build %08lX", OaBuildVersion());
    start_spy();
    dummy_section();
    desc_section();
    vt_section();
    chg_section();
    cpd_section();
    cpy_section();
    poi_section();
    tlb_section();
    out("done");
    CloseHandle(log_file);
    CoUninitialize();
    ExitProcess(0);
    return 0;
}
