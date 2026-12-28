/* Native VM smoke workload. Contains no game files, identifiers or networking. */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include "lua.h"
#include "lauxlib.h"
#include "lualib.h"
#include "luajit.h"

#include "lj_dispatch.h"
static void slots(lua_State *L) {
  static const uint32_t sizes[] = {16,24,32,40,48,56,64,72,80,88,96,112,128,160,192,256,320,384,448,512,768,832,1024,1536,1600,200,208,224,240,264,288,352,416,480,520,576,640,704,896,960,1032,1152,1280,1408,
    304,336,368,400,432,464,496,544,608,672,736,800,864,928,992,1088,1216,1344,1472};
  _Static_assert(sizeof(sizes)/sizeof(sizes[0]) >= SJ_SLAB_NCLASSES, "unknown slot sizes");
  global_State *g=G(L);
  GG_State *gg=G2GG(g);
  size_t live=0,parked=0,pages=0,missing=0;
  for (unsigned i=0;i<SJ_SLAB_NCLASSES;++i) {
#ifdef SJ_SLAB_HOT_CLASSES
    SJSlabBin *bin=i<25?&g->sj_slab.bins[i]:&gg->camp_bins[i-25];
    SJSlabChunk *ch=i<25?gg->sj_slab_chunks[i]:gg->camp_chunks[i-25];
#else
    SJSlabBin *bin=&g->sj_slab.bins[i];
    SJSlabChunk *ch=gg->sj_slab_chunks[i];
#endif
    size_t slots=0,unused=bin->bump?(bin->bump_end-bin->bump)/sizes[i]:0;
    for(;ch;ch=ch->next) slots+=ch->total_slots;
#ifdef CAMP_HAS_PARKED_SLAB
    size_t count=0;
    for(CampFreeRun *p=gg->camp_runs[i];p;p=p->next) {
      uintptr_t lo=((uintptr_t)p+sizeof(*p)+4095)&~(uintptr_t)4095;
      uintptr_t hi=(uintptr_t)p->end&~(uintptr_t)4095;
      if(hi<=lo) abort();
      pages+=(hi-lo)/4096;
      count+=(p->end-(char *)p)/sizes[i];
    }
    if(count!=gg->camp_parked[i]) abort();
    unused+=count;
    parked+=count*sizes[i];
#endif
    size_t reachable=0;
    for (void *p=bin->freelist;p;p=*(void **)p) {
      if (++reachable>slots) abort(); /* Cycle or invalid accounting. */
    }
    if (reachable>bin->free_cnt || slots<bin->free_cnt+unused) abort();
    missing+=(bin->free_cnt-reachable)*sizes[i];
    live+=(slots-bin->free_cnt-unused)*sizes[i];
  }
  printf("lost_bytes=%zu cold_slots_bytes=%zu returned_pages=%zu ",missing,parked,pages);
#ifdef CAMP_HAS_PARKED_SLAB
  if (missing) abort();
#endif
  size_t shapes=0,roots=0;
  for (unsigned i=1;i<=gg->sj_shape_count;i++) {
    const SJShape *sh=gg->sj_shapes[i];
    size_t hash=sh->nkeys?(size_t)sh->hash_mask+1:0;
#ifdef CAMP_COMPACT_ORDER
    shapes+=((offsetof(SJShape,order)+sh->order_len+sh->nkeys+7)&~(size_t)7)
      + (sh->nkeys>8?sh->nkeys*sizeof(GCstr *):0) + hash;
#elif defined(CAMP_STR_SHAPE_ROOT)
    shapes+=((offsetof(SJShape,rank)+sh->nkeys+7)&~(size_t)7)
      + (sh->nkeys>8?sh->nkeys*sizeof(GCstr *):0) + hash;
#else
    shapes+=sizeof(SJShape)+sh->nkeys*sizeof(GCstr *)+hash;
    roots+=sh->nkeys+sh->ntrans;
#endif
    shapes+=sh->trans_cap*sizeof(SJShapeTrans);
  }
  shapes+=gg->sj_shape_cap*sizeof(SJShape *);
#ifdef CAMP_STR_SHAPE_ROOT
  roots=gg->camp_root_count;
  shapes+=gg->sj_shape_cap*sizeof(GCstr *);
#endif
  printf("str_count=%u heads_bytes=%zu ", (unsigned)G(L)->str.num,
#ifdef CAMP_REGION_HEADS
         ((size_t)G(L)->str.mask + 1u) * camp_head_bytes(G(L)));
#else
         ((size_t)G(L)->str.mask + 1u) * sizeof(*G(L)->str.tab));
