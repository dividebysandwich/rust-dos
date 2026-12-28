#include <windows.h>
#include <stdio.h>
#include <string.h>

typedef struct {
    DWORD data1;
    WORD data2, data3;
    BYTE data4[8];
} ClassId;

typedef struct Object Object;

typedef struct {
    LONG (FAR CDECL *query)(Object FAR *, const ClassId FAR *,
                            void FAR * FAR *);
    DWORD (FAR CDECL *add_ref)(Object FAR *);
    DWORD (FAR CDECL *release)(Object FAR *);
} Methods;

struct Object {
    Methods FAR *methods;
    DWORD references;
};

typedef LONG (FAR PASCAL *Initialize)(void FAR *);
typedef void (FAR PASCAL *Uninitialize)(void);
typedef LONG (FAR PASCAL *Register)(Object FAR *, const ClassId FAR *,
                                  DWORD, DWORD FAR *);
typedef LONG (FAR PASCAL *Revoke)(DWORD, void FAR *);
typedef LONG (FAR PASCAL *Get)(const ClassId FAR *, void FAR *,
                             Object FAR * FAR *);

static const ClassId example = {
    0xD2312B19UL, 0xAFE5, 0x43A3, {0x90, 0x40, 1, 2, 3, 4, 5, 6}
};
static const ClassId alternate = {
    0xD2312B1AUL, 0xAFE5, 0x43A3, {0x90, 0x40, 1, 2, 3, 4, 5, 6}
};
static const ClassId unknown = {
    0, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}
};
static DWORD queries, adds, releases;
static DWORD queried_ids[64];
static Object saved;
static Object sentinel;
static Register register_object;
static Revoke revoke_object;
static Get get_object;
static Initialize initialize_again;
static Uninitialize uninitialize_again;
static unsigned int reenter;
static LONG nested_result, lookup_before, lookup_after;

static DWORD FAR CDECL __loadds add_ref(Object FAR *object)
{
    ++adds;
    return ++object->references;
}

static LONG FAR CDECL __loadds query(Object FAR *object,
                                     const ClassId FAR *iid,
                             void FAR * FAR *out)
{
    if (queries < 64)
        queried_ids[queries] = iid->data1;
    ++queries;
    if (memcmp(iid, &unknown, sizeof unknown) != 0) {
        *out = NULL;
        return 0x80004002UL;
    }
    *out = object;
    add_ref(object);
    return 0;
}

static LONG lookup_during_release(void)
{
    Object FAR *object = NULL;
    LONG result = get_object(&example, NULL, &object);
    if (result == 0 && object)
        object->methods->release(object);
    return result;
}

static DWORD FAR CDECL __loadds release(Object FAR *object)
{
    DWORD remaining;
    unsigned int mode = reenter;
    ++releases;
    remaining = --object->references;
    if (mode) {
        reenter = 0;
        lookup_before = lookup_during_release();
        nested_result = initialize_again(NULL);
        lookup_after = lookup_during_release();
        if (mode == 2 && nested_result >= 0)
            uninitialize_again();
    }
    return remaining;
}

static Methods methods = { query, add_ref, release };

static void check_get(FILE *out, const char *label, void FAR *reserved)
{
    Object FAR *object = &sentinel;
    LONG result = get_object(&example, reserved, &object);
    fprintf(out, "%s hr=%08lX preserved=%u null=%u same=%u\n",
            label, result, object == &sentinel, object == NULL,
            object == &saved);
    if (object == &saved)
        object->methods->release(object);
}

static void check_register(FILE *out, const char *label, DWORD flags)
{
    DWORD cookie = 0x7A6B5C4DUL;
    LONG result = register_object(&saved, &example, flags, &cookie);
    fprintf(out, "%s hr=%08lX cookie-written=%u refs=%lu\n",
            label, result, cookie != 0x7A6B5C4DUL, saved.references);
    if (result == 0) {
        check_get(out, "registered lookup", NULL);
        result = revoke_object(cookie, NULL);
        fprintf(out, "revoke hr=%08lX refs=%lu\n", result, saved.references);
        check_get(out, "lookup after revoke", NULL);
    }
    fprintf(out, "queries=%lu adds=%lu releases=%lu\n",
            queries, adds, releases);
}

static void check_distinct_duplicate(FILE *out)
{
    DWORD first = 0, second = 0;
    Object FAR *looked_up = &sentinel;
    Object other;
    LONG result;

    other.methods = &methods;
    other.references = 1;
    result = register_object(&saved, &example, 0, &first);
    fprintf(out, "distinct first hr=%08lX refs=%lu\n",
            result, saved.references);
    result = register_object(&other, &example, 0, &second);
    fprintf(out, "distinct second hr=%08lX refs=%lu other=%lu\n",
            result, saved.references, other.references);
    result = get_object(&example, NULL, &looked_up);
    fprintf(out, "distinct lookup hr=%08lX first=%u second=%u\n",
            result, looked_up == &saved, looked_up == &other);
    if (result == 0)
        looked_up->methods->release(looked_up);
    result = revoke_object(first, NULL);
    fprintf(out, "distinct revoke first hr=%08lX refs=%lu other=%lu\n",
            result, saved.references, other.references);
    result = get_object(&example, NULL, &looked_up);
    fprintf(out, "distinct lookup after revoke hr=%08lX second=%u\n",
            result, looked_up == &other);
    if (result == 0)
        looked_up->methods->release(looked_up);
    result = revoke_object(second, NULL);
    fprintf(out, "distinct revoke second hr=%08lX other=%lu\n",
            result, other.references);
}

