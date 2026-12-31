// Records the screens around the measuring screens: menus, settings, calibration, screen saver, frame.
import java.io.*; import java.util.*;
public class EmuMenus extends EmuVec {
  static final long EV=0x20070400L, DLG=0x2000b798L, TOP=0x2002a4e4L, SET=0x20001ddcL, K=0x200018e4L, CP=0x200018d8L; DataOutputStream o; int saved=0;
  void fp(byte[] b){ int h1=(b[0]&255)|(b[1]&255)<<8,h2=(b[2]&255)|(b[3]&255)<<8; String d="s"+((h2>>12)*2+((h1>>6)&1)),m="s"+((h2&15)*2+((h2>>5)&1));
    if((h1&0xffbf)==0xfeb9){ wf(d,(float)Math.rint(f(m))); return; } // vrintn
    if((h1&0xffbf)==0xeebb&&(h2&0x80)!=0){ int bits=32-((h2&15)<<1|(h2>>5&1)); wf(d,(float)(r(d)/Math.pow(2,bits))); return; } // vcvt from fixed point
    super.fp(b); }
  long dbl(String lo,String hi){ return r(lo)|r(hi)<<32; }
  void begin() throws Exception { reset(); w32(0x2000b6f0L,0x2000206c); call(0x10006f14L,0x20001d78L); ms=1000+rnd(0,5000); }
  int steps(){ int n=R.nextInt(3)==0?rnd(1,3):rnd(1,9)==1?rnd(1,300):1; return R.nextBoolean()?n:-n; }
  void tick(){ ms+=new int[]{0,1,rnd(2,40),rnd(20,120),rnd(20,120),200,300,rnd(301,900)}[R.nextInt(8)]; }
  // which screen or question the event asked for
  void event(long handler,int kind,int n) throws Exception { w8(TOP,0); w8(DLG,0); wr(EV,new byte[12]); w8(EV,1); w8(EV+1,kind); w32(EV+8,n); call(handler,EV);
    o.write(1); o.write(kind); o32(o,n); o.write(u8(TOP)); o.write(u8(DLG)==0?0:i32(DLG+0xc)==0x10004ffd?1:2); }
  int every=1; // pictures are slow: draw one in this many
  void draw(long fn) throws Exception { if(R.nextInt(every)>0){ o.write(9); o32(o,(int)ms); call(0x1000f910L,ms); return; } o.write(2); o32(o,(int)ms); wr(FB,new byte[1024]); call(0x1000f910L,ms); call(fn); o.write(rd(FB,1024)); }
  int kind(int turns){ int k=R.nextInt(100); return k<turns?5:k<96?3:k<98?4:rnd(0,2); }

