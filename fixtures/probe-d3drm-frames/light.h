// Frame attachment and release, plus optional light interface checks.
int _fltused;
typedef HRESULT (WINAPI *LightRGB)(Object *,DWORD,float,float,float,Object **);
typedef HRESULT (WINAPI *Attach)(Object *,Object *);

static ULONG count(Object *o) {
  o->v->add(o);
  return o->v->drop(o);
}

#ifdef FRAME_LIGHT_ID
static void inspect(Object *light);
#endif

static void lighting(Object *first,Object *from,int frameFirst) {
  Object *frame=NULL,*light=NULL;
  const GUID *ids[]={&versions[3],&versions[4],&versions[5],&unk};
  int i;
  HRESULT hr;
  if (((Frame)((void **)from->v)[4])(from,NULL,&frame) || !frame)
    ExitProcess(2);
  line("frameFirst=%d",frameFirst);
  line("before first=%u root=%u",count(first),count(from));
#ifdef FRAME_RESTORE
  if (first==from && !frameFirst) Sleep(10000);
#endif
  hr=((LightRGB)((void **)from->v)[12])(from,1,1.0f,1.0f,1.0f,&light);
  line("create=%08x present=%d",hr,!!light);
  if (hr || !light) ExitProcess(3);
  line("after first=%u root=%u light=%u",count(first),count(from),count(light));
  for (i=0;i<4;i++) {
    Object *out=NULL;
    hr=light->v->query(light,ids[i],&out);
    line("query=%d hr=%08x same=%d count=%u",i,hr,out==light,count(light));
    if (!hr && out) out->v->drop(out);
  }
#ifdef FRAME_LIGHT_ID
  if (!frameFirst) inspect(light);
#endif
  hr=((Attach)((void **)frame->v)[12])(frame,light);
  line("attach=%08x frame=%u light=%u",hr,count(frame),count(light));
#ifdef FRAME_RESTORE
  if (first==from && !frameFirst) Sleep(10000);
#endif
  if (frameFirst) {
    line("release frame=%u",frame->v->drop(frame));
    line("remaining light=%u",count(light));
    line("release light=%u",light->v->drop(light));
  } else {
    line("release light=%u",light->v->drop(light));
    line("release frame=%u",frame->v->drop(frame));
  }
  line("end first=%u root=%u",count(first),count(from));
}

static void attach(Object *frame,Object *light) {
  HRESULT hr=((Attach)((void **)frame->v)[12])(frame,light);
  line("add=%08x frame=%u light=%u",hr,count(frame),count(light));
}

static void multiple(Object *from) {
  Frame make=(Frame)((void **)from->v)[4];
  LightRGB create=(LightRGB)((void **)from->v)[12];
  Object *a=NULL,*b=NULL,*one=NULL,*two=NULL;
  if (make(from,NULL,&a) || !a || make(from,NULL,&b) || !b ||
      create(from,1,1.0f,1.0f,1.0f,&one) || !one ||
      create(from,1,1.0f,0.0f,0.0f,&two) || !two) ExitProcess(4);
  line("multiple");
  attach(a,one);
  attach(a,one);
  attach(a,two);
  attach(b,one);
  line("both one=%u two=%u",count(one),count(two));
  line("release a=%u",a->v->drop(a));
  line("after a one=%u two=%u",count(one),count(two));
  line("release b=%u",b->v->drop(b));
  line("after b one=%u two=%u",count(one),count(two));
  line("release one=%u",one->v->drop(one));
  line("release two=%u",two->v->drop(two));
}

#ifdef FRAME_LIGHT_ID
typedef HRESULT (WINAPI *Packed)(Object *,DWORD,DWORD,Object **);
typedef DWORD (WINAPI *ReadLight)(Object *);
static const GUID iidLight={0xeb16cb08,0xd271,0x11ce,
                            {0xac,0x48,0,0,0xc0,0x38,0x25,0xa1}};

static void inspect(Object *light) {
  const GUID *ids[]={&iidLight,&versions[3],&versions[5],&unk};
  Object *views[4]={0};
  DWORD color=((ReadLight)((void **)light->v)[26])(light);
  DWORD type=((ReadLight)((void **)light->v)[27])(light);
  int i,j;
  line("type=%u color=%08x",type,color);
  for (i=0;i<4;i++) {
    HRESULT hr=light->v->query(light,ids[i],&views[i]);
    if (hr || !views[i]) ExitProcess(6);
    for (j=0;j<i && views[j]!=views[i];j++) {}
    line("view=%d alias=%d original=%d count=%u",i,j,views[i]==light,count(light));
  }
  for (i=0;i<4;i++) {
    unsigned matches=0;
    Object *v=views[i],*out=light;
    HRESULT hr;
    for (j=0;j<4;j++) {
      Object *got=NULL;
      if (!v->v->query(v,ids[j],&got) && got) {
        if (got==views[j]) matches |= 1u<<j;
        got->v->drop(got);
      }
    }
    hr=v->v->query(v,&versions[4],&out);
    line("from=%d matches=%x visual=%08x kept=%d null=%d",i,matches,
         hr,out==light,!out);
    if (!hr && out) out->v->drop(out);
  }
  for (i=3;i>=0;i--) views[i]->v->drop(views[i]);
}

static void colors(Object *first,Object *from) {
  LightRGB rgb=(LightRGB)((void **)from->v)[12];
  Packed packed=(Packed)((void **)from->v)[11];
  Frame make=(Frame)((void **)from->v)[4];
  Object *frame=NULL,*a=NULL,*b=NULL;
  if (make(from,NULL,&frame) || !frame) ExitProcess(7);
  line("pair before=%u",count(first));
  if (rgb(from,1,1.0f,0.0f,0.0f,&a) || !a ||
      packed(from,1,0xffff0000,&b) || !b) ExitProcess(8);
  line("pair after=%u distinct=%d",count(first),a!=b);
  inspect(a);
  inspect(b);
  attach(frame,a);
  attach(frame,b);
  line("release frame=%u",frame->v->drop(frame));
  line("pair remaining=%u,%u",count(a),count(b));
  a->v->drop(a);
  b->v->drop(b);
  if (rgb(from,0,0.5f,0.25f,0.75f,&a) || !a ||
      packed(from,0,0x407f3fbf,&b) || !b) ExitProcess(9);
  line("fractional");
  inspect(a);
  inspect(b);
  a->v->drop(a);
  b->v->drop(b);
  line("pair end=%u",count(first));
}
#endif

static void exercise(Object *first,Object *from,int index) {
  line("version=%d",index);
  lighting(first,from,0);
  lighting(first,from,1);
  multiple(from);
#ifdef FRAME_LIGHT_ID
  colors(first,from);
#endif
}