#endif
  printf("slots_bytes=%zu shapes=%u shape_bytes=%zu shape_marks=%zu ",
         live,(unsigned)gg->sj_shape_count,shapes,roots);
}
static int gather(lua_State *L) {
  const uint32_t ids[] = {0,1,7,17,4097,0x80000001u,0xffffffffu,8,
                          65537,1,7,2,1234567,4098,4097,4096,4999};
  starvejit_table_gather_ints(L,1,ids,(int)(sizeof(ids)/sizeof(ids[0])));
  return 1;
}

static int native_field(lua_State *L) {
  const char *k=luaL_checkstring(L,2);
  lua_getfield(L,1,k);
  return 1;
}

static int filters(lua_State *L) {
  static const char *const keys[]={"move_dirty","absent_event","health_dirty",NULL};
  uint8_t mask[4];
  int result=starvejit_filter_dirty_events(L,1,1,0,NULL,NULL,NULL,NULL,NULL,0,
                                            keys,NULL,4,mask);
  int missing=starvejit_check_components_no_field(L,1,1,"OnUpdate",8,NULL,NULL,NULL,0);
  lua_pushinteger(L,result);
  lua_pushinteger(L,mask[0]+2*mask[1]+4*mask[2]+8*mask[3]);
  lua_pushinteger(L,missing);
  return 3;
}

static long resident(void) {
  long rss=-1;
  FILE *f=fopen("/proc/self/smaps_rollup","r");
  if(f) {
    char buf[240];
    while(fgets(buf,sizeof buf,f))
      if(sscanf(buf,"Rss: %ld",&rss)==1) break;
    fclose(f);
  }
  return rss;
}
static int sample(lua_State *L) {
  size_t ready=starvejit_prefault_reserve(L,16u<<20);
  SJRuntimeSnapshot stats={0};
  starvejit_get_runtime_snapshot(L,&stats);
  printf("methods=%llu mcode=%llu ",(unsigned long long)stats.mjit_compiled_funcs,
         (unsigned long long)stats.mjit_mcode_bytes);
  slots(L);
  printf("%s rss_kib=%ld ready_kib=%zu heap_kib=%d\n",luaL_checkstring(L,1),resident(),ready/1024,lua_gc(L,LUA_GCCOUNT,0));
  return 0;
}
static int tick(lua_State *L) {
  starvejit_jit_frame_reset(L);
  starvejit_gc_step_budget(L,0.001f);
  return 0;
}
int main(int argc,char **argv) {
  setbuf(stdout,NULL);
  lua_State *L=luaL_newstate();
  if(!L) return 2;
  luaL_openlibs(L);
  luaJIT_setmode(L,0,LUAJIT_MODE_ENGINE|LUAJIT_MODE_ON);
  lua_register(L,"sample",sample);
  lua_register(L,"tick",tick);
  lua_register(L,"native_field",native_field);
  lua_register(L,"gather",gather);
  lua_register(L,"filters",filters);
  if(luaL_loadfile(L,argc>=2?argv[1]:"workload.lua")||lua_pcall(L,0,1,0)) {
    fprintf(stderr,"workload error: %s\n",lua_tostring(L,-1));return 3;
  }
  SJRuntimeSnapshot stats={0};
  starvejit_get_runtime_snapshot(L,&stats);
  printf("checksum=%d baseline=%llu failed=%llu traces=%llu\n",(int)lua_tointeger(L,-1),
    (unsigned long long)stats.mjit_compiled_funcs,(unsigned long long)stats.mjit_failed_funcs,
    (unsigned long long)stats.traces_compiled);
  int ok=lua_tointeger(L,-1)==76507500 && stats.mjit_compiled_funcs>0;
  lua_close(L);
  return ok?0:4;
}
