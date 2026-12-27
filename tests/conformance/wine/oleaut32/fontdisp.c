/*
 * What Visual Basic 6's runtime asks of OLEAUT32's font objects and
 * VARIANTs when a form or control takes a font: IConnectionPoint's
 * EnumConnections, with which it finds the sink it advised before it
 * unadvises it, IFontDisp::Invoke putting a font's name from another
 * font object, and VariantChangeType of an object, which takes its
 * value (DISPID_VALUE). rust-dos's own test, written with Wine's test
 * framework; fixtures/probe-fontdisp-win98 has its results on Windows
 * 98 SE.
 *
 * Copyright the rust-dos authors
 *
 * This library is free software; you can redistribute it and/or
 * modify it under the terms of the GNU Lesser General Public
 * License as published by the Free Software Foundation; either
 * version 2.1 of the License, or (at your option) any later version.
 */

#define COBJMACROS
#define CONST_VTABLE

#include <stdarg.h>
#include <stdio.h>

#include "windef.h"
#include "winbase.h"
#include "objbase.h"
#include "oleauto.h"
#include "olectl.h"
#include "ocidl.h"

#include "wine/test.h"

/* A sink of IPropertyNotifySink that counts its references. */
static LONG sink_refs;

static HRESULT WINAPI sink_QueryInterface(IPropertyNotifySink *iface, REFIID riid, void **out)
{
    if (IsEqualIID(riid, &IID_IUnknown) || IsEqualIID(riid, &IID_IPropertyNotifySink)) {
        *out = iface;
        IPropertyNotifySink_AddRef(iface);
        return S_OK;
    }
    *out = NULL;
    return E_NOINTERFACE;
}

static ULONG WINAPI sink_AddRef(IPropertyNotifySink *iface)
{
    return ++sink_refs;
}

static ULONG WINAPI sink_Release(IPropertyNotifySink *iface)
{
    return --sink_refs;
}

static HRESULT WINAPI sink_OnChanged(IPropertyNotifySink *iface, DISPID id)
{
    return S_OK;
}

static HRESULT WINAPI sink_OnRequestEdit(IPropertyNotifySink *iface, DISPID id)
{
    return S_OK;
}

static const IPropertyNotifySinkVtbl sink_vtbl = {
    sink_QueryInterface, sink_AddRef, sink_Release, sink_OnChanged, sink_OnRequestEdit
};

static IPropertyNotifySink sink = { &sink_vtbl };

static IFont *new_font(const char *name)
{
    static WCHAR wide[64];
    FONTDESC desc;
    IFont *font = NULL;
    HRESULT hr;

    MultiByteToWideChar(CP_ACP, 0, name, -1, wide, 64);
    desc.cbSizeofstruct = sizeof(desc);
    desc.lpstrName = wide;
    desc.cySize.int64 = 120000;
    desc.sWeight = FW_NORMAL;
    desc.sCharset = ANSI_CHARSET;
    desc.fItalic = FALSE;
    desc.fUnderline = FALSE;
    desc.fStrikethrough = FALSE;
    hr = OleCreateFontIndirect(&desc, &IID_IFont, (void **)&font);
    ok(hr == S_OK, "OleCreateFontIndirect: %08x\n", hr);
    return font;
}

static IConnectionPoint *point_of(IFont *font)
{
    IConnectionPointContainer *container;
    IConnectionPoint *point = NULL;
    HRESULT hr;

    hr = IFont_QueryInterface(font, &IID_IConnectionPointContainer, (void **)&container);
    ok(hr == S_OK, "IConnectionPointContainer: %08x\n", hr);
    hr = IConnectionPointContainer_FindConnectionPoint(container, &IID_IPropertyNotifySink,
                                                       &point);
    ok(hr == S_OK, "FindConnectionPoint: %08x\n", hr);
    IConnectionPointContainer_Release(container);
    return point;
}

