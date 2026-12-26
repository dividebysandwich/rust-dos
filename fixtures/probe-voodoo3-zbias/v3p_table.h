/* Made by cases_p.py. Don't edit it. */
static const char *const projection_names[] = {"P1", "P2", "P3", "P4"};
/* _33 and _43 */
static const DWORD projections[][2] = {{0x3F814AFDu, 0xBF814AFDu}, {0x3F800400u, 0xBF800400u}, {0x3F8041ABu, 0xC00041ABu}, {0x3F83F571u, 0xC045F02Au}};
/* z and rhw of each vertex: X, Y, R, fitP2, fitP3, fitP4 */
static const DWORD vertices[][3][2] = {
    {{0x3F41F07Cu, 0x3E800000u}, {0x3F4EDE62u, 0x3E4CCCCDu}, {0x3F577CFCu, 0x3E2AAAABu}},
    {{0x3F61F07Cu, 0x3E800000u}, {0x3F6EDE62u, 0x3E4CCCCDu}, {0x3F777CFCu, 0x3E2AAAABu}},
    {{0x3F41F07Cu, 0x3E400000u}, {0x3F4EDE62u, 0x3E19999Au}, {0x3F577CFCu, 0x3E000000u}},
    {{0x3F400600u, 0x3E800000u}, {0x3F4CD333u, 0x3E4CCCCDu}, {0x3F555C00u, 0x3E2AAAABu}},
    {{0x3F0041ABu, 0x3E800000u}, {0x3F19E867u, 0x3E4CCCCDu}, {0x3F2B0239u, 0x3E2AAAABu}},
    {{0x3E83F571u, 0x3E800000u}, {0x3ED3224Fu, 0x3E4CCCCDu}, {0x3F03F571u, 0x3E2AAAABu}},
};
/* The projection set before each block's BeginScene, -1: none. */
static const int begin[] = {-1, 0, 1, 2, 3, 1, 2, 0, 0};
enum { NEAR_W = -1, FAR_W = -2, XYZ = -3 };
/* block, name, vertices, two projections set first (-1: none), fog (0 off,
 * 1 vertex, 2 table), by W */
static const struct {
    int block;
    const char *name;
    int vertices, set[2], fog, by_w;
} cases[] = {
    {0, "X", 0, {-1, -1}, 0, 1},
    {0, "Y", 1, {-1, -1}, 0, 1},
    {0, "R", 2, {-1, -1}, 0, 1},
    {1, "near", NEAR_W, {-1, -1}, 0, 1},
    {1, "far", FAR_W, {-1, -1}, 0, 1},
    {1, "X", 0, {-1, -1}, 0, 1},
    {1, "Y", 1, {-1, -1}, 0, 1},
    {1, "R", 2, {-1, -1}, 0, 1},
    {2, "X", 0, {-1, -1}, 0, 1},
    {2, "Y", 1, {-1, -1}, 0, 1},
    {2, "R", 2, {-1, -1}, 0, 1},
    {2, "fit", 3, {-1, -1}, 0, 1},
    {3, "X", 0, {-1, -1}, 0, 1},
    {3, "Y", 1, {-1, -1}, 0, 1},
    {3, "R", 2, {-1, -1}, 0, 1},
    {3, "fit", 4, {-1, -1}, 0, 1},
    {4, "X", 0, {-1, -1}, 0, 1},
    {4, "Y", 1, {-1, -1}, 0, 1},
    {4, "R", 2, {-1, -1}, 0, 1},
    {4, "fit", 5, {-1, -1}, 0, 1},
    {5, "change1", 0, {2, -1}, 0, 1},
    {5, "change2", 0, {3, -1}, 0, 1},
    {5, "change3", 0, {2, -1}, 0, 1},
    {5, "change4", 0, {3, 2}, 0, 1},
    {6, "xyzP3", XYZ, {-1, -1}, 0, 1},
    {6, "xyzP4", XYZ, {3, -1}, 0, 1},
    {7, "fog-off-W", 0, {-1, -1}, 0, 1},
    {7, "fog-vertex-W", 0, {-1, -1}, 1, 1},
    {7, "fog-table-W", 0, {-1, -1}, 2, 1},
    {7, "fog-off-Z", 0, {-1, -1}, 0, 0},
    {7, "fog-vertex-Z", 0, {-1, -1}, 1, 0},
    {7, "fog-table-Z", 0, {-1, -1}, 2, 0},
    {8, "X", 0, {-1, -1}, 0, 1},
};
