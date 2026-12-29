/* Retained Mode orientations on Windows 98 SE whose direction and up
   vector are in line, or nearly, off the axes. On top of places.c. */
#define PLACES_PART
#include "places.c"

static void turn_to(const char *tag, const float *d, const float *u) {
  HRESULT hr;
  IDirect3DRMFrame3_SetOrientation(b, NULL, 0, 0, 1, 0, 1, 0);
  hr = IDirect3DRMFrame3_SetOrientation(b, NULL, d[0], d[1], d[2], u[0], u[1], u[2]);
  line("%s=%08lx", tag, hr);
  if (!hr) where(" b", b);
}
static const float ways[][3] = {{0, 1, 0}, {1, 1, 0}, {1, 0, 1}, {1, 1, 1}, {1, 2, 3}, {-2, 1, 5}, {.3f, .5f, .7f}, {.1f, .1f, .1f}, {3, 4, 0}, {5, -1, 2}};
static void in_line(void) {
  static const float times[] = {1, 2, -1, 3, .3f, -7};
  char tag[60];
  float u[3];
  int i, k, n;
  for (i = 0; i < 10; ++i)
    for (k = 0; k < 6; ++k) {
      for (n = 0; n < 3; ++n) u[n] = ways[i][n] * times[k];
      wsprintfA(tag, "in line %d, %d", i, k);
      turn_to(tag, ways[i], u);
    }
}
/* The up vector leaves the direction by less and less. */
static void nearly(void) {
  char tag[60];
  float u[3], off;
  int i, k;
  for (i = 0; i < 6; ++i)
    for (k = 0, off = .1f; k < 9; ++k, off /= 10) {
      u[0] = ways[i][0] + off; u[1] = ways[i][1]; u[2] = ways[i][2];
      wsprintfA(tag, "nearly %d, 1e-%d", i, k + 1);
      turn_to(tag, ways[i], u);
    }
}
/* A target on an axis of a frame's space, or beside it by less and less.
   The frame that looks has another turn before each. */
static void look_from(const char *what, IDirect3DRMFrame3 *from, const float *at, int before) {
  static const float was[][6] = {{0, 0, 1, 0, 1, 0}, {1, 2, 3, -2, 1, 1}};
  D3DVECTOR d, u;
  char tag[90];
  int k;
  for (k = 0; k < 3; ++k) {
    HRESULT hr;
    const float *w = was[before];
    IDirect3DRMFrame3_SetPosition(b, from, 0, 0, 0);
    IDirect3DRMFrame3_SetPosition(c, from, at[0], at[1], at[2]);
    IDirect3DRMFrame3_SetOrientation(b, NULL, w[0], w[1], w[2], w[3], w[4], w[5]);
    hr = IDirect3DRMFrame3_LookAt(b, c, from, k);
    memset(&d, 0, sizeof d); memset(&u, 0, sizeof u);
    IDirect3DRMFrame3_GetOrientation(b, from, &d, &u);
    wsprintfA(tag, "look %s, before %d, constraint %d", what, before, k);
    three(tag, hr, &d, &u);
  }
}
static void looks_along(void) {
  static const char *const from[] = {"from the scene", "turned", "turned more"};
  char what[60];
  float at[3], off;
  int i, k, n, side;
  for (n = 0; n < 3; ++n) {
    tree();
    if (n) IDirect3DRMFrame3_AddRotation(a, D3DRMCOMBINE_REPLACE, 1, 2, 3, n * .7f);
    for (i = 0; i < 6; ++i) {
      for (k = 0, off = 1; k < 9; ++k, off /= 10) {
        if (n == 2 && k) break;
        for (side = 0; side < 2; ++side) {
          at[0] = at[1] = at[2] = 0;
          at[i % 3] = i < 3 ? 5.f : -5.f;
          if (k) at[(i + 1 + side) % 3] = off;
          else if (side) break;
          wsprintfA(what, "%s at %d, side %d, 1e-%d", from[n], i, side, k);
          look_from(what, n ? a : NULL, at, 0);
          if (!k || k == 1) look_from(what, n ? a : NULL, at, 1);
        }
      }
    }
  }
}
/* Where the look changes to another up vector, near and far away. */
static void looks_change(void) {
  static const float away[] = {5, 500, .05f};
  static const int axis[] = {1, 2, 2}, beside[] = {2, 0, 1};
  float at[3], part;
  char what[60];
  int i, k, n;
  for (n = 0; n < 3; ++n)
    for (k = 0; k < 3; ++k)
      for (i = 0, part = .002f; i < 24; ++i, part *= .9f) {
        at[0] = at[1] = at[2] = 0;
        at[axis[k]] = away[n];
        at[beside[k]] = away[n] * part;
        wsprintfA(what, "change %d, axis %d, part %08lx", n, k, bits(part));
        look_from(what, NULL, at, 0);
      }
}
int WINAPI WinMain(HINSTANCE x, HINSTANCE y, LPSTR z, int w) {
  HRESULT hr;
  (void)x; (void)y; (void)z; (void)w;
  guard_start("C:\\SLANTS.TXT");
  if (roots()) return 1;
  hr = screen();
  line("screen=%08lx", hr);
  if (!hr) {
    setup();
    tree();
    TRY("in line", in_line());
    TRY("nearly", nearly());
    TRY("looks", looks_along());
    TRY("change", looks_change());
  }
  line("done");
  ExitProcess(0);
}