static void test_enum_connections(void)
{
    IFont *font = new_font("Arial");
    IConnectionPoint *point = point_of(font);
    IEnumConnections *e = NULL, *copy = NULL;
    CONNECTDATA cd[2];
    DWORD cookie = 0;
    ULONG got;
    HRESULT hr;

    /* With no sinks, an enumerator of none. */
    hr = IConnectionPoint_EnumConnections(point, &e);
    ok(hr == S_OK, "no sinks: %08x\n", hr);
    ok(e != NULL, "no sinks: no enumerator\n");
    if (e) {
        got = 99;
        hr = IEnumConnections_Next(e, 1, cd, &got);
        ok(hr == S_OK, "Next of none: %08x\n", hr);
        ok(got == 0, "Next of none gave %u\n", got);
        IEnumConnections_Release(e);
        e = NULL;
    }

    hr = IConnectionPoint_Advise(point, (IUnknown *)&sink, &cookie);
    ok(hr == S_OK, "Advise: %08x\n", hr);
    ok(cookie != 0, "no cookie\n");
    ok(sink_refs == 1, "after Advise the sink has %d references\n", sink_refs);

    hr = IConnectionPoint_EnumConnections(point, &e);
    ok(hr == S_OK, "EnumConnections: %08x\n", hr);
    if (hr != S_OK) {
        IConnectionPoint_Unadvise(point, cookie);
        IConnectionPoint_Release(point);
        IFont_Release(font);
        return;
    }
    ok(sink_refs == 2, "with an enumerator the sink has %d references\n", sink_refs);

    memset(cd, 0xcc, sizeof(cd));
    got = 99;
    hr = IEnumConnections_Next(e, 2, cd, &got);
    ok(hr == S_OK, "Next of 2: %08x\n", hr);
    ok(got == 1, "Next of 2 gave %u\n", got);
    ok(cd[0].pUnk == (IUnknown *)&sink, "the sink is %p\n", cd[0].pUnk);
    ok(cd[0].dwCookie == cookie, "the cookie is %u, Advise gave %u\n", cd[0].dwCookie, cookie);
    ok(sink_refs == 3, "after Next the sink has %d references\n", sink_refs);
    IUnknown_Release(cd[0].pUnk);

    got = 99;
    hr = IEnumConnections_Next(e, 1, cd, &got);
    ok(hr == S_OK, "Next at the end: %08x\n", hr);
    ok(got == 0, "Next at the end gave %u\n", got);

    hr = IEnumConnections_Next(e, 2, cd, NULL);
    ok(hr == E_INVALIDARG, "Next of 2 with no count: %08x\n", hr);
    hr = IEnumConnections_Next(e, 1, cd, NULL);
    ok(hr == E_INVALIDARG, "Next of 1 with no count: %08x\n", hr);

    hr = IEnumConnections_Reset(e);
    ok(hr == S_OK, "Reset: %08x\n", hr);
    hr = IEnumConnections_Clone(e, &copy);
    ok(hr == S_OK, "Clone: %08x\n", hr);
    hr = IEnumConnections_Skip(e, 1);
    ok(hr == S_OK, "Skip 1: %08x\n", hr);
    got = 99;
    hr = IEnumConnections_Next(e, 1, cd, &got);
    ok(hr == S_OK, "Next after Skip: %08x\n", hr);
    ok(got == 0, "Next after Skip gave %u\n", got);
    hr = IEnumConnections_Skip(e, 1);
    ok(hr == S_OK, "Skip past the end: %08x\n", hr);
    hr = IEnumConnections_Reset(e);
    hr = IEnumConnections_Skip(e, 5);
    ok(hr == S_OK, "Skip 5: %08x\n", hr);
    got = 99;
    hr = IEnumConnections_Next(e, 1, cd, &got);
    ok(hr == S_OK, "Next after Skip 5: %08x\n", hr);
    ok(got == 0, "Next after Skip 5 gave %u\n", got);
    if (got == 1)
        IUnknown_Release(cd[0].pUnk);
    if (copy) {
        got = 99;
        hr = IEnumConnections_Next(copy, 1, cd, &got);
        ok(hr == S_OK, "Next of the clone: %08x\n", hr);
        ok(got == 1, "Next of the clone gave %u\n", got);
        if (got == 1) {
            ok(cd[0].dwCookie == cookie, "the clone's cookie is %u\n", cd[0].dwCookie);
            IUnknown_Release(cd[0].pUnk);
        }
        IEnumConnections_Release(copy);
    }
    IEnumConnections_Release(e);
    ok(sink_refs == 1, "with no enumerator the sink has %d references\n", sink_refs);

    hr = IConnectionPoint_Unadvise(point, cookie);
    ok(hr == S_OK, "Unadvise: %08x\n", hr);
    ok(sink_refs == 0, "the sink has %d references left\n", sink_refs);

    IConnectionPoint_Release(point);
    IFont_Release(font);
}

