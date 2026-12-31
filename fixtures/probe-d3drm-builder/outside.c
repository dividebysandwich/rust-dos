/* AddFaces of a Retained Mode mesh builder whose face data names a point or
   a normal that isn't there, on Windows 98 SE, as a model of Agile Warrior
   F-111X has it. With the first version of the interfaces and no screen, so
   that it also runs on DirectX 3's D3DRM.DLL: put one beside the program.
   On top of builder.c. */
#define BUILDER_PART
#include "builder.c"

static D3DVECTOR four[4] = {{0, 0, 0}, {0, 2, 0}, {2, 2, 0}, {2, 0, 0}};
static D3DVECTOR ups[3] = {{0, 0, -1}, {0, 1, 0}, {1, 0, 0}};
/* The list is followed by this on purpose, so a read past it shows. */
static struct { D3DVECTOR n[3], behind[2]; } normals = {
    {{0, 0, -1}, {0, 1, 0}, {1, 0, 0}}, {{0.6f, 0, -0.8f}, {0, 0.6f, -0.8f}}};

static void inside1(IDirect3DRMMeshBuilder *b) {
  static D3DVECTOR v[32], n[32];
  static DWORD f[128];
  DWORD vs = 32, ns = 32, fs = 128, i;
  HRESULT hr = IDirect3DRMMeshBuilder_GetVertices(b, &vs, v, &ns, n, &fs, f);
  line(" faces=%d GetVertices=%08lx v=%lu n=%lu f=%lu", IDirect3DRMMeshBuilder_GetFaceCount(b), hr, vs, ns, fs);
  if (hr) return;
  floats(" n", (float *)n, ns, 3);
  fprintf(out, " f");
  for (i = 0; i < fs; ++i) fprintf(out, " %ld", (long)f[i]);
  fputc('\n', out);
}
static void mesh1(IDirect3DRMMeshBuilder *b) {
  IDirect3DRMMesh *m = NULL;
  HRESULT hr = IDirect3DRMMeshBuilder_CreateMesh(b, &m);
  line(" mesh=%08lx null=%d", hr, !m);
  if (!hr && m) { made(m); IDirect3DRMMesh_Release(m); }
}
/* A builder that CreateMeshBuilder of the version `root` made. */
static int root = 1;
static IDirect3DRMMeshBuilder *new1(void) {
  IDirect3DRMMeshBuilder *b = NULL;
  void *as = NULL, *made_one = NULL;
  if (root == 1) { IDirect3DRM_CreateMeshBuilder(rm1, &b); return b; }
  if (IDirect3DRM_QueryInterface(rm1, root == 2 ? &IID_IDirect3DRM2 : &IID_IDirect3DRM3, &as)) return NULL;
  if (root == 2) IDirect3DRM2_CreateMeshBuilder((IDirect3DRM2 *)as, (IDirect3DRMMeshBuilder2 **)&made_one);
  else IDirect3DRM3_CreateMeshBuilder((IDirect3DRM3 *)as, (IDirect3DRMMeshBuilder3 **)&made_one);
  IUnknown_QueryInterface(U(made_one), &IID_IDirect3DRMMeshBuilder, (void **)&b);
  IUnknown_Release(U(made_one));
  IUnknown_Release(U(as));
  return b;
}
/* AddFaces and AddVertexAndNormalIndexed by the interface `version`. */
static int version = 1;
static HRESULT add_faces(IDirect3DRMMeshBuilder *b, DWORD points, DWORD count, DWORD *data) {
  void *as = NULL;
  HRESULT hr;
  if (version == 1) return IDirect3DRMMeshBuilder_AddFaces(b, points, four, count, normals.n, data, NULL);
  hr = IDirect3DRMMeshBuilder_QueryInterface(b, version == 2 ? &IID_IDirect3DRMMeshBuilder2 : &IID_IDirect3DRMMeshBuilder3, &as);
  if (hr) return hr;
  hr = version == 2 ? IDirect3DRMMeshBuilder2_AddFaces((IDirect3DRMMeshBuilder2 *)as, points, four, count, normals.n, data, NULL)
                    : IDirect3DRMMeshBuilder3_AddFaces((IDirect3DRMMeshBuilder3 *)as, points, four, count, normals.n, data, NULL);
  IUnknown_Release(U(as));
  return hr;
}
static HRESULT add_corner(IDirect3DRMFace *f, DWORD point, DWORD normal) {
  IDirect3DRMFace2 *as = NULL;
  HRESULT hr;
  if (version == 1) return IDirect3DRMFace_AddVertexAndNormalIndexed(f, point, normal);
  hr = IDirect3DRMFace_QueryInterface(f, &IID_IDirect3DRMFace2, (void **)&as);
  if (hr) return hr;
  hr = IDirect3DRMFace2_AddVertexAndNormalIndexed(as, point, normal);
  IDirect3DRMFace2_Release(as);
  return hr;
}
static IDirect3DRMMeshBuilder *try_add(const char *tag, DWORD points, DWORD count, DWORD *data, int before, DWORD room) {
  IDirect3DRMMeshBuilder *b = new1();
  HRESULT hr = 0xdead;
  static DWORD plain[] = {3, 0, 0, 1, 1, 2, 2, 0};
  line("- %s", tag);
  if (room) line(" reserve=%08lx", IDirect3DRMMeshBuilder_ReserveSpace(b, room, room, room));
  if (before) line(" before=%08lx", IDirect3DRMMeshBuilder_AddFaces(b, 4, four, 3, ups, plain, NULL));
  TRY(" add", hr = add_faces(b, points, count, data));
  line(" AddFaces=%08lx", hr);
  TRY(" inside", inside1(b));
  TRY(" mesh", mesh1(b));
  return b;
}
static void faces_of(IDirect3DRMMeshBuilder *b) {
  IDirect3DRMFaceArray *a = NULL;
  int i, k, n = IDirect3DRMMeshBuilder_GetFaceCount(b);
  if (IDirect3DRMMeshBuilder_GetFaces(b, &a) || !a) return;
  for (i = 0; i < n && i < 4; ++i) {
    IDirect3DRMFace *f = NULL;
    D3DVECTOR v[8], m[8], u;
    DWORD c = 8;
    HRESULT hr;
    if (IDirect3DRMFaceArray_GetElement(a, i, &f) || !f) continue;
    memset(v, 0, sizeof v); memset(m, 0, sizeof m); memset(&u, 0, sizeof u);
    hr = IDirect3DRMFace_GetVertices(f, &c, v, m);
    line(" face %d=%08lx corners=%lu", i, hr, c);
    for (k = 0; !hr && k < (int)c && k < 8; ++k)
      line("  %g %g %g normal %g %g %g index %d", v[k].x, v[k].y, v[k].z, m[k].x, m[k].y, m[k].z, IDirect3DRMFace_GetVertexIndex(f, k));
    hr = IDirect3DRMFace_GetNormal(f, &u);
    line("  its normal=%08lx %g %g %g", hr, u.x, u.y, u.z);
    IDirect3DRMFace_Release(f);
  }
  IDirect3DRMFaceArray_Release(a);
}
static void normal_cases(void) {
  static DWORD last[] = {3, 0, 0, 1, 1, 2, 2, 3, 0, 3, 2, 1, 3, 2, 0};
  static DWORD next[] = {3, 0, 0, 1, 1, 2, 4, 0};
  static DWORD minus[] = {3, 0, 0, 1, 1, 2, 0xffffffff, 0};
  static DWORD good[] = {3, 0, 0, 1, 1, 2, 2, 0};
  IDirect3DRMMeshBuilder *b;
  int i;
  for (i = 0; i < 3; ++i) {
    b = try_add("the number behind the last", 4, 3, last, i == 1, i == 2 ? 3 : 0);
    TRY(" faces", faces_of(b));
    /* A normal that comes later with that number. */
    line(" AddNormal=%d", IDirect3DRMMeshBuilder_AddNormal(b, 0, 0, 1));
    TRY(" inside", inside1(b));
    TRY(" faces", faces_of(b));
    TRY(" mesh", mesh1(b));
    IDirect3DRMMeshBuilder_Release(b);
  }
  b = try_add("as it is in the game, then more faces", 4, 3, last, 0, 0);
  line(" more=%08lx", IDirect3DRMMeshBuilder_AddFaces(b, 4, four, 3, ups, good, NULL));
  TRY(" inside", inside1(b));
  TRY(" faces", faces_of(b));
  TRY(" mesh", mesh1(b));
  IDirect3DRMMeshBuilder_Release(b);
  b = try_add("two behind it", 4, 3, next, 0, 0);
  TRY(" faces", faces_of(b));
  b = try_add("-1", 4, 3, minus, 0, 0);
  TRY(" faces", faces_of(b));
  b = try_add("-1 after others", 4, 3, minus, 1, 0);
  TRY(" faces", faces_of(b));
}
static void point_cases(void) {
  static DWORD last[] = {3, 0, 0, 1, 1, 2, 2, 3, 0, 0, 4, 1, 2, 2, 0};
  static DWORD plain[] = {3, 0, 1, 2, 3, 0, 2, 4, 0};
  static DWORD both[] = {3, 0, 0, 1, 1, 2, 3, 3, 0, 0, 4, 1, 2, 2, 0};
  IDirect3DRMMeshBuilder *b = try_add("a point behind the last", 4, 3, last, 0, 0);
  TRY(" faces", faces_of(b));
  b = try_add("a point behind the last, after others", 4, 3, last, 1, 0);
  TRY(" faces", faces_of(b));
  b = try_add("a point behind the last, without normals", 4, 0, plain, 0, 0);
  TRY(" faces", faces_of(b));
  b = try_add("a normal and then a point", 4, 3, both, 0, 0);
  TRY(" faces", faces_of(b));
}
/* The same by the call for one corner, and the calls for one normal. */
static void one_by_one(void) {
  IDirect3DRMMeshBuilder *b = try_add("one by one", 4, 3, (DWORD[]){0}, 0, 0);
  IDirect3DRMFace *f = NULL;
  IDirect3DRMMeshBuilder_CreateFace(b, &f);
  line(" corners=%08lx", add_corner(f, 0, 0));
  line(" corners=%08lx", add_corner(f, 1, 3));
  line(" corners=%08lx", add_corner(f, 2, 2));
  line(" corners=%08lx", add_corner(f, 4, 2));
  TRY(" inside", inside1(b));
  TRY(" faces", faces_of(b));
  line(" SetNormal=%08lx", IDirect3DRMMeshBuilder_SetNormal(b, 3, 0, 0, 1));
  TRY(" mesh", mesh1(b));
}
static void part(int made_by, int called, int points) {
  IDirect3DRMMeshBuilder *b;
  root = made_by;
  version = called;
  line("## root %d, interface %d", root, version);
  b = new1();
  if (!b) { line(" none"); return; }
  IDirect3DRMMeshBuilder_Release(b);
  if (points) { line("# points"); TRY("points", point_cases()); return; }
  line("# normals"); TRY("normals", normal_cases());
  line("# one by one"); TRY("one by one", one_by_one());
}
/* Numbers so large that the memory isn't there. They can spoil the heap. */
static void far_away(void) {
  static DWORD normal[] = {3, 0, 0, 1, 1, 2, 1000000, 0};
  static DWORD point[] = {3, 0, 0, 1000000, 1, 2, 2, 0};
  root = version = 1;
  line("## far away");
  try_add("normal 1000000", 4, 3, normal, 0, 0);
  try_add("point 1000000", 4, 3, point, 0, 0);
}
/* The version of the DLL that the program got. */
static void which_dll(void) {
  char path[MAX_PATH] = "", *info;
  DWORD size, none;
  VS_FIXEDFILEINFO *v = NULL;
  UINT len = 0;
  GetModuleFileNameA(GetModuleHandleA("D3DRM.DLL"), path, sizeof path);
  size = GetFileVersionInfoSizeA(path, &none);
  info = malloc(size + 1);
  if (size && GetFileVersionInfoA(path, 0, size, info) && VerQueryValueA(info, "\\", (void **)&v, &len))
    line("%s %d.%d.%d.%d", path, HIWORD(v->dwFileVersionMS), LOWORD(v->dwFileVersionMS), HIWORD(v->dwFileVersionLS), LOWORD(v->dwFileVersionLS));
  free(info);
}
#ifndef OUTSIDE_PART
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  (void)a; (void)b; (void)c; (void)d;
  guard_start("C:\\OUTSIDE.TXT");
  LoadLibraryA("D3DRM.DLL");
  which_dll();
  line("create=%08lx", ((HRESULT(WINAPI *)(IDirect3DRM **))GetProcAddress(GetModuleHandleA("D3DRM.DLL"), "Direct3DRMCreate"))(&rm1));
  part(1, 1, 0);
  part(2, 2, 0);
  part(3, 3, 0);
  part(1, 3, 0);
  part(3, 1, 0);
  /* Those that Windows takes spoil its heap. */
  part(3, 3, 1);
  part(2, 2, 1);
  part(1, 1, 1);
  far_away();
  line("done");
  ExitProcess(0);
}
#endif
