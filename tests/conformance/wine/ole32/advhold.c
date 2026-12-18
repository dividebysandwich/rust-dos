/*
 * The OLE advise holder that CreateOleAdviseHolder makes, as Windows 98
 * SE's OLE32 has it (fixtures/probe-advise-holder-win98): the cookies
 * Advise gives, the references the holder takes and gives back, the
 * calls SendOnRename, SendOnSave and SendOnClose make, Unadvise of a
 * cookie that names no sink, EnumAdvise, and the holder's last Release.
 * rust-dos's own test, written with Wine's test framework. MFC's
 * COleControl keeps its control's sinks in such a holder.
 *
 * Copyright the rust-dos authors
 *
 * This library is free software; you can redistribute it and/or
 * modify it under the terms of the GNU Lesser General Public
 * License as published by the Free Software Foundation; either
 * version 2.1 of the License, or (at your option) any later version.
 */

#define COBJMACROS
#include <stdarg.h>
#include <stdio.h>

#include "windef.h"
#include "winbase.h"
#include "objbase.h"
#include "ole2.h"

#include "wine/test.h"

#ifndef OLE_E_NOCONNECTION
#define OLE_E_NOCONNECTION 0x80040004
#endif

/* A sink that counts its references and the calls it gets. */
struct sink {
    IAdviseSink IAdviseSink_iface;
    LONG refs;
    int renames, saves, closes;
    IMoniker *moniker;
};

static struct sink *impl(IAdviseSink *iface)
{
    return CONTAINING_RECORD(iface, struct sink, IAdviseSink_iface);
}

static HRESULT WINAPI sink_QueryInterface(IAdviseSink *iface, REFIID iid, void **out)
{
    if (IsEqualIID(iid, &IID_IUnknown) || IsEqualIID(iid, &IID_IAdviseSink)) {
        *out = iface;
        IAdviseSink_AddRef(iface);
        return S_OK;
    }
    *out = NULL;
    return E_NOINTERFACE;
}

static ULONG WINAPI sink_AddRef(IAdviseSink *iface)
{
    return ++impl(iface)->refs;
}

static ULONG WINAPI sink_Release(IAdviseSink *iface)
{
    return --impl(iface)->refs;
}

static void WINAPI sink_OnDataChange(IAdviseSink *iface, FORMATETC *format, STGMEDIUM *medium)
{
}

static void WINAPI sink_OnViewChange(IAdviseSink *iface, DWORD aspect, LONG index)
{
}

static void WINAPI sink_OnRename(IAdviseSink *iface, IMoniker *moniker)
{
    impl(iface)->renames++;
    impl(iface)->moniker = moniker;
}

static void WINAPI sink_OnSave(IAdviseSink *iface)
{
    impl(iface)->saves++;
}

static void WINAPI sink_OnClose(IAdviseSink *iface)
{
    impl(iface)->closes++;
}

static const IAdviseSinkVtbl sink_vtbl = {
    sink_QueryInterface, sink_AddRef,  sink_Release, sink_OnDataChange,
    sink_OnViewChange,   sink_OnRename, sink_OnSave, sink_OnClose,
};

static void init(struct sink *s)
{
    memset(s, 0, sizeof(*s));
    s->IAdviseSink_iface.lpVtbl = &sink_vtbl;
    s->refs = 1;
}