static void test_put_name_from_font(void)
{
    static const WCHAR courier[] = {'C','o','u','r','i','e','r',' ','N','e','w',0};
    IFont *font = new_font("Arial"), *other = new_font("Courier New");
    IFontDisp *disp, *other_disp;
    DISPID named = DISPID_PROPERTYPUT;
    DISPPARAMS params;
    VARIANT arg, result;
    BSTR name = NULL;
    HRESULT hr;

    IFont_QueryInterface(font, &IID_IFontDisp, (void **)&disp);
    IFont_QueryInterface(other, &IID_IFontDisp, (void **)&other_disp);

    V_VT(&arg) = VT_DISPATCH;
    V_DISPATCH(&arg) = (IDispatch *)other_disp;
    params.rgvarg = &arg;
    params.rgdispidNamedArgs = &named;
    params.cArgs = 1;
    params.cNamedArgs = 1;
    hr = IFontDisp_Invoke(disp, DISPID_FONT_NAME, &IID_NULL, LOCALE_USER_DEFAULT,
                          DISPATCH_PROPERTYPUT, &params, NULL, NULL, NULL);
    ok(hr == S_OK, "putting a font as the name: %08x\n", hr);
    hr = IFont_get_Name(font, &name);
    ok(hr == S_OK, "get_Name: %08x\n", hr);
    ok(name && !lstrcmpW(name, courier), "the name is %s\n", wine_dbgstr_w(name));
    SysFreeString(name);

    /* Its value is a string, not a number: no size from it. */
    hr = IFontDisp_Invoke(disp, DISPID_FONT_SIZE, &IID_NULL, LOCALE_USER_DEFAULT,
                          DISPATCH_PROPERTYPUT, &params, NULL, NULL, NULL);
    ok(hr == DISP_E_TYPEMISMATCH, "putting a font as the size: %08x\n", hr);

    V_VT(&result) = VT_EMPTY;
    hr = VariantChangeType(&result, &arg, 0, VT_BSTR);
    ok(hr == S_OK, "VariantChangeType of a font: %08x\n", hr);
    ok(V_VT(&result) == VT_BSTR, "the type is %d\n", V_VT(&result));
    if (V_VT(&result) == VT_BSTR)
        ok(!lstrcmpW(V_BSTR(&result), courier), "the text is %s\n",
           wine_dbgstr_w(V_BSTR(&result)));
    VariantClear(&result);

    hr = VariantChangeType(&result, &arg, 0, VT_I4);
    ok(hr == DISP_E_TYPEMISMATCH, "a font as a number: %08x\n", hr);

    V_DISPATCH(&arg) = NULL;
    hr = VariantChangeType(&result, &arg, 0, VT_BSTR);
    ok(hr == DISP_E_TYPEMISMATCH, "a null object as text: %08x\n", hr);

    IFontDisp_Release(other_disp);
    IFontDisp_Release(disp);
    IFont_Release(other);
    IFont_Release(font);
}

/* An object whose value is the number 42, or whose Invoke fails. */
static HRESULT invoke_result;
static DISPID invoked_id;
static WORD invoked_flags;
static UINT invoked_args;

static HRESULT WINAPI d_QueryInterface(IDispatch *iface, REFIID riid, void **out)
{
    *out = NULL;
    return E_NOINTERFACE;
}

