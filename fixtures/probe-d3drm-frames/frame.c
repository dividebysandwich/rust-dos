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
static const GUID versions[] = {
  {0xeb16cb03,0xd271,0x11ce,{0xac,0x48,0,0,0xc0,0x38,0x25,0xa1}},
  {0xc3dfbd60,0x3988,0x11d0,{0x9e,0xc2,0,0,0xc0,0x29,0x1a,0xc3}},
  {0xff6b7f70,0xa40e,0x11d1,{0x91,0xf9,0,0,0xf8,0x75,0x8e,0x66}},
  {0xeb16cb00,0xd271,0x11ce,{0xac,0x48,0,0,0xc0,0x38,0x25,0xa1}},
  {0xeb16cb04,0xd271,0x11ce,{0xac,0x48,0,0,0xc0,0x38,0x25,0xa1}},
  {0x4516ec7c,0x8f20,0x11d0,{0x9b,0x6d,0,0,0xc0,0x78,0x1b,0xc3}}
};
typedef HRESULT (WINAPI *Frame)(Object *,Object *,Object **);
typedef HRESULT (WINAPI *Get)(Object *,Object **);
static Object *view(Object *frame, int i) {
  Object *result = NULL;
  if (frame && frame->v->query(frame, versions+i, &result)) ExitProcess(3);
  return result;
}
static void relations(char *tag, Object *frame, Object *parent, Object *scene) {
  int i, j;
  for (i = 0; i < 3; ++i) {
    Object *one = view(frame, i);
    for (j = 0; j < 2; ++j) {
      Object *got = one;
      Object *expected = view(j ? scene : parent, i == 2 ? 2 : 0);
      Get get = (Get)((void **)one->v)[j ? 26 : 23];
      HRESULT hr = get(one, &got);
      line("%s v%d %s=%08x match=%d null=%d", tag, i+1, j ? "scene" : "parent",
           hr, got == expected, !got);
      if (!hr && got) got->v->drop(got);
      if (expected) expected->v->drop(expected);
    }
    one->v->drop(one);
  }
}
static void refs(char *tag, Object *first) {
  first->v->add(first);
  line("%s first=%u", tag, first->v->drop(first));
}
#ifdef FRAME_TRANSFORM
#include "transform.h"
#elif defined(FRAME_LIGHT)
#include "light.h"
#else
static void exercise(Object *first, Object *from, int index) {
  Frame create = (Frame)((void **)from->v)[4];
  Object *root = NULL, *child = NULL, *table[7] = {0};
  int i, j;
  HRESULT hr;
  refs("before", first);
  hr = create(from, NULL, &root);
  refs("after", first);
  line("version=%d root=%08x", index, hr);
  if (hr || !root) return;
  for (i = 0; i < 7; ++i) {
    hr = root->v->query(root, i == 6 ? &unk : &versions[i], &table[i]);
    for (j = 0; j < i && table[j] != table[i]; ++j) {}
    line("query=%d hr=%08x original=%d alias=%d", i, hr,
         table[i] == root, j);
  }
  for (i = 6; i >= 0; --i) {
    if (table[i]) line("drop=%d count=%u", i, table[i]->v->drop(table[i]));
  }
  for (i = 0; i < 7; ++i) {
    Object *got = from;
    Object *other = table[(i + 1) % 7];
    line("add view=%d count=%u", i, table[i]->v->add(table[i]));
    line("balance view=%d count=%u", (i + 1) % 7, other->v->drop(other));
    hr = table[i]->v->query(table[i], &missing, &got);
    line("missing from=%d hr=%08x unchanged=%d", i, hr, got == from);
    for (j = 0; j < 7; ++j) {
      hr = table[i]->v->query(table[i], j == 6 ? &unk : &versions[j], &got);
      if (hr || got != table[j]) ExitProcess(4);
      got->v->drop(got);
    }
  }
  line("cross queries=49");
  line("owner add=%u", from->v->add(from));
  from->v->drop(from);
  relations("top", root, NULL, root);
  hr = create(from, root, &child);
  line("child=%08x", hr);
  refs("child", first);
  if (!hr && child) {
    Object *leaf = NULL, *arg = view(child, index == 3 ? 2 : 0);
    relations("child", child, root, root);
    hr = create(from, arg, &leaf);
    arg->v->drop(arg);
    line("leaf=%08x", hr);
    refs("leaf", first);
    if (!hr && leaf) {
      relations("leaf", leaf, child, root);
      line("parent release=%u", root->v->drop(root));
      refs("orphaned", first);
      root = NULL;
      relations("orphan", child, NULL, child);
      relations("under orphan", leaf, child, child);
      line("child release=%u", child->v->drop(child));
      relations("detached", leaf, NULL, leaf);
      line("leaf release=%u", leaf->v->drop(leaf));
      refs("end", first);
      return;
    }
    line("child release=%u", child->v->drop(child));
  }
  line("root release=%u", root->v->drop(root));
}
#endif
void start(void) {
  HMODULE dll = LoadLibraryA("D3DRM.DLL");
  Create create = (Create)GetProcAddress(dll, "Direct3DRMCreate");
  Object *a = NULL, *b = NULL;
  output = CreateFileA("C:\\FRAME.TXT", GENERIC_WRITE, 0, NULL,
                       CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
  if (!create || create(&a)) ExitProcess(1);
  exercise(a, a, 1);
  if (!a->v->query(a, &rm2, &b)) {
    exercise(a, b, 2);
    b->v->drop(b);
  }
  if (!a->v->query(a, &rm3, &b)) {
    exercise(a, b, 3);
    b->v->drop(b);
  }
#ifdef FRAME_LIGHT_LIST
  cross_root(create,a,0);
  cross_root(create,a,1);
#endif
#if !defined(FRAME_LIGHT) && !defined(FRAME_TRANSFORM)
  {
    Frame create_frame = (Frame)((void **)a->v)[4];
    Object *one, *two, *child, *sibling;
    if (create_frame(a, NULL, &one) || create_frame(a, NULL, &two))
      ExitProcess(5);
    refs("two roots", a);
    if (create_frame(a, one, &child) || create_frame(a, one, &sibling))
      ExitProcess(6);
    refs("siblings", a);
    line("child first=%u", child->v->drop(child));
    line("sibling first=%u", sibling->v->drop(sibling));
    refs("attached", a);
    line("release parent=%u", one->v->drop(one));
    refs("one root", a);
    line("release other=%u", two->v->drop(two));
    refs("no frames", a);
  }
  {
    Frame make = (Frame)((void **)a->v)[4];
    Object *owner, *parent, *child, *unrelated;
    HRESULT hr;
    if (create(&owner) || make(a, NULL, &parent)) ExitProcess(7);
    refs("left before", a);
    refs("right before", owner);
    if (make(owner, NULL, &unrelated)) ExitProcess(8);
    refs("left separate", a);
    refs("right separate", owner);
    line("unrelated release=%u", unrelated->v->drop(unrelated));
    child = owner;
    hr = make(owner, parent, &child);
    line("foreign=%08x unchanged=%d null=%d", hr, child == owner, !child);
    refs("left during", a);
    refs("right during", owner);
    if (!hr && child) relations("foreign", child, parent, parent);
    line("foreign parent release=%u", parent->v->drop(parent));
    refs("left after", a);
    refs("right after", owner);
    if (!hr && child) {
      relations("survivor", child, NULL, child);
      line("survivor release=%u", child->v->drop(child));
    }
    refs("left final", a);
    if (make(owner, NULL, &unrelated)) ExitProcess(9);
    refs("left restart", a);
    refs("right restart", owner);
    line("restart release=%u", unrelated->v->drop(unrelated));
    line("right release=%u", owner->v->drop(owner));
  }
#endif
  line("release=%u", a->v->drop(a));
  line("done");
  CloseHandle(output);
  ExitProcess(0);
}
