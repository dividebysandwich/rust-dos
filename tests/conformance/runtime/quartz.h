/*
 * Included before each of quartz's tests, after compat.h.
 *
 * MinGW's dshow.h includes strsafe.h, which without STRSAFE_NO_DEPRECATE
 * renames lstrcpyA, lstrcatA and lstrcpyW, which filtergraph.c and
 * filtermapper.c call. avisplitter.c uses CLSID_NullRenderer, of
 * DirectX 8's qedit.h, which MinGW's headers lack: quartz.c has it.
 *
 * Part of rust-dos, GPL-2.0-or-later.
 */

#define STRSAFE_NO_DEPRECATE

struct _GUID;
#define CLSID_NullRenderer conformance_CLSID_NullRenderer
extern const struct _GUID conformance_CLSID_NullRenderer;