  void trig(int n) throws Exception { o32(o,n); for(int i=0;i<n;i++){ float x=i<357?(float)((float)((float)(2*i)/360f)*Math.PI):i%3==0?R.nextFloat()*2-1:(float)((R.nextDouble()*2-1)*(i%3==1?13:3000)); if(i%7==0) x=(float)(rnd(-8,8)*Math.PI/2+R.nextGaussian()*(i%4==0?1e-3:i%4==1?1e-6:1e-2)); int b=Float.floatToRawIntBits(x);
      o32(o,b); call(0x1000a380L,b); o32(o,(int)r("r0")); call(0x1000a386L,b); o32(o,(int)r("r0")); } }
  void menu(int scen,int n) throws Exception { o32(o,scen); for(int s=0;s<scen;s++){ begin(); for(int k=0;k<n;k++){ tick(); int w=R.nextInt(20);
        if(w<9) event(0x10004b9cL,kind(85),steps()); else if(w==9){ ms+=400; draw(0x10004aa8L); int to=rnd(2,6); call(0x10004c20L,to); o.write(3); o.write(to); call(0x10004a74L); o.write(4); }
        else if(w==10){ call(0x10004a74L); o.write(4); }
        draw(0x10004aa8L); o.write(5); o.write(u8(0x2002a4e2L)); o.write(u8(0x20001ed8L)); } o.write(0); } }
  void settings(int scen,int n) throws Exception { int[] max={100,10,10,1,5,2}; o32(o,scen); for(int s=0;s<scen;s++){ begin(); if(s>0) for(int i=0;i<6;i++) w8(SET+i,rnd(0,max[i])); int board=new int[]{0,1,3,4,12}[s%5]; w32(0x20002064L,board); o.write(board); o.write(rd(SET-4,12));
      call(0x100013c0L,u8(SET+3)); call(0x100013d8L,u8(SET+4)); call(0x100013f0L,u8(SET+5)); call(0x10004c40L);
      for(int k=0;k<n;k++){ tick(); if(R.nextInt(10)<7) event(0x10004df4L,kind(75),steps()); draw(0x10004da8L); o.write(3); o.write(rd(SET-4,12)); o.write(rd(P+4,4)); o.write(u8(P+0x2a)); o.write(rd(P+0x24,2)); o.write(rd(P+0x28,2)); o.write(rd(P+0x34,2)); } o.write(0); } }
  void calibration(int scen,int n) throws Exception { hook(0x10001134L,()->saved=1+(int)r("r1")); o32(o,scen); for(int s=0;s<scen;s++){ begin();
      for(int c=0;c<3;c++) wr(K+c*0xd8+0xcc,new byte[12]); w16(CP+10,7);
      for(int k=0;k<n;k++){ tick(); int step=u8(0x2002a4eeL);
        if(k==0||R.nextInt(60)==0){ call(0x10005004L); o.write(3); o16(o,i16(CP+10)); }
        if(R.nextInt(3)==0){ o.write(4); for(int c=0;c<3;c++){ long q=K+c*0xd8; float m=R.nextInt(6)==0?2048:R.nextFloat()*4095; int raw=R.nextInt(8)==0?R.nextInt(2)*4095:rnd(0,4095); wfl(q+0x1c,m); w16(q+0x20,raw); o32(o,Float.floatToRawIntBits(m)); o16(o,raw); } }
        if(R.nextInt(10)<8){ saved=0; int kd=kind(60),st=steps(); if(R.nextInt(5)==0){ kd=5; st=4; } if(R.nextInt(12)==0) st*=rnd(5,60); event(0x10005324L,kd,st); o.write(saved);
          for(int c=0;c<3;c++) { o.write(rd(K+c*0xd8+0xcc,2)); o.write(rd(K+c*0xd8+0xd0,8)); } }
        draw(0x1000501cL); } o.write(0); } }
  void saver(int n,int pictures) throws Exception { begin(); int[] at=new int[4]; if(pictures==0) hook(0x1000e6f8L,()->{ at[0]=(int)r("r0"); at[1]=(int)r("r1"); at[2]=(int)r("r2"); at[3]=(int)r("r3"); }); o32(o,n); for(int k=0;k<n;k++){ boolean restart=R.nextInt(pictures==0?60:4)==0; if(restart) wfl(0x2002a4c4L,1e6f); o.write(restart?1:0); wr(FB,new byte[1024]); call(0x10005548L); o.write(rd(0x20001f88L,4)); o.write(rd(0x2002a4c4L,4)); o.write(pictures); if(pictures==0){ o16(o,at[0]); o16(o,at[1]); o32(o,at[2]); o.write(at[3]); } else o.write(rd(FB,1024)); } }
  void other(int n) throws Exception { o32(o,n); for(int k=0;k<n;k++){ begin(); for(int c=0;c<3;c++){ long q=K+c*0xd8; float g=-4.88f+R.nextFloat(),b=-4.88f+R.nextFloat(),m=R.nextFloat()*4095; int off=rnd(1900,2200),raw=R.nextInt(5)==0?R.nextInt(2)*4095:rnd(0,4095);
          w16(q+0xcc,off); wfl(q+0xd0,b); wfl(q+0xd4,g); wfl(q+0x1c,m); w16(q+0x20,raw); o16(o,off); o32(o,Float.floatToRawIntBits(b)); o32(o,Float.floatToRawIntBits(g)); o32(o,Float.floatToRawIntBits(m)); o16(o,raw); }
        call(0x10005788L); o.write(rd(FB,1024)); } }

  // Around the end of the welcome screen and of a message.
  void edges() throws Exception { hook(0x1000cd74L,()->{}); hook(0x1000c9e0L,()->{}); for(int limit:new int[]{2500,1000}) for(int d=-1;d<=1;d++){ reset(); w32(0x2000b6f0L,0x2000206c); w8(0x20002068L,1); ms=5000; call(0x10000b80L); call(0x1000105cL,0x1001b6d0L,1000); ms+=limit+d; call(0x10000c34L,ms); o32(o,limit+d); o.write(u8(TOP)); o.write(rd(FB,1024)); } }

