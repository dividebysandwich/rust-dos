/*
 * CLSID_NullRenderer, which quartz's avisplitter.c uses and MinGW's
 * headers lack (quartz.h), as Wine's uuids.h has it.
 *
 * Part of rust-dos, GPL-2.0-or-later.
 */

#include <guiddef.h>

const GUID conformance_CLSID_NullRenderer = {
    0xc1f400a4, 0x3f08, 0x11d3, {0x9f, 0x0b, 0x00, 0x60, 0x08, 0x03, 0x9e, 0x37}};
