/* Which render states that a user visual's function leaves count for the
   mesh after it, and for the next Render, and what Clear clears, on
   Windows 98 SE. On top of user.c. */
#define PARTS
#include "user.c"

static D3DRENDERSTATETYPE left_state;
static DWORD left_value;

static void few(const char *tag) {
  static const int s[] = {1, 4, 7, 8, 9, 14, 17, 18, 19, 20, 21, 22, 23, 27, 28, 29, 41};
  int i;
  fprintf(out, "    %s", tag);
  for (i = 0; i < (int)(sizeof s / sizeof *s); ++i) {
    DWORD v = 0xdeadbeef;
    IDirect3DDevice2_GetRenderState(dev, s[i], &v);
    /* A texture's handle is an address. */
    fprintf(out, " %d=%lx", s[i], s[i] == 1 ? v != 0 : v);
  }
  fputc('\n', out);
  out_flush();
}
static int CDECL seen(IDirect3DRMUserVisual *v, void *arg, D3DRMUSERVISUALREASON why, IDirect3DRMDevice *d, IDirect3DRMViewport *p) {
  if (why == D3DRMUSERVISUAL_CANSEE) return 1;
  switch ((int)arg) {
  case 1: few("first  "); break;
  case 2: if (left_state) IDirect3DDevice2_SetRenderState(dev, left_state, left_value); break;
  case 3: few("after  "); break;
  case 4: few("mesh   "); break;
  }
  return 0;
}
static IDirect3DRMUserVisual *watcher(int id) {
  IDirect3DRMUserVisual *v = NULL;
  IDirect3DRM_CreateUserVisual(first, seen, (void *)id, &v);
  return v;
}
/* A mesh on the left, the function that leaves a state, and a mesh on the
   right, with functions between them that log the states. */
static void leave_each(void) {
  static const DWORD s[][2] = {
    {D3DRENDERSTATE_ZENABLE, 0}, {D3DRENDERSTATE_ZWRITEENABLE, 0}, {D3DRENDERSTATE_ZFUNC, 1},
    {D3DRENDERSTATE_CULLMODE, 2}, {D3DRENDERSTATE_CULLMODE, 1}, {D3DRENDERSTATE_FILLMODE, 2},
    {D3DRENDERSTATE_SHADEMODE, 1}, {D3DRENDERSTATE_ALPHABLENDENABLE, 1}, {D3DRENDERSTATE_SRCBLEND, 1},
    {D3DRENDERSTATE_DESTBLEND, 2}, {D3DRENDERSTATE_TEXTUREMAPBLEND, 1}, {D3DRENDERSTATE_FOGENABLE, 1},
    {D3DRENDERSTATE_SPECULARENABLE, 1}, {D3DRENDERSTATE_COLORKEYENABLE, 1},
    {D3DRENDERSTATE_TEXTUREMAG, 1}, {D3DRENDERSTATE_TEXTUREMIN, 1},
    {D3DRENDERSTATE_TEXTUREPERSPECTIVE, 1}};
  IDirect3DRMMesh *n = square(1.4f, 10, 0), *m = square(1.4f, 10, 0);
  IDirect3DRMLight *l = light(D3DRMLIGHT_AMBIENT, 1, 1, 1, scene);
  IDirect3DRMFrame2 *f = child(scene), *g = child(scene);
  int i;
  place(f, -1.5f, 0, 0, 1, 0); place(g, 1.5f, 0, 0, 1, 0);
  IDirect3DRMMesh_SetGroupColorRGB(n, 0, 1, 1, 0);
  IDirect3DRMMesh_SetGroupColorRGB(m, 0, 0, 0, 1);
  ADD(f, watcher(1)); ADD(f, n); ADD(f, watcher(2)); ADD(f, watcher(3));
  ADD(g, m); ADD(g, watcher(4));
  frame("nothing left");
  for (i = 0; i < (int)(sizeof s / sizeof *s); ++i) {
    DWORD was = 0;
    IDirect3DDevice2_GetRenderState(dev, s[i][0], &was);
    line("state %lu, %lx left for %lx", s[i][0], s[i][1], was);
    left_state = s[i][0]; left_value = s[i][1];
    frame("  this Render");
    left_state = 0;
    frame("  the next one");
    few("outside");
    IDirect3DDevice2_SetRenderState(dev, s[i][0], was);
    frame("  set back");
  }
  DEL(f, n); DEL(g, m);
  IDirect3DRMFrame2_DeleteLight(scene, l);
}
/* What Clear clears of a painted target. */
static void cleared(void) {
  IDirect3DRMMesh *m = square(1, 10, 0);
  IDirect3DRMUserVisual *v = user(0x101);
  paint(0x1234); frame("painted, nothing shown");
  paint(0x1234); frame("painted again");
  put(m);
  paint(0x1234); frame("with a mesh");
  paint(0x1234); frame("with a mesh again");
  take(m);
  paint(0x1234); frame("the mesh is gone");
  paint(0x1234); frame("and once more");
  IDirect3DRMViewport_ForceUpdate(view, 0, 0, 640, 480);
  paint(0x1234); frame("after ForceUpdate");
  ADD(body, v);
  frame("a user visual draws");
  DEL(body, v);
  frame("it is gone");
}
int WINAPI WinMain(HINSTANCE a, HINSTANCE b, LPSTR c, int d) {
  HRESULT (WINAPI *make)(IDirect3DRM **);
  HRESULT hr;
  guard_start("C:\\STATES.TXT");
  make = (void *)GetProcAddress(LoadLibraryA("d3drm"), "Direct3DRMCreate");
  if (!make || make(&first)) return 1;
  IDirect3DRM_QueryInterface(first, &IID_IDirect3DRM2, (void **)&rm);
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    TRY("setup", setup());
    TRY("clears", cleared());
    TRY("states", leave_each());
  }
  line("done");
  ExitProcess(0);
}