static void check_alternate_class(FILE *out)
{
    DWORD first = 0, second = 0, query_start;
    LONG result;

    result = register_object(&saved, &example, 0, &first);
    fprintf(out, "alternate first hr=%08lX refs=%lu\n",
            result, saved.references);
    query_start = queries;
    result = register_object(&saved, &alternate, 0, &second);
    fprintf(out, "alternate second hr=%08lX refs=%lu queries=%lu\n",
            result, saved.references, queries - query_start);
    result = revoke_object(first, NULL);
    fprintf(out, "alternate revoke first hr=%08lX refs=%lu\n",
            result, saved.references);
    result = revoke_object(second, NULL);
    fprintf(out, "alternate revoke second hr=%08lX refs=%lu\n",
            result, saved.references);
}

static void check_invalid_arguments(FILE *out)
{
    DWORD cookie = 0x7A6B5C4DUL;
    LONG result = get_object(&example, NULL, NULL);
    fprintf(out, "lookup without output hr=%08lX\n", result);
    result = register_object(NULL, &example, 0, &cookie);
    fprintf(out, "register without object hr=%08lX cookie=%08lX\n",
            result, cookie);
}

static void check_reentry(FILE *out, unsigned int mode)
{
    DWORD cookie = 0;
    LONG result;
    result = register_object(&saved, &example, 0, &cookie);
    fprintf(out, "reentry %u register hr=%08lX refs=%lu\n",
            mode, result, saved.references);
    reenter = mode;
    nested_result = 0x7A6B5C4DUL;
    uninitialize_again();
    fprintf(out, "reentry %u initialize hr=%08lX refs=%lu\n",
            mode, nested_result, saved.references);
    fprintf(out, "reentry %u lookup before=%08lX after=%08lX\n",
            mode, lookup_before, lookup_after);
    check_get(out, "lookup after reentry", NULL);
    if (mode == 1 && nested_result >= 0)
        uninitialize_again();
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    HINSTANCE ole = LoadLibrary("COMPOBJ.DLL");
    HINSTANCE disp = LoadLibrary("OLE2DISP.DLL");
    Initialize initialize;
    Uninitialize uninitialize;
    FILE *out = fopen("C:\\PRB\\ACTOBJ.TXT", "w");
    LONG result;
    DWORD first = 0x7A6B5C4DUL, second = 0x7A6B5C4DUL;
    unsigned int at;

    if (!out)
        return 1;
    setvbuf(out, NULL, _IONBF, 0);
    fputs("started\n", out);
    if (ole < 32 || disp < 32) {
        fprintf(out, "load COMPOBJ=%u OLE2DISP=%u\ndone\n", ole, disp);
        fclose(out);
        return 1;
    }
    initialize = (Initialize)GetProcAddress(ole, "CoInitialize");
    uninitialize = (Uninitialize)GetProcAddress(ole, "CoUninitialize");
    register_object = (Register)GetProcAddress(disp, MAKEINTRESOURCE(35));
    revoke_object = (Revoke)GetProcAddress(disp, MAKEINTRESOURCE(36));
    get_object = (Get)GetProcAddress(disp, MAKEINTRESOURCE(37));
    if (!initialize || !uninitialize || !register_object || !revoke_object ||
        !get_object) {
        fputs("missing export\ndone\n", out);
        fclose(out);
        return 2;
    }

    initialize_again = initialize;
    uninitialize_again = uninitialize;
    saved.methods = &methods;
    saved.references = 1;
    check_get(out, "before initialize", NULL);
    result = register_object(&saved, &example, 0, &first);
    fprintf(out, "register before init hr=%08lX preserved=%u\n",
            result, first == 0x7A6B5C4DUL);
    result = revoke_object(first, NULL);
    fprintf(out, "revoke before init hr=%08lX\n", result);
    fputs("calling initialize\n", out);
    result = initialize(NULL);
    fprintf(out, "initialize hr=%08lX\n", result);
    check_get(out, "unregistered lookup", NULL);
    check_get(out, "reserved pointer", &sentinel);
    fclose(out);
    out = fopen("C:\\PRB\\ACTOBJ.TXT", "a");
    if (!out)
        return 3;
    check_register(out, "register strong", 0);
    check_register(out, "register weak", 1);
    check_register(out, "register other flag", 2);
    result = revoke_object(0x7A6B5C4DUL, NULL);
    fprintf(out, "unknown revoke hr=%08lX\n", result);
    result = register_object(&saved, &example, 0, &first);
    fprintf(out, "first duplicate hr=%08lX refs=%lu\n",
            result, saved.references);
    result = register_object(&saved, &example, 0, &second);
    fprintf(out, "second duplicate hr=%08lX refs=%lu different=%u\n",
            result, saved.references, first != second);
    result = revoke_object(second, &sentinel);
    fprintf(out, "revoke duplicate and reserved hr=%08lX refs=%lu\n",
            result, saved.references);
    check_get(out, "lookup after duplicate revoke", NULL);
    uninitialize();
    fprintf(out, "uninitialize with registration refs=%lu\n",
            saved.references);
    result = initialize(NULL);
    fprintf(out, "second initialize hr=%08lX\n", result);
    check_get(out, "lookup after reinitialize", NULL);
    check_distinct_duplicate(out);
    check_alternate_class(out);
    check_invalid_arguments(out);
    check_reentry(out, 1);
    result = initialize(NULL);
    fprintf(out, "initialize for balanced reentry hr=%08lX\n", result);
    check_reentry(out, 2);
    for (at = 0; at < queries && at < 64; ++at)
        fprintf(out, "queried[%u]=%08lX\n", at, queried_ids[at]);
    check_get(out, "after uninitialize", NULL);
    fputs("done\n", out);
    fclose(out);
    return 0;
}
