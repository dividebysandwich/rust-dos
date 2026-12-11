/* What ITypeInfo::Invoke does with a property get that takes no
 * parameters but is given arguments, as InstallShield 6's script engine
 * calls Errors(i). A type library made with CreateTypeLib2 describes
 * IOuter, an IUnknown-based interface whose property gets return a
 * VARIANT, an IDispatch* and a long. Each is invoked with 0, 1 and 2
 * arguments and with DISPATCH_PROPERTYGET, DISPATCH_METHOD and both,
 * and the log says what Invoke returned and which calls the objects
 * got. The inner object's IDispatch::Invoke logs what it is given. */
#define COBJMACROS
#define NONAMELESSUNION
#include <windows.h>
#include <ole2.h>
#include <oleauto.h>
#include <stdio.h>

static FILE *out;
static VARIANT *caller_result;
static EXCEPINFO *caller_ex;
static UINT *caller_argerr;

static const GUID IID_IOuter = {0x6c1d6d10, 0x2b8a, 0x4e1d,
                                {0x9b, 0x31, 0x5a, 0x77, 0x10, 0x42, 0x13, 0x01}};
static const GUID LIBID_P = {0x6c1d6d11, 0x2b8a, 0x4e1d,
                             {0x9b, 0x31, 0x5a, 0x77, 0x10, 0x42, 0x13, 0x01}};

/* The inner object: IDispatch only. */
typedef struct {
    IDispatchVtbl *vtbl;
    LONG refs;
} Inner;

