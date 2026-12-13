/*
 * OleRegGetMiscStatus as Windows 98 SE's OLE32 returned it
 * (fixtures/probe-ole-misc-status): a class that isn't registered, one
 * with no MiscStatus key, and MiscStatus keys and aspect subkeys whose
 * values are read as strtol reads text in base 10. rust-dos's own test,
 * written with Wine's test framework. It makes its own class's keys
 * under HKEY_CLASSES_ROOT\CLSID and deletes them at the end.
 *
 * Copyright the rust-dos authors
 *
 * This library is free software; you can redistribute it and/or
 * modify it under the terms of the GNU Lesser General Public
 * License as published by the Free Software Foundation; either
 * version 2.1 of the License, or (at your option) any later version.
 */

#include <stdarg.h>
#include <stdio.h>

#include "windef.h"
#include "winbase.h"
#include "winreg.h"
#include "objbase.h"
#include "ole2.h"

#include "wine/test.h"

/* {6A1D3C55-0B41-4F9E-9C1F-2D7B5E8A4C01}, a class no one registers. */
static const CLSID test_class = {0x6a1d3c55, 0x0b41, 0x4f9e,
                                 {0x9c, 0x1f, 0x2d, 0x7b, 0x5e, 0x8a, 0x4c, 0x01}};
#define KEY "CLSID\\{6A1D3C55-0B41-4F9E-9C1F-2D7B5E8A4C01}"

static void check(int line, DWORD aspect, HRESULT want_hr, DWORD want)
{
    DWORD status = 0xdeadbeef;
    HRESULT hr = OleRegGetMiscStatus(&test_class, aspect, &status);
    ok_(__FILE__, line)(hr == want_hr, "aspect %u: hr %08x, want %08x\n", aspect, hr, want_hr);
    ok_(__FILE__, line)(status == want, "aspect %u: status %08x, want %08x\n", aspect, status,
                        want);
}

static void set_string(const char *path, const char *text)
{
    LONG r = RegSetValueA(HKEY_CLASSES_ROOT, path, REG_SZ, text, lstrlenA(text));
    ok(r == ERROR_SUCCESS, "RegSetValueA %s: %d\n", path, r);
}

static void delete_tree(void)
{
    RegDeleteKeyA(HKEY_CLASSES_ROOT, KEY "\\MiscStatus\\1");
    RegDeleteKeyA(HKEY_CLASSES_ROOT, KEY "\\MiscStatus");
    RegDeleteKeyA(HKEY_CLASSES_ROOT, KEY);
}

START_TEST(miscstat)
{
    HKEY key;
    DWORD dword = 77;

    delete_tree();
    check(__LINE__, 1, REGDB_E_CLASSNOTREG, 0);

    set_string(KEY, "Probe class");
    check(__LINE__, 1, S_OK, 0);

    RegCreateKeyA(HKEY_CLASSES_ROOT, KEY "\\MiscStatus", &key);
    RegCloseKey(key);
    check(__LINE__, 1, S_OK, 0);

    set_string(KEY "\\MiscStatus", "131473");
    check(__LINE__, 1, S_OK, 131473);
    check(__LINE__, 4, S_OK, 131473);

    /* A subkey for the aspect takes the place of the key's value, even
     * with no value of its own. */
    RegCreateKeyA(HKEY_CLASSES_ROOT, KEY "\\MiscStatus\\1", &key);
    RegCloseKey(key);
    check(__LINE__, 1, S_OK, 0);

    set_string(KEY "\\MiscStatus\\1", "5");
    check(__LINE__, 1, S_OK, 5);
    check(__LINE__, 2, S_OK, 131473);

    set_string(KEY "\\MiscStatus\\1", "0x10");
    check(__LINE__, 1, S_OK, 0);
    set_string(KEY "\\MiscStatus\\1", " 12abc");
    check(__LINE__, 1, S_OK, 12);
    set_string(KEY "\\MiscStatus\\1", "abc");
    check(__LINE__, 1, S_OK, 0);
    set_string(KEY "\\MiscStatus\\1", "4294967297");
    check(__LINE__, 1, S_OK, 0x7fffffff);

    RegDeleteKeyA(HKEY_CLASSES_ROOT, KEY "\\MiscStatus\\1");
    if (RegOpenKeyA(HKEY_CLASSES_ROOT, KEY "\\MiscStatus", &key) == ERROR_SUCCESS) {
        RegSetValueExA(key, NULL, 0, REG_DWORD, (BYTE *)&dword, 4);
        RegCloseKey(key);
    }
    check(__LINE__, 1, S_OK, 0);

    delete_tree();
}
