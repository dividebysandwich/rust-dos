/* ITypeInfo::Invoke probe (issue 2788): the VARTYPE of the result of a
 * method whose [retval] is a pointer to an interface that derives from
 * IDispatch but isn't dual. InstallShield 6's engine returns its objects
 * so, and its script then asks VariantChangeType for VT_DISPATCH.
 *
 * It loads the MSFT fixture of the OLEAUT32 tests
 * (src/win32/oleaut32/testdata/rdtest-msft.tlb, from gen_tlb.c), calls
 * IMaker::Make through ITypeInfo::Invoke on an object of its own, and
 * prints the result's VARTYPE and whether it holds the object, for
 * DISPATCH_METHOD and for DISPATCH_METHOD | DISPATCH_PROPERTYGET. It also
 * prints what VariantChangeType makes of the object as VT_UNKNOWN when
 * asked for VT_DISPATCH, and the TYPEFLAGS of IMaker.
 *
 * Built as a 32-bit program with MinGW:
 *   i686-w64-mingw32-gcc -O2 -o probe.exe win11-invoke-dispatchable.c \
 *     -loleaut32 -lole32 -luuid
 *   probe.exe rdtest-msft.tlb
 * Its output on Windows 11 (32-bit OLEAUT32 under WOW64) is in
 * win11-invoke-dispatchable.txt.
 */
#define COBJMACROS
#include <windows.h>
#include <oleauto.h>
#include <stdio.h>

static const GUID IID_IMaker = {0x11111111, 0x2222, 0x3333,
                                {0x44, 0x44, 0x00, 0x00, 0x00, 0x00, 0x00, 0x06}};

typedef struct Maker {
    void **vtbl;
    LONG refs;
    int qi_dispatch;
} Maker;

static HRESULT WINAPI query(Maker *m, REFIID iid, void **out)
{
    if (IsEqualIID(iid, &IID_IDispatch))
        m->qi_dispatch++;
    *out = m;
    m->refs++;
    return S_OK;
}
static ULONG WINAPI add_ref(Maker *m) { return ++m->refs; }
static ULONG WINAPI release(Maker *m) { return --m->refs; }
static HRESULT WINAPI not_impl(Maker *m) { (void)m; return E_NOTIMPL; }
static HRESULT WINAPI make(Maker *m, Maker **made)
{
    m->refs++;
    *made = m;
    return S_OK;
}

static void *vtbl[] = {query, add_ref, release, not_impl, not_impl, not_impl, not_impl, make};

int main(int argc, char **argv)
{
    wchar_t path[MAX_PATH];
    ITypeLib *lib;
    ITypeInfo *ti;
    TYPEATTR *attr;
    Maker m = {vtbl, 1, 0};
    WORD flags[2] = {DISPATCH_METHOD, DISPATCH_METHOD | DISPATCH_PROPERTYGET};
    HRESULT hr;
    int i;

    if (argc != 2)
        return 2;
    MultiByteToWideChar(CP_ACP, 0, argv[1], -1, path, MAX_PATH);
    hr = LoadTypeLibEx(path, REGKIND_NONE, &lib);
    if (FAILED(hr)) {
        printf("LoadTypeLibEx %08lx\n", hr);
        return 1;
    }
    hr = ITypeLib_GetTypeInfoOfGuid(lib, &IID_IMaker, &ti);
    if (FAILED(hr)) {
        printf("GetTypeInfoOfGuid %08lx\n", hr);
        return 1;
    }
    ITypeInfo_GetTypeAttr(ti, &attr);
    printf("IMaker typekind=%d flags=%04x\n", attr->typekind, attr->wTypeFlags);
    ITypeInfo_ReleaseTypeAttr(ti, attr);

    for (i = 0; i < 2; i++) {
        DISPPARAMS params = {NULL, NULL, 0, 0};
        VARIANT result;
        EXCEPINFO ei;
        UINT argerr = 0;
        VariantInit(&result);
        hr = ITypeInfo_Invoke(ti, &m, 1, flags[i], &params, &result, &ei, &argerr);
        printf("Invoke flags=%d hr=%08lx vt=%d same=%d\n", flags[i], hr, V_VT(&result),
               V_UNKNOWN(&result) == (IUnknown *)&m);
        VariantClear(&result);
    }

    {
        VARIANT v, out;
        V_VT(&v) = VT_UNKNOWN;
        V_UNKNOWN(&v) = (IUnknown *)&m;
        VariantInit(&out);
        m.qi_dispatch = 0;
        hr = VariantChangeType(&out, &v, 0, VT_DISPATCH);
        printf("VariantChangeType VT_UNKNOWN->VT_DISPATCH hr=%08lx vt=%d same=%d "
               "qi_dispatch=%d\n",
               hr, V_VT(&out), V_DISPATCH(&out) == (IDispatch *)&m, m.qi_dispatch);
        VariantClear(&out);
    }
    printf("refs=%ld\n", m.refs);
    ITypeInfo_Release(ti);
    ITypeLib_Release(lib);
    return 0;
}
