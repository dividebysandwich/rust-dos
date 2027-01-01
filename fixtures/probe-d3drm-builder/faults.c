/* More of AddFaces, SetNormal and the names of a Retained Mode mesh builder
   on Windows 98 SE: negative numbers, the array of a call that fails, what
   other calls do with a normal that isn't there, a null count. On top of
   outside.c. Each part is one start of the program, by its number on the
   command line, since some spoil the heap. */
#define OUTSIDE_PART
#include "outside.c"

static DWORD minus_point[] = {3, 0, 0, 1, 1, (DWORD)-1, 0, 0}, missing[] = {3, 0, 0, 1, 1, 2, 3, 0},
             past_point[] = {3, 0, 0, 1, 1, 4, 0, 0}, good[] = {3, 0, 0, 1, 1, 2, 2, 0};

static void negative(void) {
  for (root = 1; root <= 3; ++root) {
    IDirect3DRMMeshBuilder *b = new1();
    IDirect3DRMFace *f = NULL;
    line("- root %d", root);
    LOG(" plain=%08lx", add_faces(b, 4, 3, good));
    IDirect3DRMMeshBuilder_CreateFace(b, &f);
    TRY(" corner", LOG(" point -1=%08lx", add_corner(f, (DWORD)-1, 0)));
    TRY(" corner", LOG(" normal -1=%08lx", add_corner(f, 0, (DWORD)-1)));
    TRY(" corner", LOG(" both there=%08lx count=%d", add_corner(f, 0, 0), IDirect3DRMFace_GetVertexCount(f)));
  }
  /* Last, as it can spoil the heap. */
  root = 3;
  { IDirect3DRMMeshBuilder *b = new1(); TRY(" faces", LOG("root 3 point -1=%08lx faces=%d", add_faces(b, 4, 3, minus_point), IDirect3DRMMeshBuilder_GetFaceCount(b))); }
}
static void array_of_a_failure(void) {
  for (root = 1; root <= 3; root += 2) {
    IDirect3DRMMeshBuilder *b = new1();
    IDirect3DRMFaceArray *a = (void *)0x55;
    DWORD bad[] = {9, 0, 0};
    line("- root %d", root);
    if (root == 3) {
      LOG(" a missing normal=%08lx", IDirect3DRMMeshBuilder_AddFaces(b, 4, four, 3, normals.n, missing, &a));
      line("  null=%d kept=%d", !a, a == (void *)0x55);
      a = (void *)0x55;
      LOG(" a missing point=%08lx", IDirect3DRMMeshBuilder_AddFaces(b, 4, four, 3, normals.n, past_point, &a));
      line("  null=%d kept=%d", !a, a == (void *)0x55);
    }
    a = (void *)0x55;
    TRY(" no data", LOG(" no data=%08lx", IDirect3DRMMeshBuilder_AddFaces(b, 4, four, 3, normals.n, NULL, &a)));
    line("  null=%d kept=%d", !a, a == (void *)0x55);
    (void)bad;
  }
}
/* What later calls do with the missing normal, one that is there later. */
static void others(void) {
  IDirect3DRMMeshBuilder *b, *c;
  root = 1;
  b = new1();
  LOG("a missing normal=%08lx", add_faces(b, 4, 3, missing));
  LOG("GenerateNormals=%08lx", IDirect3DRMMeshBuilder_GenerateNormals(b));
  TRY("inside", inside1(b));
  b = new1(); c = new1();
  LOG("a missing normal=%08lx", add_faces(b, 4, 3, missing));
  LOG("plain=%08lx", add_faces(c, 4, 3, good));
  LOG("AddMeshBuilder=%08lx", IDirect3DRMMeshBuilder_AddMeshBuilder(c, b));
  TRY("inside", inside1(c));
  b = new1();
  LOG("a missing normal=%08lx", add_faces(b, 4, 3, missing));
  LOG("AddMeshBuilder of the plain one to it=%08lx", IDirect3DRMMeshBuilder_AddMeshBuilder(b, c));
  TRY("inside", inside1(b));
}
/* Each way round, with nothing else before it. */
static void add_one(int way) {
  IDirect3DRMMeshBuilder *b, *c;
  root = 1;
  b = new1(); c = new1();
  LOG("a missing normal=%08lx", add_faces(b, 4, 3, missing));
  LOG("plain=%08lx", add_faces(c, 4, 3, good));
  LOG("AddMeshBuilder=%08lx", IDirect3DRMMeshBuilder_AddMeshBuilder(way ? b : c, way ? c : b));
  line("faces=%d", IDirect3DRMMeshBuilder_GetFaceCount(way ? b : c));
  TRY("inside", inside1(way ? b : c));
}
static void added(void) { add_one(0); }
static void added_to(void) { add_one(1); }
static void counts(void) {
  IDirect3DRMMeshBuilder *b;
  DWORD v = 0, n = 0, f = 0;
  root = 1;
  b = new1();
  add_faces(b, 4, 3, good);
  TRY("no points", LOG("without the points' count=%08lx", IDirect3DRMMeshBuilder_GetVertices(b, NULL, NULL, &n, NULL, &f, NULL)));
  line(" %lu %lu", n, f);
  TRY("no normals", LOG("without the normals' count=%08lx", IDirect3DRMMeshBuilder_GetVertices(b, &v, NULL, NULL, NULL, &f, NULL)));
  line(" %lu %lu", v, f);
  TRY("no data", LOG("without the data's count=%08lx", IDirect3DRMMeshBuilder_GetVertices(b, &v, NULL, &n, NULL, NULL, NULL)));
  line(" %lu %lu", v, n);
  {
    IDirect3DRMMeshBuilder3 *b3 = NULL;
    IDirect3DRMMeshBuilder_QueryInterface(b, &IID_IDirect3DRMMeshBuilder3, (void **)&b3);
    v = n = f = 0;
    TRY("no points", LOG("GetGeometry without the points' count=%08lx", IDirect3DRMMeshBuilder3_GetGeometry(b3, NULL, NULL, &n, NULL, &f, NULL)));
    line(" %lu %lu", n, f);
    TRY("nothing", LOG("GetGeometry without any=%08lx", IDirect3DRMMeshBuilder3_GetGeometry(b3, NULL, NULL, NULL, NULL, NULL, NULL)));
  }
}
static void name_of(const char *tag, void *p, DWORD size) {
  char room[40] = "####";
  DWORD n = size;
  HRESULT hr = 0xdead;
  TRY(tag, hr = IDirect3DRMObject_GetName((IDirect3DRMObject *)p, &n, room));
  room[20] = 0;
  line("%s GetName(%lu)=%08lx %lu \"%s\"", tag, size, hr, n, room);
}
static void names_too(void) {
  IDirect3DRMMeshBuilder *b;
  IDirect3DRMMeshBuilder3 *b3 = NULL;
  root = 1;
  b = new1();
  name_of("unnamed", b, 0);
  name_of("unnamed", b, 40);
  IDirect3DRMMeshBuilder_SetName(b, "Name");
  add_faces(b, 4, 3, good);
  IDirect3DRMMeshBuilder_QueryInterface(b, &IID_IDirect3DRMMeshBuilder3, (void **)&b3);
  LOG("Empty=%08lx", IDirect3DRMMeshBuilder3_Empty(b3, 0));
  name_of("after Empty", b, 40);
}
/* The first root's points past the end, with nothing before it. */
static void points(void) {
  IDirect3DRMMeshBuilder *b;
  root = 1;
  b = new1();
  TRY("AddFaces", LOG("a missing point=%08lx", add_faces(b, 4, 3, past_point)));
  line("faces=%d", IDirect3DRMMeshBuilder_GetFaceCount(b));
  TRY("inside", inside1(b));
  TRY("mesh", mesh1(b));
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT (WINAPI *make)(IDirect3DRM **);
  static const char *const part[] = {"negative", "array", "others", "counts", "names", "points", "added", "added to"};
  static void (*const run[])(void) = {negative, array_of_a_failure, others, counts, names_too, points, added, added_to};
  int i;
  if (!*c) {
    /* One program for each part, and their logs together. */
    FILE *all = fopen("C:\\FAULTS.TXT", "w");
    for (i = 0; i < 8; ++i) {
      char line_of[300], name[32];
      STARTUPINFOA s = {sizeof s};
      PROCESS_INFORMATION p;
      FILE *one;
      GetModuleFileNameA(NULL, line_of, 200);
      wsprintfA(line_of + strlen(line_of), " %d", i);
      fprintf(all, "# %s\n", part[i]);
      if (CreateProcessA(NULL, line_of, NULL, NULL, FALSE, 0, NULL, NULL, &s, &p)) {
        if (WaitForSingleObject(p.hProcess, 20000)) { fprintf(all, "doesn't end\n"); TerminateProcess(p.hProcess, 1); }
      }
      wsprintfA(name, "C:\\FAULT%d.TXT", i);
      one = fopen(name, "r");
      while (one && fgets(line_of, sizeof line_of, one)) fputs(line_of, all);
      if (one) fclose(one);
    }
    fprintf(all, "done\n");
    fclose(all);
    ExitProcess(0);
  }
  i = *c - '0';
  {
    static char name[32];
    wsprintfA(name, "C:\\FAULT%d.TXT", i);
    guard_start(name);
  }
  make = (void *)GetProcAddress(LoadLibraryA("d3drm"), "Direct3DRMCreate");
  if (!make || make(&rm1)) return 1;
  TRY(part[i], run[i]());
  line("end");
  ExitProcess(0);
}
