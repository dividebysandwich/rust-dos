int _fltused;
typedef float Matrix[16];
typedef HRESULT (WINAPI *AddMatrix)(Object *,DWORD,Matrix);
typedef HRESULT (WINAPI *GetMatrix)(Object *,Matrix);
typedef HRESULT (WINAPI *Relative)(Object *,Object *,Matrix);

static void readback(char *tag,Object *frame,int version,Object *reference) {
  union { Matrix m; DWORD bits[16]; } result;
  HRESULT hr;
  int i;
#if defined(FRAME_DETACH) || defined(FRAME_EDGES)
  for (i=0;i<16;i++) result.bits[i]=0x3f800000;
#else
  for (i=0;i<16;i++) result.bits[i]=0;
#endif
  if (version==3)
    hr=((Relative)((void **)frame->v)[29])(frame,reference,result.m);
  else
    hr=((GetMatrix)((void **)frame->v)[29])(frame,result.m);
  line("%s v=%d hr=%08x",tag,version,hr);
#if !defined(FRAME_DETACH) && !defined(FRAME_EDGES)
  if (hr) return;
#endif
  for (i=0;i<16;i+=4)
    line("%08x %08x %08x %08x",result.bits[i],result.bits[i+1],
         result.bits[i+2],result.bits[i+3]);
}

static void apply(Object *frame,DWORD mode,Matrix m) {
  HRESULT hr=((AddMatrix)((void **)frame->v)[14])(frame,mode,m);
  line("add=%u hr=%08x",mode,hr);
}

