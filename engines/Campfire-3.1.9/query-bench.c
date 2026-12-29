/* SPDX-License-Identifier: MIT
 * Optional kernel-only check. The upstream tests supply a fake entity, no
 * game data. Invoke both builds on the same CPU. No service or network.
 * Cases: 0 small empty, 1 rare, 2 either, 3 refill near, 4 refill far,
 *        5 no tags. Results: executable, case, thread ns/op, order checksum.
 * A position epoch bump invalidates the snapshot without moving the fixture.
 */
#define main upstream_tests
#include "tests/c_api/dst_linux/test_dst_opt_linux_r17.c"
#undef main
#include <time.h>
#include <stdio.h>
static double nanos(void) {
    struct timespec d;
    clock_gettime(CLOCK_THREAD_CPUTIME_ID,&d);
    return (double)d.tv_sec*1e9 + d.tv_nsec;
}
int main(int argc,char** argv) {
 (void)argc;
 enum {N=192};
 static FakeEnt512 ents[N];
 static uint32_t tags[N][16];
 static void *ptrs[N];
 SjSpatialCell cell;
 SjFindEntItem out[N];
 uint32_t sel[2]={1111,2222}, deny[1]={3333}, sum;
 memset(&cell,0,sizeof(cell)); cell.begin=ptrs;
 for(unsigned i=0;i<N;i++) {
   uint32_t *t=tags[i];ptrs[i]=&ents[i];
   t[0]=i%16==0?1111:1191; t[1]=i%39==0?2222:2292;t[2]=i%5==0?3333:3393;
   for(unsigned k=3;k<16;k++)t[k]=4100+((i*29+k*13)%77)*23+k;
   for(int k=4;k<16;k++) for(int j=k;j>3&&t[j]<t[j-1];j--){uint32_t a=t[j-1];t[j-1]=t[j];t[j]=a;}
   init_fake_ent(ents+i,i+100,(float)(i%14)+.25f,0.f,(float)(i/14)+.25f,0,t,16);
 }
 for(unsigned kind=0;kind<6;kind++) {
  const unsigned n=kind==0?12:N;
  cell.end=cell.cap=cell.begin+n;
  const unsigned loops=(kind==0?180000:17000);
  const uint32_t *must=kind==2||kind==5?NULL:sel;
  const uint32_t *one=kind==2?sel:NULL;
  const uint32_t *notags=(kind==3||kind==4)?deny:NULL;
  sj_fe_test_snapshots(1);sj_fe_test_move_cell(0,0);
  sum=0;
  double start=nanos();
  for(unsigned i=0;i<loops;i++) {
    if(kind==3||kind==4)sj_fe_test_move_cell(0,0);
    float x=(float)((i*9)%14)+.25f;
    size_t got=sj_find_ent_scan_cells_raw(&cell,&cell+1,32,x,0,6.0f,kind==4?17:4.0f,
                     must,must?1:0,notags,notags?1:0,one,one?2:0,out,N);
    sum=sum*33+(unsigned)got;
    for(unsigned j=0;j<got;j++)sum=sum*65599+out[j].guid;
  }
  double elapsed=nanos()-start;
  printf("%s %u %.1f %u\n",argv[0],kind,elapsed/loops,sum);
 }
 return 0;
}
