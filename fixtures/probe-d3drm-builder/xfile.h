/* Small .x files that are ours, as text and turned into the binary form
   that games ship. */
#define HEAD "Header { 1; 0; 0; }\n"
/* A square of one face with its normals, a texture and a material. */
#define SQUARE \
  "Mesh { 4; -1.0;1.0;0.0;, 1.0;1.0;0.0;, 1.0;-1.0;0.0;, -1.0;-1.0;0.0;;\n" \
  "1; 4;0,1,2,3;;\n" \
  "MeshMaterialList { 1; 1; 0;;\n" \
  "Material { 1.0;0.5;0.25;1.0;; 5.0; 0.0;0.5;1.0;; 0.0;0.0;0.0;; TextureFilename { \"one.bmp\"; } } }\n" \
  "MeshNormals { 1; 0.0;0.0;-1.0;; 1; 4;0,0,0,0;; }\n" \
  "MeshTextureCoords { 4; 0.0;0.0;, 1.0;0.0;, 1.0;1.0;, 0.0;1.0;; } }\n"
/* Two triangles that fold at right angles along the edge 0-1. */
#define FOLD \
  "Mesh { 4; 0.0;0.0;0.0;, 0.0;2.0;0.0;, 2.0;0.0;0.0;, 0.0;0.0;4.0;;\n" \
  "2; 3;0,1,2;, 3;1,0,3;;\n"
#define PLAIN(r, g, b) \
  "Material { " r ";" g ";" b ";1.0;; 0.0; 0.0;0.0;0.0;; 0.0;0.0;0.0;; }\n"

typedef struct { const char *name; const char *text; } Case;
static const Case cases[] = {
  {"square", HEAD SQUARE},
  {"fold, no normals", HEAD FOLD "}\n"},
  {"fold, points doubled",
   HEAD "Mesh { 6; 0.0;0.0;0.0;, 0.0;2.0;0.0;, 2.0;0.0;0.0;, 0.0;2.0;0.0;, 0.0;0.0;0.0;, 0.0;0.0;4.0;;\n"
   "2; 3;0,1,2;, 3;3,4,5;; }\n"},
  {"fold, two materials",
   HEAD FOLD "MeshMaterialList { 2; 2; 1,0;;\n"
   "Material { 1.0;0.0;0.0;0.5;; 0.0; 0.0;0.0;0.0;; 0.25;0.0;0.0;; }\n"
   "Material { 0.0;1.0;0.0;1.0;; 20.0; 1.0;1.0;1.0;; 0.0;0.0;0.0;; TextureFilename { \"two.bmp\"; } } } }\n"},
  {"fold, one index for two faces",
   HEAD FOLD "MeshMaterialList { 2; 1; 1;;\n" PLAIN("1.0", "0.0", "0.0") PLAIN("0.0", "1.0", "0.0") "} }\n"},
  {"fold, two equal materials",
   HEAD FOLD "MeshMaterialList { 2; 2; 0,1;;\n"
   "Material { 0.0;1.0;0.0;1.0;; 7.0; 0.0;0.0;0.0;; 0.0;0.0;0.0;; TextureFilename { \"two.bmp\"; } }\n"
   "Material { 0.0;1.0;0.0;1.0;; 7.0; 0.0;0.0;0.0;; 0.0;0.0;0.0;; TextureFilename { \"two.bmp\"; } } } }\n"},
  {"fold, own normals",
   HEAD FOLD "MeshNormals { 3; 0.0;0.0;-1.0;, 3.0;0.0;0.0;, 0.6;0.0;-0.8;;\n"
   "2; 3;2,0,0;, 3;1,2,1;; } }\n"},
  {"four and three corners, points left over",
   HEAD "Mesh { 7; 0.0;0.0;0.0;, 0.0;1.0;0.0;, 1.0;1.0;0.0;, 1.0;0.0;0.0;, 2.0;0.5;0.0;, 9.0;9.0;9.0;, 3.0;3.0;0.0;;\n"
   "2; 4;0,1,2,3;, 3;3,2,4;; }\n"},
  {"five corners and a flat face",
   HEAD "Mesh { 5; 0.0;0.0;0.0;, 0.0;1.0;0.0;, 1.0;2.0;0.0;, 2.0;1.0;0.0;, 2.0;0.0;0.0;;\n"
   "2; 5;0,1,2,3,4;, 3;0,0,1;; }\n"},
  {"three faces, materials 0 1 0",
   HEAD "Mesh { 5; 0.0;0.0;0.0;, 0.0;1.0;0.0;, 1.0;0.0;0.0;, 1.0;1.0;0.0;, 2.0;0.0;0.0;;\n"
   "3; 3;0,1,2;, 3;2,1,3;, 3;2,3,4;;\n"
   "MeshMaterialList { 2; 3; 0,1,0;;\n" PLAIN("1.0", "0.0", "0.0") PLAIN("0.0", "0.0", "1.0") "} }\n"},
  {"two meshes", HEAD SQUARE FOLD "}\n"},
  {"a frame with a matrix",
   HEAD "Frame Outer { FrameTransformMatrix { 1.0,0.0,0.0,0.0, 0.0,1.0,0.0,0.0, 0.0,0.0,1.0,0.0, 5.0,6.0,7.0,1.0;; }\n"
   "Mesh Inner { 3; 0.0;0.0;0.0;, 0.0;1.0;0.0;, 1.0;0.0;0.0;; 1; 3;0,1,2;; } }\n"},
  {"vertex colors",
   HEAD "Mesh { 3; 0.0;0.0;0.0;, 0.0;1.0;0.0;, 1.0;0.0;0.0;; 1; 3;0,1,2;;\n"
   "MeshVertexColors { 2; 0; 1.0;0.0;0.0;1.0;;, 2; 0.0;0.0;1.0;0.5;;; } }\n"},
  {"header alone", HEAD},
  {"a corner that isn't there",
   HEAD "Mesh { 3; 0.0;0.0;0.0;, 0.0;1.0;0.0;, 1.0;0.0;0.0;; 1; 3;0,1,7;; }\n"},
  {"a material that isn't there",
   HEAD FOLD "MeshMaterialList { 1; 2; 0,5;;\n" PLAIN("1.0", "0.0", "0.0") "} }\n"},
};
#define CASES (int)(sizeof cases / sizeof *cases)

