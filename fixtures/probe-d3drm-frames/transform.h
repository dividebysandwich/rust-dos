int _fltused;
typedef float Matrix[16];
typedef HRESULT (WINAPI *AddMatrix)(Object *,DWORD,Matrix);
typedef HRESULT (WINAPI *GetMatrix)(Object *,Matrix);
typedef HRESULT (WINAPI *Relative)(Object *,Object *,Matrix);

static void readback(char *tag,Object *frame,int version,Object *reference) {
  union { Matrix m; DWORD bits[16]; } result;
  HRESULT hr;
  int i;
  for (i=0;i<16;i++) result.bits[i]=0;
  if (version==3)
    hr=((Relative)((void **)frame->v)[29])(frame,reference,result.m);
  else
    hr=((GetMatrix)((void **)frame->v)[29])(frame,result.m);
  line("%s v=%d hr=%08x",tag,version,hr);
  if (!hr) for (i=0;i<16;i+=4)
    line("%08x %08x %08x %08x",result.bits[i],result.bits[i+1],
         result.bits[i+2],result.bits[i+3]);
}

static void apply(Object *frame,DWORD mode,Matrix m) {
  HRESULT hr=((AddMatrix)((void **)frame->v)[14])(frame,mode,m);
  line("add=%u hr=%08x",mode,hr);
}

#ifdef FRAME_CHAIN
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
