#define COBJMACROS
#include <windows.h>

static HANDLE output;
static const GUID rm2 = {0x4516ecc8, 0x8f20, 0x11d0,
                         {0x9b, 0x6d, 0, 0, 0xc0, 0x78, 0x1b, 0xc3}};
static const GUID rm3 = {0x4516ec83, 0x8f20, 0x11d0,
                         {0x9b, 0x6d, 0, 0, 0xc0, 0x78, 0x1b, 0xc3}};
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
typedef struct {
  int w,h,ax,ay,bits,rgb,stride;
  void *data,*second;
  DWORD red,green,blue,alpha;
  int entries;
  void *palette;
} Image;
static DWORD pixels[4]={0xff0000,0x00ff00,0x0000ff,0xffffff};
static Image img={2,2,1,1,32,1,8,pixels,NULL,0xff0000,0xff00,0xff,0,0,NULL};
typedef HRESULT (WINAPI *Make)(Object *,Image *,Object **);
typedef HRESULT (WINAPI *Set)(Object *,DWORD);
typedef DWORD (WINAPI *Read)(Object *);
#define SLOT(o,n) (((void **)(o)->v)[n])

static Object *texture(Object *root) {
  Object *result=NULL;
  HRESULT hr=((Make)SLOT(root,10))(root,&img,&result);
  if (hr || !result) {
    line("create=%08x present=%d",hr,!!result);
    ExitProcess(3);
  }
  return result;
}
static void show(char *label,Object *texture) {
  line("%s shades=%u colors=%u",label,((Read)SLOT(texture,25))(texture),
       ((Read)SLOT(texture,26))(texture));
}
static void sample(char *label,Object *root) {
  Object *t=texture(root);
  show(label,t);
  t->v->drop(t);
}
static void change(Object *o,int slot,DWORD value) {
  HRESULT hr=((Set)SLOT(o,slot))(o,value);
  line("set=%d value=%u hr=%08x",slot,value,hr);
}
void start(void) {
  Create create=(Create)GetProcAddress(LoadLibraryA("d3drm"),"Direct3DRMCreate");
  Object *r[3]={NULL},*other=NULL,*old,*later;
  int i,j;
  output=CreateFileA("C:\\SHADES.TXT",GENERIC_WRITE,0,NULL,CREATE_ALWAYS,0,NULL);
  if (!create || create(r) || create(&other) ||
      r[0]->v->query(r[0],&rm2,r+1) || r[0]->v->query(r[0],&rm3,r+2)) ExitProcess(2);
  for (i=0;i<3;++i) {
    line("root=%d",i+1);
    old=texture(r[i]);
    show("before",old);
    change(r[i],29,32U<<i);
    sample("other-shades",other);
    for (j=0;j<3;++j) sample("shades",r[j]);
    show("old",old);
    change(r[i],28,16U<<i);
    for (j=0;j<3;++j) sample("both",r[j]);
    show("old",old);
    sample("other",other);
    later=texture(r[i]);
    change(later,15,12);
    change(later,16,6);
    show("instance",later);
    sample("fresh",r[i]);
    later->v->drop(later);
    old->v->drop(old);
  }
  for (i=2;i>=0;--i) r[i]->v->drop(r[i]);
  sample("after",other);
  other->v->drop(other);
  if (!create(r)) {
    static const DWORD values[]={0,1,2,7,31,32,33,255,256,257,512};
    sample("new",r[0]);
    for (j=0;j<11;++j) {
      change(r[0],28,values[j]);
      sample("colors",r[0]);
      change(r[0],29,values[j]);
      sample("shades",r[0]);
    }
    r[0]->v->drop(r[0]);
  }
  line("done");
  CloseHandle(output);
  ExitProcess(0);
}