static ULONG WINAPI d_AddRef(IDispatch *iface)
{
    return 2;
}

static ULONG WINAPI d_Release(IDispatch *iface)
{
    return 1;
}

static HRESULT WINAPI d_GetTypeInfoCount(IDispatch *iface, UINT *n)
{
    return E_NOTIMPL;
}

static HRESULT WINAPI d_GetTypeInfo(IDispatch *iface, UINT i, LCID lcid, ITypeInfo **info)
{
    return E_NOTIMPL;
}

static HRESULT WINAPI d_GetIDsOfNames(IDispatch *iface, REFIID riid, LPOLESTR *names, UINT n,
                                      LCID lcid, DISPID *ids)
{
    return E_NOTIMPL;
}

static HRESULT WINAPI d_Invoke(IDispatch *iface, DISPID id, REFIID riid, LCID lcid, WORD flags,
                               DISPPARAMS *params, VARIANT *result, EXCEPINFO *info, UINT *arg)
{
    invoked_id = id;
    invoked_flags = flags;
    invoked_args = params ? params->cArgs : 99;
    if (invoke_result == S_OK && result) {
        V_VT(result) = VT_I4;
        V_I4(result) = 42;
    }
    return invoke_result;
}

static const IDispatchVtbl d_vtbl = {
    d_QueryInterface, d_AddRef, d_Release, d_GetTypeInfoCount, d_GetTypeInfo,
    d_GetIDsOfNames, d_Invoke
};

static IDispatch d = { &d_vtbl };

static void test_change_type_of_object(void)
{
    static const WCHAR forty_two[] = {'4','2',0};
    VARIANT arg, result;
    IDispatch *p = &d;
    HRESULT hr;

    V_VT(&arg) = VT_DISPATCH;
    V_DISPATCH(&arg) = &d;
    invoked_id = 99;
    invoked_flags = 0;
    invoked_args = 99;
    V_VT(&result) = VT_EMPTY;
    hr = VariantChangeType(&result, &arg, 0, VT_I2);
    ok(hr == S_OK, "VT_I2 of an object: %08x\n", hr);
    ok(V_VT(&result) == VT_I2 && V_I2(&result) == 42, "the result is %d, %d\n", V_VT(&result),
       V_I2(&result));
    ok(invoked_id == DISPID_VALUE, "Invoke of %d\n", invoked_id);
    ok(invoked_flags == DISPATCH_PROPERTYGET, "Invoke with the flags %x\n", invoked_flags);
    ok(invoked_args == 0, "Invoke with %u arguments\n", invoked_args);

    hr = VariantChangeTypeEx(&result, &arg, MAKELCID(0x409, SORT_DEFAULT), 0, VT_BSTR);
    ok(hr == S_OK, "VT_BSTR of an object: %08x\n", hr);
    ok(V_VT(&result) == VT_BSTR && !lstrcmpW(V_BSTR(&result), forty_two),
       "the result is %d\n", V_VT(&result));
    VariantClear(&result);

    V_VT(&arg) = VT_DISPATCH | VT_BYREF;
    V_DISPATCHREF(&arg) = &p;
    hr = VariantChangeType(&result, &arg, 0, VT_I4);
    ok(hr == S_OK, "VT_I4 of an object by reference: %08x\n", hr);
    ok(V_VT(&result) == VT_I4 && V_I4(&result) == 42, "the result is %d\n", V_VT(&result));

    V_VT(&arg) = VT_DISPATCH;
    V_DISPATCH(&arg) = &d;
    invoke_result = E_FAIL;
    V_VT(&result) = VT_EMPTY;
    hr = VariantChangeType(&result, &arg, 0, VT_I4);
    ok(hr == DISP_E_TYPEMISMATCH, "a failed Invoke: %08x\n", hr);
    ok(V_VT(&result) == VT_EMPTY, "after a failed Invoke the type is %d\n", V_VT(&result));
    invoke_result = S_OK;
}

START_TEST(fontdisp)
{
    test_enum_connections();
    test_put_name_from_font();
    test_change_type_of_object();
}