static DWORD as_text(const char *s, BYTE *to) {
  strcpy((char *)to, "xof 0302txt 0032\n");
  strcat((char *)to, s);
  return strlen((char *)to);
}
/* The text's tokens in the binary form: numbers in lists, and the
   separators between them left out. */
static DWORD as_binary(const char *s, BYTE *to) {
  BYTE *p = to, *list = NULL;
  int kind = 0;
  memcpy(p, "xof 0303bin 0032", 16);
  p += 16;
  while (*s) {
    char w[64];
    int n = 0, k, quoted = *s == '"';
    if (strchr(" \n;,", *s)) { ++s; continue; }
    if (quoted) {
      for (++s; *s != '"';) w[n++] = *s++;
      ++s;
    } else if (*s == '{' || *s == '}') {
      w[n++] = *s++;
    } else {
      while (!strchr(" \n;,{}", *s)) w[n++] = *s++;
    }
    w[n] = 0;
    if (!quoted && (w[0] == '-' || (w[0] >= '0' && w[0] <= '9'))) {
      k = strchr(w, '.') ? 7 : 6;
      if (k != kind) {
        *(WORD *)p = k; p += 2;
        list = p; *(DWORD *)p = 0; p += 4;
        kind = k;
      }
      if (k == 7) *(float *)p = (float)atof(w); else *(DWORD *)p = atoi(w);
      p += 4;
      ++*(DWORD *)list;
      continue;
    }
    kind = 0;
    if (!quoted && (w[0] == '{' || w[0] == '}')) {
      *(WORD *)p = w[0] == '{' ? 10 : 11; p += 2;
      continue;
    }
    *(WORD *)p = quoted ? 2 : 1; p += 2;
    *(DWORD *)p = n; p += 4;
    memcpy(p, w, n); p += n;
    if (quoted) { *(WORD *)p = 20; p += 2; }
  }
  return p - to;
}