static HRESULT STDMETHODCALLTYPE in_qi(IDispatch *t, REFIID r, void **p)
{
    if (IsEqualIID(r, &IID_IUnknown) || IsEqualIID(r, &IID_IDispatch)) {
        *p = t;
        IDispatch_AddRef(t);
        return S_OK;
    }
    *p = NULL;
    return E_NOINTERFACE;
}
static ULONG STDMETHODCALLTYPE in_addref(IDispatch *t) { return ++((Inner *)t)->refs; }
static ULONG STDMETHODCALLTYPE in_release(IDispatch *t) { return --((Inner *)t)->refs; }
static HRESULT STDMETHODCALLTYPE in_count(IDispatch *t, UINT *n)
{
    fprintf(out, "    inner GetTypeInfoCount\n");
    *n = 0;
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE in_ti(IDispatch *t, UINT i, LCID l, ITypeInfo **p)
{
    fprintf(out, "    inner GetTypeInfo\n");
    *p = NULL;
    return E_NOTIMPL;
}
static HRESULT STDMETHODCALLTYPE in_ids(IDispatch *t, REFIID r, LPOLESTR *n, UINT c, LCID l,
                                        DISPID *d)
{
    fprintf(out, "    inner GetIDsOfNames\n");
    return E_NOTIMPL;
}
static HRESULT STDMETHODCALLTYPE in_invoke(IDispatch *t, DISPID id, REFIID r, LCID l, WORD flags,
                                           DISPPARAMS *dp, VARIANT *res, EXCEPINFO *ex,
                                           UINT *argerr)
{
    UINT i;
    fprintf(out,
            "    inner Invoke: dispid %ld, riid %s, lcid %04lX, flags %u, %u args, %u named, "
            "result %s, excepinfo %s, argerr %s;",
            (long)id, IsEqualIID(r, &IID_NULL) ? "IID_NULL" : "other", (unsigned long)l, flags,
            dp ? dp->cArgs : 0, dp ? dp->cNamedArgs : 0,
            res ? (res == caller_result ? "the caller's" : "another") : "NULL",
            ex ? (ex == caller_ex ? "the caller's" : "another") : "NULL",
            argerr ? (argerr == caller_argerr ? "the caller's" : "another") : "NULL");
    for (i = 0; dp && i < dp->cArgs; i++)
        fprintf(out, " arg%u vt %u value %ld", i, V_VT(&dp->rgvarg[i]),
                V_VT(&dp->rgvarg[i]) == VT_I4 ? V_I4(&dp->rgvarg[i]) : -1L);
    fprintf(out, "\n");
    if (res) {
        V_VT(res) = VT_I4;
        V_I4(res) = 100 + (dp && dp->cArgs ? V_I4(&dp->rgvarg[dp->cArgs - 1]) : 0);
    }
    return S_OK;
}
static IDispatchVtbl inner_vtbl = {in_qi, in_addref, in_release, in_count, in_ti, in_ids, in_invoke};
static Inner inner = {&inner_vtbl, 1};

/* The outer object: IOuter, described by the type library. */
typedef struct OuterVtbl {
    HRESULT(STDMETHODCALLTYPE *qi)(void *, REFIID, void **);
    ULONG(STDMETHODCALLTYPE *addref)(void *);
    ULONG(STDMETHODCALLTYPE *release)(void *);
    HRESULT(STDMETHODCALLTYPE *errors)(void *, VARIANT *);
    HRESULT(STDMETHODCALLTYPE *obj)(void *, IDispatch **);
    HRESULT(STDMETHODCALLTYPE *num)(void *, long *);
    HRESULT(STDMETHODCALLTYPE *item)(void *, long, VARIANT *);
} OuterVtbl;
typedef struct {
    OuterVtbl *vtbl;
} Outer;

static HRESULT STDMETHODCALLTYPE o_qi(void *t, REFIID r, void **p)
{
    *p = t;
    return S_OK;
}
static ULONG STDMETHODCALLTYPE o_addref(void *t) { return 2; }
static ULONG STDMETHODCALLTYPE o_release(void *t) { return 1; }
static HRESULT STDMETHODCALLTYPE o_errors(void *t, VARIANT *v)
{
    fprintf(out, "    outer get_Errors\n");
    V_VT(v) = VT_DISPATCH;
    V_DISPATCH(v) = (IDispatch *)&inner;
    IDispatch_AddRef((IDispatch *)&inner);
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE o_obj(void *t, IDispatch **d)
{
    fprintf(out, "    outer get_Obj\n");
    *d = (IDispatch *)&inner;
    IDispatch_AddRef((IDispatch *)&inner);
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE o_num(void *t, long *n)
{
    fprintf(out, "    outer get_Num\n");
    *n = 42;
    return S_OK;
}
static HRESULT STDMETHODCALLTYPE o_item(void *t, long i, VARIANT *v)
{
    fprintf(out, "    outer Item(%ld)\n", i);
    V_VT(v) = VT_I4;
    V_I4(v) = 200 + i;
    return S_OK;
}
static OuterVtbl outer_vtbl = {o_qi, o_addref, o_release, o_errors, o_obj, o_num, o_item};
static Outer outer = {&outer_vtbl};

static HRESULT add_func(ICreateTypeInfo *cti, UINT index, MEMBERID memid, INVOKEKIND kind,
                        VARTYPE in, VARTYPE ret, VARTYPE pointee, LPOLESTR name)
{
    FUNCDESC fd;
    ELEMDESC params[2];
    TYPEDESC inner_ty;
    LPOLESTR names[3];
    UINT n = 0;
    HRESULT hr;

    memset(&fd, 0, sizeof fd);
    memset(params, 0, sizeof params);
    inner_ty.vt = pointee;
    if (in != VT_EMPTY) {
        params[n].tdesc.vt = in;
        params[n].paramdesc.wParamFlags = PARAMFLAG_FIN;
        n++;
    }
    params[n].tdesc.vt = VT_PTR;
    params[n].tdesc.lptdesc = &inner_ty;
    params[n].paramdesc.wParamFlags = PARAMFLAG_FOUT | PARAMFLAG_FRETVAL;
    n++;
    (void)ret;
    fd.memid = memid;
    fd.lprgelemdescParam = params;
    fd.funckind = FUNC_PUREVIRTUAL;
    fd.invkind = kind;
    fd.callconv = CC_STDCALL;
    fd.cParams = (SHORT)n;
    fd.oVft = (SHORT)(12 + 4 * index);
    fd.elemdescFunc.tdesc.vt = VT_HRESULT;
    {
        static const FUNCKIND kinds[] = {FUNC_PUREVIRTUAL, FUNC_VIRTUAL};
        int k, v;
        hr = E_FAIL;
        for (k = 0; k < 2 && FAILED(hr); k++)
            for (v = 0; v < 2 && FAILED(hr); v++) {
                fd.funckind = kinds[k];
                fd.oVft = v ? 0 : (SHORT)(12 + 4 * index);
                hr = ICreateTypeInfo_AddFuncDesc(cti, index, &fd);
                fprintf(out, "AddFuncDesc %u (kind %d, oVft %d): %08lX\n", index, fd.funckind,
                        fd.oVft, hr);
            }
    }
    if (FAILED(hr))
        return hr;
    names[0] = name;
    names[1] = L"i";
    hr = ICreateTypeInfo_SetFuncAndParamNames(cti, index, names, in != VT_EMPTY ? 2 : 1);
    fprintf(out, "SetFuncAndParamNames %u: %08lX\n", index, hr);
    /* Invoke goes by MEMBERID: the names aren't needed. */
    return S_OK;
}

static ITypeInfo *make_typeinfo(void)
{
    ICreateTypeLib *ctl = NULL;
    ICreateTypeInfo *cti = NULL;
    ITypeLib *std = NULL, *tl = NULL;
    ITypeInfo *unk = NULL, *ti = NULL;
    HREFTYPE href;
    HRESULT hr;

    typedef HRESULT(STDAPICALLTYPE * Create)(SYSKIND, LPCOLESTR, void **);
    Create create;
    HMODULE oa;

    /* The type library from an earlier run, which rust-dos uses: it has
     * no CreateTypeLib2. */
    if (SUCCEEDED(LoadTypeLib(L"C:\\PRB\\P.TLB", &tl))) {
        fprintf(out, "P.TLB was there\n");
        hr = ITypeLib_GetTypeInfoOfGuid(tl, &IID_IOuter, &ti);
        fprintf(out, "GetTypeInfoOfGuid: %08lX\n", hr);
        return ti;
    }
    oa = GetModuleHandleA("OLEAUT32.DLL");
    create = (Create)GetProcAddress(oa, "CreateTypeLib2");
    fprintf(out, "CreateTypeLib2 %s\n", create ? "is there" : "isn't there");
    if (!create) {
        create = (Create)GetProcAddress(oa, "CreateTypeLib");
        fprintf(out, "CreateTypeLib %s\n", create ? "is there" : "isn't there");
    }
    if (!create)
        return NULL;
    hr = create(SYS_WIN32, L"C:\\PRB\\P.TLB", (void **)&ctl);
    fprintf(out, "create: %08lX\n", hr);
    if (FAILED(hr))
        return NULL;
    ICreateTypeLib_SetGuid(ctl, &LIBID_P);
    ICreateTypeLib_SetName(ctl, L"P");
    ICreateTypeLib_SetVersion(ctl, 1, 0);
    hr = ICreateTypeLib_CreateTypeInfo(ctl, L"IOuter", TKIND_INTERFACE, &cti);
    fprintf(out, "CreateTypeInfo: %08lX\n", hr);
    if (FAILED(hr))
        return NULL;
    ICreateTypeInfo_SetGuid(cti, &IID_IOuter);
    ICreateTypeInfo_SetTypeFlags(cti, TYPEFLAG_FOLEAUTOMATION);
    hr = LoadTypeLib(L"stdole2.tlb", &std);
    fprintf(out, "LoadTypeLib(stdole2.tlb): %08lX\n", hr);
    if (FAILED(hr))
        return NULL;
    ITypeLib_GetTypeInfoOfGuid(std, &IID_IUnknown, &unk);
    ICreateTypeInfo_AddRefTypeInfo(cti, unk, &href);
    cti->lpVtbl->AddImplType(cti, 0, href);
    hr = add_func(cti, 0, 1, INVOKE_PROPERTYGET, VT_EMPTY, 0, VT_VARIANT, L"Errors");
    if (SUCCEEDED(hr))
        hr = add_func(cti, 1, 2, INVOKE_PROPERTYGET, VT_EMPTY, 0, VT_DISPATCH, L"Obj");
    if (SUCCEEDED(hr))
        hr = add_func(cti, 2, 3, INVOKE_PROPERTYGET, VT_EMPTY, 0, VT_I4, L"Num");
    if (SUCCEEDED(hr))
        hr = add_func(cti, 3, 4, INVOKE_FUNC, VT_I4, 0, VT_VARIANT, L"Item");
    fprintf(out, "AddFuncDesc: %08lX\n", hr);
    hr = ICreateTypeInfo_LayOut(cti);
    fprintf(out, "LayOut: %08lX\n", hr);
    hr = ICreateTypeLib_SaveAllChanges(ctl);
    fprintf(out, "SaveAllChanges: %08lX\n", hr);
    ICreateTypeInfo_Release(cti);
    ICreateTypeLib_Release(ctl);
    {
        FILE *f = fopen("C:\\PRB\\P.TLB", "rb");
        int c, n = 0;
        if (f) {
            fprintf(out, "tlb:");
            while ((c = fgetc(f)) != EOF) {
                fprintf(out, "%02X", c);
                if (++n % 32 == 0)
                    fprintf(out, "\ntlb:");
            }
            fprintf(out, "\n");
            fclose(f);
        }
    }
    hr = LoadTypeLib(L"C:\\PRB\\P.TLB", &tl);
    fprintf(out, "LoadTypeLib(P.TLB): %08lX\n", hr);
    if (FAILED(hr))
        return NULL;
    hr = ITypeLib_GetTypeInfoOfGuid(tl, &IID_IOuter, &ti);
    fprintf(out, "GetTypeInfoOfGuid: %08lX\n", hr);
    return ti;
}

static void call(ITypeInfo *ti, const char *what, MEMBERID memid, WORD flags, UINT args,
                 int want_result)
{
    VARIANT argv[2], res;
    DISPPARAMS dp;
    EXCEPINFO ex;
    UINT argerr = 0xFFFF;
    HRESULT hr;

    VariantInit(&res);
    memset(&ex, 0, sizeof ex);
    /* rgvarg is in reverse order: the first argument last. */
    V_VT(&argv[0]) = VT_I4;
    V_I4(&argv[0]) = args == 2 ? 6 : 5;
    V_VT(&argv[1]) = VT_I4;
    V_I4(&argv[1]) = 5;
    dp.rgvarg = args == 2 ? argv : argv;
    dp.rgdispidNamedArgs = NULL;
    dp.cArgs = args;
    dp.cNamedArgs = 0;
    if (args == 2) {
        V_I4(&argv[0]) = 6;
        V_I4(&argv[1]) = 5;
    }
    fprintf(out, "%s, flags %u, %u args%s:\n", what, flags, args,
            want_result ? "" : ", no result");
    caller_result = want_result ? &res : NULL;
    caller_ex = &ex;
    caller_argerr = &argerr;
    hr = ITypeInfo_Invoke(ti, &outer, memid, flags, &dp, want_result ? &res : NULL, &ex, &argerr);
    fprintf(out, "  = %08lX, result vt %u", hr, V_VT(&res));
    if (V_VT(&res) == VT_I4)
        fprintf(out, " value %ld", V_I4(&res));
    else if (V_VT(&res) == VT_DISPATCH)
        fprintf(out, " %s", V_DISPATCH(&res) == (IDispatch *)&inner ? "the inner object" : "other");
    fprintf(out, ", argerr %u\n", argerr);
    if (V_VT(&res) == VT_DISPATCH)
        VariantClear(&res);
}

int main(void)
{
    static const struct {
        const char *name;
        MEMBERID memid;
    } props[] = {{"Errors (VARIANT)", 1}, {"Obj (IDispatch*)", 2}, {"Num (long)", 3}};
    static const WORD flagset[] = {DISPATCH_PROPERTYGET, DISPATCH_METHOD | DISPATCH_PROPERTYGET,
                                   DISPATCH_METHOD};
    ITypeInfo *ti;
    UINT p, f, a;

    out = fopen("C:\\PRB\\PROPGET.TXT", "w");
    OleInitialize(NULL);
    ti = make_typeinfo();
    if (ti) {
        for (p = 0; p < 3; p++)
            for (f = 0; f < 3; f++)
                for (a = 0; a < 3; a++)
                    call(ti, props[p].name, props[p].memid, flagset[f], a, 1);
        call(ti, "Errors (VARIANT)", 1, DISPATCH_PROPERTYGET, 1, 0);
        call(ti, "Obj (IDispatch*)", 2, DISPATCH_METHOD | DISPATCH_PROPERTYGET, 1, 0);
        call(ti, "Item (method, long)", 4, DISPATCH_METHOD, 1, 1);
        call(ti, "Item (method, long)", 4, DISPATCH_METHOD, 2, 1);
        ITypeInfo_Release(ti);
    }
    fprintf(out, "done\n");
    fclose(out);
    OleUninitialize();
    return 0;
}
