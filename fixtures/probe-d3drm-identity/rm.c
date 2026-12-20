#include <windows.h>
static HANDLE output;
static const GUID unk = {0, 0, 0, {0xc0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID rm1 = {0x2bc49361, 0x8327, 0x11cf,
                         {0xac, 0x4a, 0, 0, 0xc0, 0x38, 0x25, 0xa1}};
static const GUID rm2 = {0x4516ecc8, 0x8f20, 0x11d0,
                         {0x9b, 0x6d, 0, 0, 0xc0, 0x78, 0x1b, 0xc3}};
static const GUID rm3 = {0x4516ec83, 0x8f20, 0x11d0,
                         {0x9b, 0x6d, 0, 0, 0xc0, 0x78, 0x1b, 0xc3}};
static const GUID missing = {0x12345678, 0, 0, {0}};
typedef struct Object Object;
typedef struct {
  HRESULT (WINAPI *query)(Object *, const GUID *, Object **);
  ULONG (WINAPI *add)(Object *);
  ULONG (WINAPI *drop)(Object *);
} Methods;
struct Object { Methods *v; };
typedef HRESULT (WINAPI *Create)(Object **);
static void line(char *fmt, ...) {
  char text[256];
  DWORD n;
  va_list ap;
  va_start(ap, fmt);
  wvsprintfA(text, fmt, ap);
  va_end(ap);
  lstrcatA(text, "\r\n");
  WriteFile(output, text, lstrlenA(text), &n, NULL);
  FlushFileBuffers(output);
}
static void check(char *tag, Object *from, Object *a, Object *b, Object *third) {
  const GUID *ids[] = {&unk, &rm1, &rm2, &rm3, &missing};
  char *names[] = {"unknown", "rm1", "rm2", "rm3", "missing"};
  int i;
  line("%s add=%u", tag, from->v->add(from));
  line("%s release=%u", tag, from->v->drop(from));
  for (i = 0; i < 5; ++i) {
    Object *got = from;
    HRESULT hr = from->v->query(from, ids[i], &got);
    line("%s -> %s hr=%08x first=%d second=%d third=%d null=%d", tag, names[i],
         hr, got == a, got == b, got == third, !got);
    if (!hr && got) line("release=%u", got->v->drop(got));
  }
}
void start(void) {
  HMODULE dll = LoadLibraryA("D3DRM.DLL");
  Create create = (Create)GetProcAddress(dll, "Direct3DRMCreate");
  Object *a = NULL, *b = NULL, *c = NULL, *third = NULL;
  HRESULT hr;
  output = CreateFileA("C:\\RM.TXT", GENERIC_WRITE, 0, NULL,
                       CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
  if (!create) ExitProcess(1);
  hr = create(&a);
  line("create=%08x", hr);
  if (hr || !a) ExitProcess(2);
  hr = a->v->query(a, &rm2, &b);
  line("second=%08x present=%d same=%d", hr, !!b, b == a);
  if (!b) ExitProcess(3);
  hr = b->v->query(b, &rm3, &third);
  line("third=%08x present=%d", hr, !!third);
  if (third) check("third", third, a, b, third);
  check("first", a, a, b, third);
  if (b) check("second", b, a, b, third);
  hr = create(&c);
  line("another=%08x distinct=%d", hr, c != a && c != b);
  if (c) line("another release=%u", c->v->drop(c));
  if (third) line("third release=%u", third->v->drop(third));
  line("first release=%u", a->v->drop(a));
  if (b) {
    check("survivor", b, a, b, third);
    line("last release=%u", b->v->drop(b));
  }
  a = b = NULL;
  if (!create(&a) && !a->v->query(a, &rm2, &b)) {
    line("second release=%u", b->v->drop(b));
    check("reverse", a, a, b, NULL);
    line("last release=%u", a->v->drop(a));
  }
  a = b = third = NULL;
  if (!create(&a) && !a->v->query(a, &rm2, &b) &&
      !b->v->query(b, &rm3, &third)) {
    line("retire first=%u", a->v->drop(a));
    line("retire second=%u", b->v->drop(b));
    check("sole-third", third, a, b, third);
    line("last third=%u", third->v->drop(third));
  }
  line("done");
  CloseHandle(output);
  ExitProcess(0);
}
