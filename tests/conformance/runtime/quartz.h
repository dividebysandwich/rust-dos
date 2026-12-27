/*
 * Included before each of quartz's tests, after compat.h.
 *
 * MinGW's dshow.h includes strsafe.h, which without STRSAFE_NO_DEPRECATE
 * renames lstrcpyA, lstrcatA and lstrcpyW, which filtergraph.c and
 * filtermapper.c call. avisplitter.c uses CLSID_NullRenderer, of
 * DirectX 8's qedit.h, which Wine's uuids.h declares and MinGW's
 * headers don't. As compat.h does for GUID_NULL, a declaration is all
 * C needs: libstrmiids, which the tests link for DirectShow's GUIDs,
 * has the GUID.
 *
 * Part of rust-dos, GPL-2.0-or-later.
 */

#define STRSAFE_NO_DEPRECATE

extern const struct _GUID CLSID_NullRenderer;
