// Plays through the scope screen as a user would, and records every picture.
import java.io.*;
public class EmuView extends EmuVec {
  static final long VIEW=0x20001e58L, EV=0x20070400L; int led0,led1; long last;
  void event(DataOutputStream o,int kind,int steps) throws Exception { o.write(2); o.write(kind); o32(o,steps); o32(o,(int)ms); wr(EV,new byte[12]); w8(EV,1); w8(EV+1,kind); w32(EV+8,steps);
    if(kind==5&&u8(0x20001d78L+0x59)==0) w32(0x2000d2e0L,(int)ms); w32(0x2000d2dcL,(int)ms); call(0x10001fbcL,EV); }
  void update(DataOutputStream o) throws Exception { o.write(1); int start=(i16(P+0x24)>>1)+i16(0x2002a4ccL)-64;
    if(u8(P+0x45)!=0){ for(int c=0;c<3;c++) call(0x100060bcL,P,c,0x2000b7c0L+c*0x800,0x2000bbc0L+c*0x800); call(0x10006210L,P); call(0x1000274cL,0x2000b7c0L+2*start,0x2000bbc0L+2*start,start); }
    else if(start!=i32(0x2000b6e8L)){ call(0x1000274cL,0x2000b7c0L+2*start,0x2000bbc0L+2*start,start); w32(0x2000b6e8L,start); } }
  static final int[] SPAN={0,1,4,9,19,49,99,199,499,999,1999};
  int skipped;
  int span(int i){ return u8(P+0x2a)!=0?SPAN[i]:i; }
  // Zoomed far out on a stopped screen, channels 2 and 3 read past all measurements into the time of the last knob turn: left out.
  boolean readsClock(){ int v=u8(0x2002a4eaL),last=v==0?u8(0x2002a4d7L):v==1?1:2; int n=(span(i16(P+4)&0xffff)+1)/(span(i16(P+8)&0xffff)+1); return u8(P+0x44)==0&&n>1&&last*1024+512+i16(P+0x24)-1+n-1>=3072; }
  void draw(DataOutputStream o) throws Exception { if(readsClock()){ skipped++; return; } o.write(3); o32(o,(int)ms); call(0x1000f910L,ms); led0=led1=-1; call(0x10001794L); o16(o,led0); o16(o,led1); o.write(u8(P+0x38)); o.write(rd(FB,1024)); }
  void push(DataOutputStream o,int n) throws Exception { o.write(0); o16(o,n); for(int i=0;i<n;i++){ int[] v=frame((int)last++); for(int x:v)o16(o,x); put(v); call(0x10005af4L,P,BUF); } }
  // Goes to one setting through the menu, as a user would, and changes it by a fitting amount.
  void set(DataOutputStream o,int item) throws Exception { int now=u8(0x20001d78L+0x56); if(now!=item){ event(o,3,0); event(o,5,item-now); event(o,3,0);} int[] big={1,2,u8(P+0x2a)!=0?12:R.nextInt(4)==0?2500:300,250,9,250,1,3,2,2,250,2,300,3,4}; int n=R.nextInt(3)==0?1:rnd(1,big[item]); event(o,5,R.nextBoolean()?n:-n); }
  // Every setting to both ends, with one step back from each end, and all ranges.
  void limits(DataOutputStream o) throws Exception { for(int item=0;item<15;item++){ event(o,3,0); event(o,5,item-u8(0x20001d78L+0x56)); ms+=400; update(o); draw(o); event(o,3,0);
      int[] by=item==0?new int[]{-1,1,-1,1}:item==2?new int[]{3000,-1,-3000,1}:item==4?new int[]{3000,-9,1,1,1,1,1,1,1,1}:item==7||item>=13?new int[]{-3000,-9,1,1,1,1,1}:item==1||item==6||item==8||item==9||item==11?new int[]{-3000,1,9,-1}:item==5||item==10?new int[]{-3000,1,3000,-1,-250,-250,-250,1}:new int[]{-3000,1,3000,-1}; for(int n:by){ event(o,5,n); ms+=340; update(o); draw(o); } } }
  // Pictures at the exact moments where the popup and the slides change their mind.
  void timing(DataOutputStream o) throws Exception { int[][] ages={{1000},{999},{1001},{0,299,300,301,999,1000,1001,1002,1300,1301,1302},{500,1001,1100,1299,1301},{700,1000,1300,1301}};
    for(int[] a:ages) for(int turn=0;turn<2;turn++){ event(o,5,turn==0?1:-1); long t=ms; for(int x:a){ ms=t+x; update(o); draw(o); } ms+=1500; update(o); draw(o); }
    for(int gap:new int[]{1,100,299,300,301}){ event(o,3,0); for(int k=0;k<2;k++){ ms+=gap; update(o); draw(o); } event(o,5,2); ms+=gap; update(o); draw(o); event(o,5,-1); ms+=gap; update(o); draw(o); event(o,3,0); ms+=gap; update(o); draw(o); } }
  void directed(DataOutputStream o,int steps) throws Exception { boolean hold=R.nextInt(3)>0; if(hold){ if(u8(0x20001d78L+0x56)!=0) throw new Exception("menu"); event(o,5,-1); }
    int[] still={4,4,8,8,2,2,2,3,3,4,4,5,5,12,7,1,6,13,14,10,11,9}, live={0,0,1,3,4,5,6,7,8,8,8,9,10,10,11,11,12,12,13,14,2};
    for(int k=0;k<steps;k++){ for(int j=R.nextInt(3)+1;j>0;j--){ int[] from=hold?still:live; set(o,from[R.nextInt(from.length)]); } if(!hold&&R.nextInt(3)==0) push(o,rnd(10,150)); ms+=rnd(5,900); update(o); draw(o); } }
  public void run() throws Exception { String name=getScriptArgs()[0]; int scen=Integer.parseInt(getScriptArgs()[1]),steps=Integer.parseInt(getScriptArgs()[2]); out=getScriptArgs()[3]; boot(name);
    hook(0x10007808L,()->{ led0=(int)r("r0")&0xffff; led1=(int)r("r1")&0xffff; });
    long t0=System.currentTimeMillis(); DataOutputStream o=open(name); o32(o,scen);
    for(int s=0;s<scen;s++){ reset(); w32(0x2000b6f0L,0x2000206c); newSig(9000); last=0; ms=3000+rnd(0,5000); int wide=new int[]{0,0,1,2}[R.nextInt(4)],preset=R.nextInt(3)>0?1:0; int shape=rnd(0,2);
      for(int[] g:sig){ if(shape==0) g[2]=rnd(20,90); if(shape==1){ g[1]=rnd(3000,9000); g[3]=rnd(-500,500);} }
      call(0x10006f14L,0x20001d78L); call(0x10005ad4L,P); call(0x100013f0L,wide); w8(P+0x2a,preset); int time=preset!=0?R.nextInt(wide==2?2:3):rnd(0,wide==2?1:5); w16(P+4,time); o.write(wide); o.write(preset); o.write(time); w32(0x2000b71cL,(int)ms); call(0x10001764L);
      int width=128<<wide; push(o,width*(span(time)+1)+rnd(20,150)); update(o); draw(o);
      if(getScriptArgs().length>4){ if(getScriptArgs()[4].equals("timing")) timing(o); else if(getScriptArgs()[4].equals("limits")) limits(o); else directed(o,steps); o.write(9); continue; }
      for(int k=0;k<steps;k++){ ms+=R.nextInt(4)==0?rnd(300,1500):rnd(11,120); int what=R.nextInt(20);
        if(what<2) event(o,3,0); else if(what<3){ event(o,3,0); int n=R.nextInt(2)==0?rnd(-3,3):rnd(-14,14); event(o,5,n==0?1:n); event(o,3,0);} else if(what<12) event(o,5,(R.nextInt(3)==0?1:R.nextInt(8)+1)*(R.nextBoolean()?1:-1)*(R.nextInt(6)==0?12:1));
        else if(what<14&&width<512) push(o,rnd(10,200)); else if(what<14) push(o,rnd(10,120));
        update(o); draw(o); }
      o.write(9); }
    o.close(); println("EMU "+name+" skipped="+skipped+" ms="+(System.currentTimeMillis()-t0)); e.dispose(); } }