static void test_holder(void)
{
    struct sink a, b;
    IOleAdviseHolder *holder = NULL, *again;
    IUnknown *unknown;
    IEnumSTATDATA *e = (IEnumSTATDATA *)0xdeadbeef;
    DWORD ca = 0xdeadbeef, cb = 0xdeadbeef, cc;
    void *out;
    HRESULT hr;
    ULONG refs;

    init(&a);
    init(&b);

    hr = CreateOleAdviseHolder(&holder);
    ok(hr == S_OK, "CreateOleAdviseHolder: %08x\n", hr);
    ok(holder != NULL, "no holder\n");
    if (!holder)
        return;

    hr = IOleAdviseHolder_QueryInterface(holder, &IID_IUnknown, (void **)&unknown);
    ok(hr == S_OK && unknown == (IUnknown *)holder, "QueryInterface(IUnknown): %08x %p\n", hr,
       unknown);
    refs = IUnknown_Release(unknown);
    ok(refs == 1, "Release after QueryInterface: %u\n", refs);
    hr = IOleAdviseHolder_QueryInterface(holder, &IID_IOleAdviseHolder, (void **)&again);
    ok(hr == S_OK && again == holder, "QueryInterface(IOleAdviseHolder): %08x\n", hr);
    refs = IOleAdviseHolder_AddRef(holder);
    ok(refs == 3, "AddRef: %u\n", refs);
    IOleAdviseHolder_Release(holder);
    IOleAdviseHolder_Release(holder);
    out = (void *)0xdeadbeef;
    hr = IOleAdviseHolder_QueryInterface(holder, &IID_IAdviseSink, &out);
    ok(hr == E_NOINTERFACE && out == NULL, "QueryInterface(IAdviseSink): %08x %p\n", hr, out);

    /* Cookies count from 1, and the holder holds a reference. */
    hr = IOleAdviseHolder_Advise(holder, &a.IAdviseSink_iface, &ca);
    ok(hr == S_OK && ca == 1, "Advise(a): %08x, cookie %u\n", hr, ca);
    ok(a.refs == 2, "a's references after Advise: %d\n", a.refs);
    hr = IOleAdviseHolder_Advise(holder, &b.IAdviseSink_iface, &cb);
    ok(hr == S_OK && cb == 2, "Advise(b): %08x, cookie %u\n", hr, cb);

    hr = IOleAdviseHolder_SendOnSave(holder);
    ok(hr == S_OK, "SendOnSave: %08x\n", hr);
    hr = IOleAdviseHolder_SendOnClose(holder);
    ok(hr == S_OK, "SendOnClose: %08x\n", hr);
    hr = IOleAdviseHolder_SendOnRename(holder, (IMoniker *)0x1234);
    ok(hr == S_OK, "SendOnRename: %08x\n", hr);
    ok(a.saves == 1 && a.closes == 1 && a.renames == 1, "a's calls: %d %d %d\n", a.saves,
       a.closes, a.renames);
    ok(b.saves == 1 && b.closes == 1 && b.renames == 1, "b's calls: %d %d %d\n", b.saves,
       b.closes, b.renames);
    ok(a.moniker == (IMoniker *)0x1234, "OnRename's moniker: %p\n", a.moniker);

    hr = IOleAdviseHolder_EnumAdvise(holder, &e);
    ok(hr == E_NOTIMPL, "EnumAdvise: %08x\n", hr);
    ok(e == NULL, "EnumAdvise's enumerator: %p\n", e);

    /* Unadvise gives the reference back; the cookie then names nothing. */
    hr = IOleAdviseHolder_Unadvise(holder, ca);
    ok(hr == S_OK, "Unadvise(a): %08x\n", hr);
    ok(a.refs == 1, "a's references after Unadvise: %d\n", a.refs);
    hr = IOleAdviseHolder_Unadvise(holder, ca);
    ok(hr == OLE_E_NOCONNECTION, "Unadvise(a) again: %08x\n", hr);
    hr = IOleAdviseHolder_Unadvise(holder, 0);
    ok(hr == OLE_E_NOCONNECTION, "Unadvise(0): %08x\n", hr);
    hr = IOleAdviseHolder_Unadvise(holder, 12345);
    ok(hr == OLE_E_NOCONNECTION, "Unadvise(12345): %08x\n", hr);

    hr = IOleAdviseHolder_SendOnSave(holder);
    ok(hr == S_OK && a.saves == 1 && b.saves == 2, "SendOnSave after Unadvise: %08x %d %d\n",
       hr, a.saves, b.saves);

    /* A free slot's cookie is given again. */
    hr = IOleAdviseHolder_Advise(holder, &a.IAdviseSink_iface, &cc);
    ok(hr == S_OK && cc == 1, "Advise(a) again: %08x, cookie %u\n", hr, cc);
    IOleAdviseHolder_Unadvise(holder, cc);

    /* The last Release gives back the references it holds. */
    refs = IOleAdviseHolder_Release(holder);
    ok(refs == 0, "last Release: %u\n", refs);
    ok(b.refs == 1, "b's references after the holder's Release: %d\n", b.refs);
}

static void test_many(void)
{
    struct sink a;
    IOleAdviseHolder *holder = NULL;
    DWORD cookies[25];
    int i, distinct = 1;
    HRESULT hr;

    init(&a);
    hr = CreateOleAdviseHolder(&holder);
    ok(hr == S_OK, "CreateOleAdviseHolder: %08x\n", hr);
    if (!holder)
        return;
    for (i = 0; i < 25; i++) {
        hr = IOleAdviseHolder_Advise(holder, &a.IAdviseSink_iface, &cookies[i]);
        ok(hr == S_OK, "Advise %d: %08x\n", i, hr);
        if (cookies[i] != (DWORD)i + 1)
            distinct = 0;
    }
    ok(distinct, "the cookies aren't 1 to 25\n");
    ok(a.refs == 26, "references after 25 Advises: %d\n", a.refs);
    hr = IOleAdviseHolder_SendOnClose(holder);
    ok(hr == S_OK && a.closes == 25, "SendOnClose: %08x, %d calls\n", hr, a.closes);
    IOleAdviseHolder_Release(holder);
    ok(a.refs == 1, "references after the holder's Release: %d\n", a.refs);
}

START_TEST(advhold)
{
    test_holder();
    test_many();
}
