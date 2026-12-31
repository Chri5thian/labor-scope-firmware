// Records the spectrum: the calculation alone ("spectrum_engine"), and the screen with its events.
import ghidra.program.model.listing.*; import java.io.*; import java.util.*;
public class EmuSpectrum extends EmuVec {
  static final long S=0x20001b90L, COLS=0x20070800L, EV=0x20070400L, SET=0x20070500L, MENU=0x20001d78L; long tFft=0,nFft=0,tDraw=0,tPush=0; int led0,led1,pows=0,powDiff=0; long last;
  // instructions that EmuVec leaves to Ghidra or does not know
  void fp(byte[] b){ int h1=(b[0]&255)|(b[1]&255)<<8,h2=(b[2]&255)|(b[3]&255)<<8; String d="s"+((h2>>12)*2+((h1>>6)&1)),n="s"+((h1&15)*2+((h2>>7)&1)),m="s"+((h2&15)*2+((h2>>5)&1));
    if((h1&0xffb0)==0xee90){ float x=f(n); if((h2&0x40)!=0)x=-x; wf(d,Math.fma(x,f(m),-f(d))); return; } // vfnms, vfnma
    if((h1&0xffbf)==0xeeba&&(h2&0x80)!=0){ int bits=32-((h2&15)*2+((h2>>5)&1)); wf(d,(float)((double)(int)r(d)*Math.pow(2,-bits))); return; } // vcvt.f32.s32 with fixed point
    if((h1&0xfff0)==0xfb50){ int ra=h2>>12; long v=(long)(int)r("r"+(h1&15))*(int)r("r"+(h2&15))+(ra==15?0:r("r"+ra)<<32)+((h2&0x10)!=0?0x80000000L:0); w("r"+((h2>>8)&15),v>>32); return; } // smmul(r), smmla(r)
    super.fp(b); }
  // plain float instructions of the FFT, done here because every stop of Ghidra's emulator is slow
  boolean plain(byte[] b){ int h1=(b[0]&255)|(b[1]&255)<<8,h2=(b[2]&255)|(b[3]&255)<<8; return (h1&0xff20)==0xed00&&(h2&0xf00)==0xa00&&(h1&15)!=15||(h1&0xffa0)==0xee20&&(h2&0xf10)==0xa00||(h1&0xffbf)==0xeeb0&&(h2&0xfd0)==0xa40; }
  Set<Long> ifCarryClear=new HashSet<>();
  long sp(byte[] b,long pc){ if(ifCarryClear.contains(pc)) return flag("CY")?pc+2:r("lr")&~1L; if(b.length<4||!plain(b)||hooks.containsKey(pc)||bl.containsKey(pc)) return super.sp(b,pc);
    int h1=(b[0]&255)|(b[1]&255)<<8,h2=(b[2]&255)|(b[3]&255)<<8; String d="s"+((h2>>12)*2+((h1>>6)&1)),n="s"+((h1&15)*2+((h2>>7)&1)),m="s"+((h2&15)*2+((h2>>5)&1));
    if((h1&0xff20)==0xed00){ long at=r((h1&15)==13?"sp":(h1&15)==14?"lr":"r"+(h1&15))+((h1&0x80)!=0?1:-1)*4*(h2&255); if((h1&0x10)!=0) w(d,i32(at)); else w32(at,(int)r(d)); }
    else if((h1&0xffbf)==0xeeb0) w(d,r(m)); else { boolean neg=(h2&0x40)!=0; if((h1&0x10)!=0) wf(d,neg?f(n)-f(m):f(n)+f(m)); else { float v=f(n)*f(m); wf(d,neg?-v:v); } }
    return pc+4; }
  void more() throws Exception { for(long[] g:new long[][]{{0x10009500L,0x1000a160L},{0x10017378L,0x10018420L}}){ InstructionIterator it=currentProgram.getListing().getInstructions(new ghidra.program.model.address.AddressSet(a(g[0]),a(g[1])),true);
      while(it.hasNext()){ Instruction n=it.next(); String m=n.getMnemonicString(); if(m.equals("bx.cc")) ifCarryClear.add(n.getAddress().getOffset()); else if(m.startsWith("bx.")) throw new Exception(n.toString()); if(m.equals("bx.cc")||m.startsWith("vfn")||g[0]>0x10017000L&&n.getBytes().length==4&&plain(n.getBytes())||m.startsWith("smmul")||m.startsWith("smmla")){ special.put(n.getAddress().getOffset(),n.getBytes()); e.setBreakpoint(n.getAddress()); } } }
    InstructionIterator all=currentProgram.getListing().getInstructions(new ghidra.program.model.address.AddressSet(a(0x10000244L),a(0x1001ae00L)),true); // "pop.w pc", which EmuVec does not stop at
    while(all.hasNext()){ Instruction n=all.next(); if(n.toString().matches("pop(\\.w)? pc")){ special.put(n.getAddress().getOffset(),n.getBytes()); e.setBreakpoint(n.getAddress()); } }
    // the double coprocessor: product, and double to float
    hook(0x100092e8L,()->{ long v=Double.doubleToRawLongBits(Double.longBitsToDouble(r("r0")|r("r1")<<32)*Double.longBitsToDouble(r("r2")|r("r3")<<32)); w("r0",v); w("r1",v>>>32); });
    hook(0x100093d0L,()->{ w("r0",Float.floatToRawIntBits((float)Double.longBitsToDouble(r("r0")|r("r1")<<32))); });
    hook(0x10007808L,()->{ led0=(int)r("r0")&0xffff; led1=(int)r("r1")&0xffff; }); }
  void fresh() throws Exception { reset(); w32(0x2000b6f0L,0x2000206c); call(0x10006f14L,MENU); call(0x10006358L,S); }
  // the drawing functions below are compared on their own in draw0 to draw3; done in Java because they take most of the time
  void fill(){ int x0=(short)r("r0"),y0=(short)r("r1"),w=(short)r("r2"),h=(short)r("r3"); boolean on=u8(r("sp"))!=0; byte[] f=rd(FB,1024); for(int x=x0;x<x0+w;x++) for(int y=y0;y<y0+h;y++) if(x>=0&&x<128&&y>=0&&y<64){ if(on) f[y/8*128+x]|=1<<(y%8); else f[y/8*128+x]&=~(1<<(y%8)); } wr(FB,f); }
  void line(int lit,int period){ int x0=(short)r("r0"),y0=(short)r("r1"),x1=(short)r("r2"),y1=(short)r("r3"); boolean on=u8(r("sp"))!=0,steep=Math.abs(x1-x0)<Math.abs(y1-y0); if(steep){ int t=x0;x0=y0;y0=t; t=x1;x1=y1;y1=t; } if(x0>x1){ int t=x0;x0=x1;x1=t; t=y0;y0=y1;y1=t; }
    byte[] f=rd(FB,1024); int len=x1-x0,rise=Math.abs(y1-y0),step=y0<y1?1:-1,err=len/2,q=y0; for(int p=x0;p<=x1;p++){ if(period>0) on=(p-x0)%period<lit; int x=steep?q:p,y=steep?p:q; if(x>=0&&x<128&&y>=0&&y<64){ if(on) f[y/8*128+x]|=1<<(y%8); else f[y/8*128+x]&=~(1<<(y%8)); } err-=rise; if(err<0){ q+=step; err+=len; } } wr(FB,f); }
  int wave(int kind,int t,int[] g){ double p=t*(double)g[1]/1e4*2*Math.PI; double v; switch(kind){ case 0: return 0; case 1: v=g[0]*Math.sin(p); break; case 2: v=rnd(-g[0],g[0]); break; case 3: v=Math.sin(p)>0?g[0]:-g[0]; break; case 4: v=g[0]*Math.sin(p)+g[0]/7.0*Math.sin(p*3.3)+rnd(-20,20)+g[2]; break; case 5: v=g[2]; break; case 6: v=(t&1)==0?g[0]:-g[0]; break; default: v=t==g[1]%200?g[0]:0; } return (int)Math.max(-32768,Math.min(32767,v)); }
  void engine(int size0) throws Exception { DataOutputStream o=open("spectrum_"+size0); int n=0; int[] maxes={24000,12000,6000,3000,1500,24000,20000,9999};
    ArrayList<int[]> cases=new ArrayList<>(); int size1=size0; for(int size=size1;size==size1;size*=2) for(int m=0;m<4;m++) for(int k=0;k<(size<2048?8:4);k++) cases.add(new int[]{size,m&1,m>>1,k,size<2048?k:(k*2+m)%8});
    o32(o,cases.size()); long far=0;
    for(int[] c:cases){ fresh(); int size=c[0],ch=rnd(0,2),max=maxes[c[3]]; w32(S+0x28,size); w32(S+0x40,1024); call(0x100063f8L,S,0,COLS,128); // takes over the size
      if(i32(S+0x24)!=size||i32(S+0x40)!=0) throw new Exception("size");
      w8(S+0x2c,c[1]); w8(S+0x2d,c[2]); w32(S+0x30,max); int[] g={rnd(0,1)==0?rnd(1,300):rnd(300,32767),rnd(1,5000),rnd(-9000,9000)}; byte[] b=new byte[2*size];
      for(int t=0;t<size;t++){ int v=wave(c[4],t,g); b[2*t]=(byte)v; b[2*t+1]=(byte)(v>>8); } wr(i32(i32(S)+4*ch),b); w32(S+0x40,size);
      call(0x100063f8L,S,ch,COLS,128);
      o16(o,size); o.write(c[1]); o.write(c[2]); o32(o,max); o.write(ch); o.write(b); o.write(rd(0x2007ffa8L-10*size,2*size)); o.write(rd(COLS,256)); o.write(rd(S+0x34,6));
      for(int i=0;i<128;i+=c[2]==0?1:9){ call(0x100068b0L,S,0,128,i); o32(o,(int)r("r0")); }
      for(int i=0;i<12;i++){ float q=i==0?0:i<4?(float)Math.pow(10,i+1):rnd(1,24000)+(i>8?R.nextFloat():0); w("r2",Float.floatToRawIntBits(q)); call(0x10006948L,S,128,Float.floatToRawIntBits(q)&0xffffffffL); o32(o,Float.floatToRawIntBits(q)); o16(o,(int)r("r0")); } n++; }
    // how far the emulated 10^y is from the exact one
    for(int i=0;i<(size0==256?3000:0);i++){ float y=1+R.nextFloat()*3.4f; call(0x10009e60L,Float.floatToRawIntBits(10f),Float.floatToRawIntBits(y)); int z=(int)r("r0"),x=Float.floatToRawIntBits((float)Math.pow(10,y)); if(z!=x){ far=Math.max(far,Math.abs(z-x)); powDiff++; } }
    println("EMU engine cases="+n+" pow differs from Math.pow "+powDiff+" times, at most "+far+" ulp"); o.close(); }
  int[] g; int kind; int sample(){ return wave(kind,(int)last++,g); }
  int[] three(int v){ return new int[]{v,-(v/3),(short)(v^0x155)}; }
  void push(DataOutputStream o,int n) throws Exception { long t0=System.nanoTime(); o.write(0); o16(o,n); long[] at={i32(i32(S)),i32(i32(S)+4),i32(i32(S)+8)}; boolean real=n<=300;
    for(int i=0;i<n;i++){ int v=sample(); o16(o,v); int[] f=three(v); if(real){ put(f); call(0x100063c8L,S,BUF); } else { int k=i32(S+0x40); if(k<i32(S+0x24)){ for(int c=0;c<3;c++) w16(at[c]+2*k,f[c]); w32(S+0x40,k+1); } } } tPush+=System.nanoTime()-t0; }
  void event(DataOutputStream o,int kind,int steps) throws Exception { o.write(2); o.write(kind); o32(o,steps); o32(o,(int)ms); wr(EV,new byte[12]); w8(EV,1); w8(EV+1,kind); w32(EV+8,steps);
    if(kind==5&&u8(MENU+0x59)==0) w32(0x2000d2e0L,(int)ms); w32(0x2000d2dcL,(int)ms); w8(0x2002a4e4L,4); call(0x1000407cL,EV); if((u8(0x2002a4e4L)==9)!=(kind==4)) throw new Exception("screen"); }
  void draw(DataOutputStream o) throws Exception { o.write(3); o32(o,(int)ms); wr(FB,new byte[1024]); call(0x1000f910L,ms); led0=led1=-1; boolean full=i32(S+0x40)==i32(S+0x24); long t0=System.nanoTime(); call(0x10003998L); if(full){ tFft+=System.nanoTime()-t0; nFft++; } else tDraw+=System.nanoTime()-t0; o16(o,led0); o16(o,led1); o.write(rd(FB,1024)); }
  void save(DataOutputStream o) throws Exception { wr(SET,new byte[17]); call(0x1000423cL,SET); o.write(5); o.write(rd(SET,17)); }
  void restore(DataOutputStream o) throws Exception { byte[] b=new byte[17]; for(int i=0;i<3;i++) b[i]=(byte)rnd(0,1); int size=256<<rnd(0,4),max=1500<<rnd(0,4); b[4]=(byte)size; b[5]=(byte)(size>>8); b[8]=(byte)max; b[9]=(byte)(max>>8); b[12]=(byte)rnd(0,2); b[13]=(byte)rnd(0,1); b[14]=(byte)rnd(1,10); b[15]=(byte)rnd(0,1); b[16]=(byte)rnd(0,1);
    restore(o,b); }
  void restore(DataOutputStream o,byte[] b) throws Exception { wr(SET,b); call(0x100042a8L,SET); o.write(4); o.write(b); }
  void view(String name,int scen,int steps) throws Exception { DataOutputStream o=open(name); o32(o,scen);
    for(int s=0;s<scen;s++){ fresh(); last=0; ms=3000+rnd(0,5000); kind=rnd(0,7); g=new int[]{rnd(20,9000),rnd(1,5000),rnd(-900,900)}; w32(0x2000b71cL,(int)ms); if(s%2==1) restore(o); call(0x10003968L); draw(o);
      for(int k=0;k<steps;k++){ ms+=R.nextInt(4)==0?rnd(300,1500):rnd(11,120); int what=R.nextInt(24); int size=i32(S+0x24),turn=(R.nextInt(3)==0?1:rnd(1,3))*(R.nextBoolean()?1:-1);
        if(what<2) event(o,3,0); else if(what<7){ if(u8(MENU+0x59)==0) event(o,3,0); event(o,5,R.nextInt(3)==0?rnd(1,5)*(R.nextBoolean()?1:-1):turn); if(R.nextInt(3)>0) event(o,3,0); }
        else if(what<17){ int item=u8(MENU+0x56); if(item==10&&R.nextInt(3)>0) turn*=rnd(1,40); if(item==0&&R.nextInt(3)==0) turn=1; event(o,5,turn); }
        else if(what==17){ kind=rnd(0,7); g=new int[]{rnd(20,9000),rnd(1,5000),rnd(-900,900)}; } else if(what==18) save(o); else if(what==19&&R.nextInt(3)==0) restore(o); else if(what==20&&R.nextInt(3)==0){ event(o,4,0); ms+=rnd(400,2000); for(int i=0;i<4;i++){ ms+=20; call(0x1000f910L,ms); } call(0x10003968L); w8(MENU+0x57,0); o.write(6); } // the menu screen takes a while. +0x57: the original forgets to reset which item it scrolled to, and then can show the wrong one
        if(R.nextInt(3)>0&&i32(S+0x40)<i32(S+0x24)) push(o,R.nextInt(5)==0?rnd(1,size):i32(S+0x24)-i32(S+0x40)+rnd(0,9));
        draw(o); }
      save(o); o.write(9); }
    o.close(); }
  void full(DataOutputStream o) throws Exception { int n=i32(S+0x24)-i32(S+0x40); if(n>0) push(o,n); }
  // every item with its limits, in every combination of scales
  void tour(String name,int s) throws Exception { DataOutputStream o=open(name); o32(o,1); int[][] turns={{-1,-1,1},{5,-1,-5},{1,-3},{1,-1},{-20,1,1,20,1},{1,-1},{-5,1,1,9},{1,-1,-9,-1,9,1,-4},{-1,1},{1,-1,1,1},{200,-1,-300,1,63}}; int[][] waves={{2500,63,0},{93,3125,0},{3700,104,40},{93,39,0}};
    turns[4]=s==0?new int[]{20,-20,1,1}:turns[4]; for(int i=3;i<6;i+=2) if((i==3?s&1:s>>1)==1) turns[i]=new int[]{1,-1,1}; // so that the scales stay
    { fresh(); last=0; kind=1; g=waves[s]; ms=5000; w32(0x2000b71cL,(int)ms); restore(o,new byte[]{0,1,0,0,0,1,0,0,(byte)0xc0,0x5d,0,0,0,(byte)(s&1),7,(byte)(s>>1),1}); call(0x10003968L); draw(o); full(o); draw(o);
      for(int item=0;item<11;item++){ if(item>0){ event(o,3,0); event(o,5,1); } else event(o,3,0); ms+=100; draw(o); full(o); ms+=320; draw(o); event(o,3,0); ms+=320; draw(o);
        for(int t:turns[item]){ event(o,5,t); ms+=130; draw(o); save(o); full(o); ms+=130; draw(o); } }
      ms+=1500; draw(o); o.write(9); }
    o.close(); }
  public void run() throws Exception { String name=getScriptArgs()[0]; out=getScriptArgs()[1]; boot(name); more(); long t0=System.currentTimeMillis();
    if(!name.startsWith("spectrum_view")) engine(Integer.parseInt(name.substring(9))); else if(name.compareTo("spectrum_view5")>=0){ hook(0x1000cfb0L,()->line(0,0)); hook(0x1000d140L,()->line(i32(r("sp")+4)/2,i32(r("sp")+4))); hook(0x1000d268L,()->line(1,i32(r("sp")+4))); hook(0x1000d914L,()->fill()); tour(name,name.charAt(13)-'5'); } else { if(getScriptArgs().length<5) { hook(0x1000cfb0L,()->line(0,0)); hook(0x1000d140L,()->line(i32(r("sp")+4)/2,i32(r("sp")+4))); hook(0x1000d268L,()->line(1,i32(r("sp")+4))); hook(0x1000d914L,()->fill()); } view(name,Integer.parseInt(getScriptArgs()[2]),Integer.parseInt(getScriptArgs()[3])); } println("EMU "+name+" fft "+nFft+" in "+tFft/1000000+" other draws "+tDraw/1000000+" push "+tPush/1000000+" calls="+calls+" ms="+(System.currentTimeMillis()-t0)); e.dispose(); } }