  // The whole frame: every screen that is done here, and empty ones in place of the others.
  ArrayDeque<int[]> queue=new ArrayDeque<>(); static final long WELCOME=0x2002a2e8L; ByteArrayOutputStream log=new ByteArrayOutputStream(); boolean loads;
  void log(int a,int b){ log.write(a); log.write(b); }
  void go(int n) throws Exception { if(u8(TOP)!=n){ w8(TOP,n); w8(0x2002a354L,n); w8(0x2002a4f1L,1); } }
  void open(int n) throws Exception { w8(0x2002a4e2L,n-2); w8(0x20001ed8L,n); go(n); }
  // Pictures are slow. Without them a run can be much longer: then all drawing is left out.
  void drawing(boolean on) throws Exception { for(long x:new long[]{0x1000f668L,0x1000ede8L,0x1000e6f8L,0x1000e428L,0x1000dc80L,0x1000df08L,0x1000d914L,0x1000db50L,0x10006e34L,0x1000d76cL,0x1000d398L,0x1000cfb0L,0x1000f82cL}) if(on){ hooks.remove(x); special.remove(x); e.clearBreakpoint(a(x)); } else hook(x,()->{}); }
  void frames(int scen,int n) throws Exception {
    hook(0x10006d40L,()->{ int[] q=queue.poll(); if(q==null){ w("r0",0); return; } long p=r("r0"); wr(p,new byte[12]); w8(p,1); w8(p+1,q[0]); w32(p+8,q[1]); w("r0",1); });
    hook(0x100076f4L,()->{}); hook(0x1000cd74L,()->{}); hook(0x10007808L,()->{});
    hook(0x1000c9e0L,()->log(1,(int)r("r1"))); hook(0x10001480L,()->log(2,0)); hook(0x10001134L,()->log(3,(int)r("r1"))); hook(0x10004eb0L,()->log(4,0));
    hook(0x10001648L,()->{ log(5,(int)r("r0")); if(loads) open(4); w("r0",loads?1:0); }); hook(0x100015b0L,()->{ log(6,(int)r("r0")); open(u8(0x20001ed8L)); });
    for(int i=2;i<=6;i++){ int id=i; long t=i32(0x1001aeb0L+4*i)&0xffffffffL; reset(); hook((i32(t+4)&0xfffffffeL)&0xffffffffL,()->{ if(u8(r("r0")+1)==4) go(9); w("r0",1); }); hook(i32(t+8)&0xfffffffeL,()->wr(FB,new byte[1024])); hook(i32(t+0x10)&0xfffffffeL,()->log(7,id)); }
    int left=every>1?110:0; if(every>1) drawing(false);
    o32(o,scen); for(int s=0;s<scen;s++){ reset(); w32(0x2000b6f0L,0x2000206c); w32(0x20002064L,4); w8(0x20002068L,1); loads=s%3!=2; ms=rnd(500,3000); w32(0x2000d2dcL,(int)ms); w8(SET+1,R.nextInt(3)); w8(SET+2,R.nextInt(3)); o.write(loads?1:0); o32(o,(int)ms); o.write(rd(SET-4,12));
      for(int c=0;c<3;c++){ long q=K+c*0xd8; wfl(q+0x1c,1000+900*c); w16(q+0x20,1000+900*c); }
      log.reset(); call(0x10000b80L); 
      for(int k=0;k<n;k++){ int w=R.nextInt(30); ms+=w==0?rnd(9000,31000):w==1?10000:w==2?2500:w<6?0:rnd(5,150); int ev=R.nextInt(3)==0?0:rnd(1,2); if(k<3) ev=0; int cur=u8(0x2002a4f0L); boolean quiet=k%90>75; if(quiet) ev=0; if(R.nextInt(8)==0){ long[][] edge={{0x2000d2dcL,10000},{0x2000d2dcL,30000},{0x2001f4acL,1000},{WELCOME,2500}}; long[] g=edge[R.nextInt(4)]; long to=(i32(g[0])&0xffffffffL)+g[1]+rnd(-1,1); if(to>ms) ms=to; }
        o.write(1); o32(o,(int)ms); o.write(ev); for(int i=0;i<ev;i++){ int kd=cur>=2&&cur<=6?(R.nextInt(3)==0?4:kind(40)):R.nextInt(20)==0?4:kind(60); int st=steps(); o.write(kd); o32(o,st); queue.add(new int[]{kd,st}); }
        call(0x10000b9cL); boolean pic=every==1; boolean ends=i32(0x2001f4a8L)!=0&&Math.abs(ms-i32(0x2001f4acL)-1000)<2; if(left>0&&(ends||R.nextInt(u8(DLG)!=0||i32(0x2001f4a8L)!=0?6:150)==0)){ pic=true; left--; drawing(true); } call(0x10000c34L,ms); if(pic&&every>1) drawing(false); byte[] l=log.toByteArray(); log.reset(); o.write(l.length/2); o.write(l); o.write(u8(0x2002a4f0L)); o.write(u8(0x2002a4e6L)); o.write(pic?1:0); if(pic) o.write(rd(FB,1024)); }
      o.write(0); } }
  public void run() throws Exception { String name=getScriptArgs()[0],what=getScriptArgs()[1]; int A=Integer.parseInt(getScriptArgs()[2]),N=Integer.parseInt(getScriptArgs()[3]); out=getScriptArgs()[4]; if(getScriptArgs().length>5) every=Integer.parseInt(getScriptArgs()[5]); boot(name); hookOld(0x100070dcL); // `pop pc`, which boot does not look for
    hook(0x100092e8L,()->{ long v=Double.doubleToRawLongBits(Double.longBitsToDouble(dbl("r0","r1"))*Double.longBitsToDouble(dbl("r2","r3"))); w("r0",v); w("r1",v>>>32); });
    hook(0x100093d0L,()->w("r0",Float.floatToRawIntBits((float)Double.longBitsToDouble(dbl("r0","r1"))))); hook(0x10007808L,()->{});
    long t0=System.currentTimeMillis(); o=open(name);
    try{ switch(what){ case "trig":trig(A);break; case "menu":menu(A,N);break; case "settings":settings(A,N);break; case "calibration":calibration(A,N);break; case "saver":saver(A,N);break; case "edges":edges();break; case "other":other(A);break; case "frames":frames(A,N);break; }
      println("EMU "+name+" calls="+calls+" ms="+(System.currentTimeMillis()-t0)); } finally{ o.close(); e.dispose(); } } }
