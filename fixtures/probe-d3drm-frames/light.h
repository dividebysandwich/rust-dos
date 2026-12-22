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

#ifdef FRAME_LIGHT_LIST
// GetLights is a native observation only. Release all array references
// before measuring the next change of ownership.
typedef HRESULT (WINAPI *Element)(Object *,DWORD,Object **);
static void members(char *tag,Object *frame,Object *a,Object *b) {
  Object *list=NULL;
  DWORD n,i,na=0,nb=0;
  if (((Get)((void **)frame->v)[21])(frame,&list) || !list) ExitProcess(10);
  n=((ReadLight)((void **)list->v)[3])(list);
  for (i=0;i<n;i++) {
    Object *entry=NULL;
    if (((Element)((void **)list->v)[4])(list,i,&entry) || !entry)
      ExitProcess(11);
    na+=entry==a;
    nb+=entry==b;
    entry->v->drop(entry);
  }
  list->v->drop(list);
  line("%s size=%u a=%u b=%u",tag,n,na,nb);
}

static void ownership(Object *first,Object *from,int survive) {
  Frame make=(Frame)((void **)from->v)[4];
  LightRGB rgb=(LightRGB)((void **)from->v)[12];
  Object *parent=NULL,*child=NULL,*a=NULL,*b=NULL;
  if (make(from,NULL,&parent) || !parent || make(from,parent,&child) || !child ||
      rgb(from,1,1.0f,1.0f,1.0f,&a) || !a ||
      rgb(from,1,1.0f,0.0f,0.0f,&b) || !b) ExitProcess(12);
  line("survive=%d",survive);
  attach(parent,a);
  attach(parent,a);
  attach(parent,b);
  members("duplicate",parent,a,b);
  attach(child,a);
  members("source",parent,a,b);
  members("destination",child,a,b);
  if (!survive) line("child drop=%u",child->v->drop(child));
  line("parent drop=%u",parent->v->drop(parent));
  line("remaining a=%u b=%u",count(a),count(b));
  if (survive) {
    members("survivor",child,a,b);
    line("child drop=%u",child->v->drop(child));
  }
  line("final a=%u b=%u",count(a),count(b));
  a->v->drop(a);
  b->v->drop(b);
  line("root=%u",count(first));
}

static void sample(Object *first,Object *from,DWORD type,int packed) {
  Object *light=NULL,*other;
  HRESULT hr;
  line("type=%u packed=%d before=%u",type,packed,count(first));
  if (packed)
    hr=((Packed)((void **)from->v)[11])(from,type,0x0000ff00,&light);
  else
    hr=((LightRGB)((void **)from->v)[12])(from,type,0.0f,1.0f,0.5f,&light);
  line("created=%08x root=%u",hr,count(first));
  if (hr || !light) return;
  line("type=%u color=%08x",((ReadLight)((void **)light->v)[27])(light),
       ((ReadLight)((void **)light->v)[26])(light));
  other=light;
  hr=light->v->query(light,&missing,&other);
  line("unrelated=%08x kept=%d",hr,other==light);
  if (!hr && other) other->v->drop(other);
  light->v->drop(light);
  line("end=%u",count(first));
}

static void cross_root(Create create,Object *left,int reverse) {
  Object *right=NULL,*a=NULL,*b=NULL,*light=NULL;
  if (create(&right) || !right ||
      ((Frame)((void **)left->v)[4])(left,NULL,&a) || !a ||
      ((Frame)((void **)right->v)[4])(right,NULL,&b) || !b ||
      ((LightRGB)((void **)left->v)[12])(left,1,1.0f,1.0f,1.0f,&light) ||
      !light) ExitProcess(14);
  line("cross reverse=%d distinct=%d",reverse,left!=right);
  line("before left=%u right=%u",count(left),count(right));
  attach(a,light);
  attach(b,light);
  members("left",a,light,NULL);
  members("right",b,light,NULL);
  line("attached left=%u right=%u",count(left),count(right));
  line("first drop=%u",reverse ? b->v->drop(b) : a->v->drop(a));
  line("remaining=%u left=%u right=%u",count(light),count(left),count(right));
  line("last drop=%u",reverse ? a->v->drop(a) : b->v->drop(b));
  line("after=%u left=%u right=%u",count(light),count(left),count(right));
  light->v->drop(light);
  line("end left=%u right=%u",count(left),count(right));
  right->v->drop(right);
}

static void lists(Object *first,Object *from) {
  Object *a=NULL,*b=NULL,*light=NULL;
  Frame make=(Frame)((void **)from->v)[4];
  DWORD type;
  for (type=0;type<=4;type++) {
    sample(first,from,type,0);
    sample(first,from,type,1);
  }
  if (make(from,NULL,&a) || !a || make(from,NULL,&b) || !b ||
      ((Packed)((void **)from->v)[11])(from,1,0x800000ff,&light) || !light)
    ExitProcess(13);
  attach(a,light);
  attach(b,light);
  members("old",a,light,NULL);
  members("new",b,light,NULL);
  line("new drop=%u",b->v->drop(b));
  line("after new=%u",count(light));
  line("old drop=%u",a->v->drop(a));
  line("after old=%u",count(light));
  light->v->drop(light);
  ownership(first,from,0);
  ownership(first,from,1);
}
#endif

static void exercise(Object *first,Object *from,int index) {
  line("version=%d",index);
#ifdef FRAME_LIGHT_LIST
  lists(first,from);
#else
  lighting(first,from,0);
  lighting(first,from,1);
  multiple(from);
#ifdef FRAME_LIGHT_ID
  colors(first,from);
#endif
#endif
}