#if defined(FRAME_EDGES)
static void both(char *tag,Object *frame) {
  Object *local=view(frame,0),*second=view(frame,1),*world=view(frame,2);
  line("%s",tag);
  readback("local",local,1,NULL);
  readback("second",second,2,NULL);
  readback("world",world,3,NULL);
  local->v->drop(local);
  second->v->drop(second);
  world->v->drop(world);
}
static void relative(char *tag,Object *frame,Object *reference) {
  Object *a=view(frame,2),*b=view(reference,2);
  readback(tag,a,3,b);
  a->v->drop(a);
  b->v->drop(b);
}
static LONG WINAPI fault(EXCEPTION_POINTERS *e) {
  line("fault=%08x",e->ExceptionRecord->ExceptionCode);
  line("done");
  ExitProcess(9);
  return 0;
}
#ifdef FRAME_OUTLIVED
static void more(Object *from) {
  static const DWORD ends[]={0x3f7fffff,0x3f800001,0x3f7ffffe,0x3f800002};
  static const DWORD edges[]={1,0x80000000,0x33d6bf95,0x3f800000};
  static Matrix odd;
  Frame make=(Frame)((void **)from->v)[4];
  Matrix move={1,0,0,0, 0,1,0,0, 0,0,1,0, 3,-4,5,1};
  Matrix scale={2,0,0,0, 0,3,0,0, 0,0,4,0, 0,0,0,1};
  Matrix turn={0,1,0,0, -1,0,0,0, 0,0,1,0, 1,2,-3,1};
  Object *a=NULL,*b=NULL,*c=NULL,*d=NULL,*e=NULL,*v;
  int i,k;
  if (make(from,NULL,&a) || !a || make(from,a,&b) || !b ||
      make(from,NULL,&c) || !c || make(from,c,&d) || !d ||
      make(from,NULL,&e) || !e) ExitProcess(15);
  apply(a,0,move);
  apply(a,1,scale);
  apply(b,0,turn);
  line("drop parent=%u",a->v->drop(a));
  both("outlived",b);
  apply(c,0,scale);
  apply(d,0,move);
  relative("against-outlived",d,b);
  relative("outlived-against",b,d);
  apply(b,3,scale);
  both("outlived-mode",b);
  apply(b,0xffffffff,scale);
  both("outlived-mode",b);
  relative("against-outlived",d,b);

  /* How exact the last column has to be. */
  for (i=0;i<16;i++) {
    for (k=0;k<16;k++) odd[k]=k%5==0;
    if (i<4) ((DWORD *)odd)[15]=ends[i];
    else ((DWORD *)odd)[4*((i-4)/4)+3]=edges[i%4];
    line("column %d %08x",i<4?3:(i-4)/4,i<4?ends[i]:edges[i%4]);
    apply(e,0,odd);
  }
  both("column",e);

  apply(e,0,turn);

  /* Null outputs. The second one is the last line of the log: Windows
     doesn't go on after it. */
  line("silent root");
  for (i=0;i<2;i++) {
    v=view(e,i);
    line("null output %d hr=%08x",i,((GetMatrix)((void **)v->v)[29])(v,NULL));
    line("view release=%u",v->v->drop(v));
  }
}
#endif
static void exercise(Object *first,Object *from,int version) {
  Frame make=(Frame)((void **)from->v)[4];
  Matrix move={1,0,0,0, 0,1,0,0, 0,0,1,0, 3,-4,5,1};
  Matrix scale={2,0,0,0, 0,3,0,0, 0,0,4,0, 0,0,0,1};
  Matrix turn={0,1,0,0, -1,0,0,0, 0,0,1,0, 1,2,-3,1};
  /* The sine and cosine of 30 degrees. */
  Matrix tilt={0.8660254f,0.5f,0,0, -0.5f,0.8660254f,0,0, 0,0,1,0, 7,-2,1,1};
  Matrix flat={1,0,0,0, 0,1,0,0, 0,0,0,0, 0,0,0,1};
  Matrix weight={1,0,0,0, 0,1,0,0, 0,0,1,0, 3,-4,5,2};
  Matrix project={1,0,0,1, 0,1,0,0, 0,0,1,0, 3,-4,5,1};
  static const DWORD modes[]={3,4,5,100,0x7fffffff,0x80000000,0xffffffff};
  static const float sizes[]={1e-2f,1e-4f,1e-8f,1e-12f,1e-14f,1e-16f};
  Object *a=NULL,*b=NULL,*c=NULL,*d=NULL,*e=NULL;
  int i;
  SetUnhandledExceptionFilter(fault);
  line("version=%d",version);
  /* c tilted under a scaled parent has axes that aren't
     perpendicular. b is a child of a moved and scaled root. */
  if (make(from,NULL,&a) || !a || make(from,a,&b) || !b ||
      make(from,NULL,&d) || !d || make(from,d,&c) || !c) ExitProcess(10);
  apply(a,0,move);
  apply(a,1,scale);
  apply(b,0,turn);
  apply(c,0,tilt);
  relative("tilted-reference",b,c);
  apply(d,0,scale);
  relative("sheared-reference",b,c);
  relative("sheared-target",c,b);

  /* BEFORE and AFTER on an attached child, then odd modes. */
  apply(b,1,scale);
  both("child-before",b);
  apply(b,2,move);
  both("child-after",b);
  for (i=0;i<sizeof(modes)/sizeof(modes[0]);i++) {
    apply(b,modes[i],scale);
    both("child-mode",b);
    apply(b,0,turn);
  }

  /* A reference that had an inverse before it collapsed. */
  apply(d,0,flat);
  relative("collapsed-reference",b,c);
  both("collapsed-target",b);
  relative("collapsed-parent-reference",c,d);
  both("collapsed-child",c);
  apply(d,0,move);
  relative("restored-reference",b,c);
  if (make(from,NULL,&e) || !e) ExitProcess(11);
  for (i=0;i<sizeof(sizes)/sizeof(sizes[0]);i++) {
    static Matrix tiny;
    tiny[0]=tiny[5]=tiny[10]=sizes[i];
    tiny[15]=1;
    apply(e,0,tiny);
    relative("tiny-reference",b,e);
  }
  e->v->drop(e);

  /* The child of a collapsed parent outlives it. */
  apply(d,0,flat);
  line("drop collapsed=%u",d->v->drop(d));
  both("outlived",c);
  apply(c,1,scale);
  both("outlived-before",c);
  c->v->drop(c);
  if (make(from,NULL,&d) || !d || make(from,d,&c) || !c) ExitProcess(12);
  apply(c,0,tilt);
  apply(d,0,flat);
  d->v->drop(d);
  apply(c,2,scale);
  both("outlived-after",c);
  c->v->drop(c);
  /* The same with an ordinary parent, to compare the rounding. */
  if (make(from,NULL,&d) || !d || make(from,d,&c) || !c) ExitProcess(13);
  apply(c,0,tilt);
  apply(d,0,tilt);
  apply(d,1,scale);
  both("ordinary-attached",c);
  d->v->drop(d);
  both("ordinary-outlived",c);

  /* Last columns other than (0, 0, 0, 1). */
  for (i=0;i<3;i++) {
    apply(c,0,turn);
    apply(c,i,weight);
    both("weight",c);
    apply(c,0,turn);
    apply(c,i,project);
    both("project",c);
  }
  apply(c,3,weight);

  /* Null pointers. */
  apply(c,0,turn);
  for (i=0;i<5;i++) apply(c,i,NULL);
  both("null-matrix",c);
  line("drop c=%u",c->v->drop(c));
  line("drop b=%u",b->v->drop(b));
  line("drop a=%u",a->v->drop(a));

#ifdef FRAME_OUTLIVED
  more(from);
  return;
#endif

  /* Null outputs come last: the program doesn't end after them on
     Windows, so the log has no last line. */
  if (version!=3) return;
  if (make(from,NULL,&c) || !c) ExitProcess(14);
  for (i=2;i>=0;i--) {
    Object *v=view(c,i);
    HRESULT hr=i==2?((Relative)((void **)v->v)[29])(v,NULL,NULL)
                   :((GetMatrix)((void **)v->v)[29])(v,NULL);
    line("null output v=%d hr=%08x",i+1,hr);
  }
}
#elif defined(FRAME_DETACH)
static void exercise(Object *first,Object *from,int version) {
  Frame make=(Frame)((void **)from->v)[4];
  Matrix move={1,0,0,0, 0,1,0,0, 0,0,1,0, 3,-4,5,1};
  Matrix scale={2,0,0,0, 0,3,0,0, 0,0,4,0, 0,0,0,1};
  Matrix turn={0,1,0,0, -1,0,0,0, 0,0,1,0, 1,2,-3,1};
  Matrix flat={1,0,0,0, 0,1,0,0, 0,0,0,0, 0,0,0,1};
  Matrix collapsed={0,0,0,0, 0,3,0,0, 0,0,2,0, -2,5,9,1};
  Create create=(Create)GetProcAddress(GetModuleHandleA("D3DRM.DLL"),
                                       "Direct3DRMCreate");
  Frame foreign;
  Object *a=NULL,*b=NULL,*c=NULL,*local,*world,*ref,*owner=NULL;
  int i;
  line("version=%d",version);
  for (i=1;i<=2;i++) {
    if (make(from,NULL,&a) || !a || make(from,a,&b) || !b) ExitProcess(10);
    apply(a,0,move);
    apply(b,0,turn);
    local=view(b,0);
    world=view(b,2);
    readback("self",world,3,world);
    line("drop root=%u",a->v->drop(a));
    readback("detached-world",world,3,NULL);
    readback("detached-local",local,1,NULL);
    apply(b,i,scale);
    readback("combined-world",world,3,NULL);
    readback("combined-local",local,1,NULL);
    local->v->drop(local);
    world->v->drop(world);
    b->v->drop(b);
  }
  if (make(from,NULL,&a) || !a || make(from,NULL,&c) || !c) ExitProcess(11);
  apply(a,0,move);
  apply(c,0,flat);
  world=view(a,2);
  ref=view(c,2);
  readback("flat",ref,3,NULL);
  readback("flat-reference",world,3,ref);
  apply(c,0,collapsed);
  readback("collapsed-reference",world,3,ref);
  apply(a,3,scale);
  readback("after-bad-mode",world,3,NULL);
  if (!create || create(&owner) || !owner) ExitProcess(12);
  foreign=(Frame)((void **)owner->v)[4];
  if (foreign(owner,NULL,&b) || !b) ExitProcess(13);
  apply(b,0,turn);
  local=view(b,2);
  readback("cross-root",world,3,local);
  readback("cross-root-reverse",local,3,world);
  local->v->drop(local);
  b->v->drop(b);
  owner->v->drop(owner);
  ref->v->drop(ref);
  world->v->drop(world);
  a->v->drop(a);
  c->v->drop(c);
}
#elif defined(FRAME_CHAIN)
static void exercise(Object *first,Object *from,int version) {
  Frame make=(Frame)((void **)from->v)[4];
  Matrix move={1,0,0,0, 0,1,0,0, 0,0,1,0, 3,-4,5,1};
  Matrix scale={2,0,0,0, 0,3,0,0, 0,0,4,0, 0,0,0,1};
  Matrix turn={0,1,0,0, -1,0,0,0, 0,0,1,0, 1,2,-3,1};
  Object *a=NULL,*b=NULL,*f[3],*child,*c=NULL,*d=NULL,*leaf,*other,*local;
  int i;
  line("version=%d",version);
  if (make(from,NULL,&a) || !a || make(from,a,&b) || !b) ExitProcess(10);
  for (i=0;i<3;i++) f[i]=view(a,i);
  child=view(b,2);
  if (make(from,b,&c) || !c || make(from,a,&d) || !d) ExitProcess(12);
  leaf=view(c,2);
  other=view(d,2);
  local=view(d,0);
  apply(a,0,move);
  apply(b,0,turn);
  apply(c,0,scale);
  readback("leaf-root",leaf,3,f[2]);
  readback("leaf-parent",leaf,3,child);
  readback("leaf-null",leaf,3,NULL);
  readback("leaf-local",c,version,NULL);
  apply(d,0,turn);
  apply(a,0,scale);
  for (i=0;i<3;i++) f[i]->v->drop(f[i]);
  line("drop parent=%u",a->v->drop(a));
  readback("detached-dirty",child,3,NULL);
  readback("detached-cold",other,3,NULL);
  readback("cold-local",local,1,NULL);
  readback("leaf-after",leaf,3,NULL);
  local->v->drop(local);
  leaf->v->drop(leaf);
  child->v->drop(child);
  other->v->drop(other);
  c->v->drop(c);
  b->v->drop(b);
  d->v->drop(d);

  /* Leave the children untouched and release the intermediate first.
     The last child is created after the root already has a matrix. */
  if (make(from,NULL,&a) || !a || make(from,a,&b) || !b ||
      make(from,b,&c) || !c) ExitProcess(13);
  apply(a,0,move);
  if (make(from,a,&d) || !d) ExitProcess(14);
  f[1]=view(a,1);
  f[2]=view(a,2);
  apply(f[1],1,scale);
  apply(f[2],2,turn);
  f[1]->v->drop(f[1]);
  f[2]->v->drop(f[2]);
  leaf=view(c,2);
  other=view(d,2);
  local=view(c,0);
  readback("deep",leaf,3,NULL);
  readback("late",other,3,NULL);
  readback("deep-local",local,1,NULL);
  line("drop intermediate=%u",b->v->drop(b));
  line("drop root=%u",a->v->drop(a));
  readback("deep-detached",leaf,3,NULL);
  readback("late-detached",other,3,NULL);
  readback("deep-local-detached",local,1,NULL);
  local->v->drop(local);
  leaf->v->drop(leaf);
  other->v->drop(other);
  c->v->drop(c);
  d->v->drop(d);
}
#elif defined(FRAME_RELATIVE)
static void exercise(Object *first,Object *from,int version) {
  Frame make=(Frame)((void **)from->v)[4];
  Matrix move={1,0,0,0, 0,1,0,0, 0,0,1,0, 3,-4,5,1};
  Matrix scale={2,0,0,0, 0,3,0,0, 0,0,4,0, 0,0,0,1};
  Matrix turn={0,1,0,0, -1,0,0,0, 0,0,1,0, 1,2,-3,1};
  Object *a=NULL,*b=NULL,*f[3],*child,*c=NULL,*d=NULL,*sibling,*other,*local;
  int i;
  line("version=%d",version);
  if (make(from,NULL,&a) || !a || make(from,a,&b) || !b) ExitProcess(10);
  for (i=0;i<3;i++) f[i]=view(a,i);
  child=view(b,2);
  if (make(from,a,&c) || !c || make(from,NULL,&d) || !d) ExitProcess(11);
  sibling=view(c,2);
  other=view(d,2);
  local=view(b,0);
  apply(a,0,move);
  apply(b,0,turn);
  apply(c,0,scale);
  readback("child-null",child,3,NULL);
  readback("child-parent",child,3,f[2]);
  readback("parent-child",f[2],3,child);
  readback("sibling-child",sibling,3,child);
  readback("child-sibling",child,3,sibling);
  readback("other-child",other,3,child);
  readback("child-other",child,3,other);
  apply(a,0,turn);
  readback("changed",child,3,NULL);
  readback("parent-child-turn",f[2],3,child);
  readback("parent-scale",f[2],3,sibling);
  readback("local",local,1,NULL);
  other->v->drop(other);
  sibling->v->drop(sibling);
  d->v->drop(d);
  c->v->drop(c);
  for (i=0;i<3;i++) f[i]->v->drop(f[i]);
  line("drop parent=%u",a->v->drop(a));
  readback("detached",child,3,NULL);
  readback("detached-local",local,1,NULL);
  apply(b,0,move);
  readback("updated",child,3,NULL);
  local->v->drop(local);
  child->v->drop(child);
  line("drop child=%u",b->v->drop(b));
}
#else
static void exercise(Object *first,Object *from,int version) {
  Frame make=(Frame)((void **)from->v)[4];
  Matrix move={1,0,0,0, 0,1,0,0, 0,0,1,0, 3,-4,5,1};
  Matrix scale={2,0,0,0, 0,3,0,0, 0,0,4,0, 0,0,0,1};
  Matrix turn={0,1,0,0, -1,0,0,0, 0,0,1,0, 1,2,-3,1};
  Object *a=NULL,*b=NULL,*f[3],*child;
  int i;
  line("version=%d",version);
  if (make(from,NULL,&a) || !a || make(from,a,&b) || !b) ExitProcess(10);
  for (i=0;i<3;i++) f[i]=view(a,i);
  child=view(b,2);
#ifdef FRAME_RESTORE
  if (version==1) Sleep(10000);
#endif
  readback("default",a,version,NULL);
  apply(a,0,move);
  for (i=0;i<3;i++) readback("move",f[i],i+1,NULL);
  apply(a,1,scale);
  readback("before",a,version,NULL);
  apply(a,0,move);
  apply(a,2,scale);
  readback("after",a,version,NULL);
  apply(a,0,turn);
  apply(b,0,move);
#ifdef FRAME_RESTORE
  if (version==1) Sleep(10000);
#endif
  readback("replaced",a,version,NULL);
  readback("local",b,version,NULL);
  readback("child-null",child,3,NULL);
  readback("child-parent",child,3,f[2]);
  readback("parent-child",f[2],3,child);
  readback("child-self",child,3,child);
  for (i=0;i<3;i++) f[i]->v->drop(f[i]);
  line("drop parent=%u",a->v->drop(a));
  readback("detached",child,3,NULL);
  child->v->drop(child);
  line("drop child=%u",b->v->drop(b));
}
#endif
