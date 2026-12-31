// Plays through the X/Y, voltmeter and tuner screens as a user would, and records every picture,
// the LEDs, and the settings after each event. Arguments: lissajous|voltmeter|tuner|note, seed, scenarios, steps,
// _view (random use)|_sweep (settings only)|_tour (all menu entries)|_tones (chosen frequencies), folder.
import java.io.*; import java.util.*;
public class EmuMeters extends EmuVec {
  static final long EV=0x20070400L,MENU=0x20001d78L,LISS=0x20001be4L,VOLT=0x20001b80L,TUNE=0x20001b6cL,SAVE=0x20070500L;
  int screen,led0,led1; long enter,draw,events,save,restore; int saved; DataOutputStream o;
  @Override void fp(byte[] b){ int h1=(b[0]&255)|(b[1]&255)<<8,h2=(b[2]&255)|(b[3]&255)<<8; String d="s"+((h2>>12)*2+((h1>>6)&1)),m="s"+((h2&15)*2+((h2>>5)&1));
    if((h1&0xffbf)==0xfebb&&(h2&0xfd0)==0xa40){ wf(d,(float)Math.floor(f(m))); return; } // vrintm
    if((h1&0xffbf)==0xeeba&&(h2&0xfd0)==0xac0){ int bits=32-((h2&15)<<1|(h2>>5&1)); wf(d,(float)((int)r(d)/(double)(1L<<bits))); return; } // vcvt.f32.s32 d,d,#bits
    super.fp(b); }
  byte[] save() throws Exception { wr(SAVE,new byte[32]); call(save,SAVE); return rd(SAVE,saved); }
  void state() throws Exception { o.write(save()); o.write(screen==3?u8(LISS+0x22):screen==5?u8(VOLT+8):0); o.write(u8(0x2002a4e4L)); w8(0x2002a4e4L,screen); }
  void event(int kind,int steps) throws Exception { o.write(2); o.write(kind); o32(o,steps); o32(o,(int)ms); wr(EV,new byte[12]); w8(EV,1); w8(EV+1,kind); w32(EV+8,steps); w8(0x2002a4e4L,screen);
    if(kind==5&&u8(MENU+0x59)==0) w32(0x2000d2e0L,(int)ms); call(events,EV); state(); }
  void draw() throws Exception { o.write(3); o32(o,(int)ms); call(0x1000f910L,ms); led0=led1=-1; wr(FB,new byte[1024]); call(draw); o16(o,led0); o16(o,led1); o.write(rd(FB,1024)); }
  void enter() throws Exception { o.write(4); call(0x1000f910L,ms); call(enter); o32(o,(int)ms); state(); draw(); }
  void restore() throws Exception { byte[] b=new byte[32]; if(screen==3){ for(int c=0;c<3;c++){ int off=R.nextInt(3)==0?rnd(-32768,32767):rnd(-20,20)*100; b[6*c]=(byte)rnd(0,7); b[6*c+2]=(byte)off; b[6*c+3]=(byte)(off>>8); b[6*c+4]=(byte)rnd(0,1); }
      int span=R.nextInt(3)==0?rnd(1,31):0,n=span>0||R.nextInt(6)==0?12000:rnd(1,R.nextInt(3)==0?23:4)*500; b[20]=(byte)n; b[21]=(byte)(n>>8); b[24]=(byte)span; b[25]=(byte)rnd(0,2); b[26]=(byte)rnd(0,2); b[27]=(byte)rnd(0,1); b[28]=(byte)rnd(0,3); }
    else { b[0]=(byte)rnd(0,2); b[1]=(byte)rnd(0,1); }
    o.write(5); o.write(b,0,saved); wr(SAVE,b); call(restore,SAVE); state(); }
  void data(int k) throws Exception { o.write(1); switch(screen){
    case 3:{ newSig(12000); int pos=new int[]{0,11999,rnd(0,11999),rnd(0,600),rnd(11000,11999)}[R.nextInt(5)]; o32(o,pos); w32(LISS+0x1c,pos); long C=i32(LISS+0x10)&0xffffffffL; int shape=k%5;
      for(int c=0;c<3;c++){ byte[] b=new byte[24000]; int flat=rnd(-9000,9000); if(shape==1) R.nextBytes(b); else if(shape!=2) for(int i=0;i<12000;i++){ int v=shape==3?flat:val(c,i); b[2*i]=(byte)v; b[2*i+1]=(byte)(v>>8); } wr(i32(C+c*12+4)&0xffffffffL,b); o.write(b); } break; }
    case 5:{ for(int c=0;c<3;c++) for(int j=0;j<6;j++){ float v; switch(R.nextInt(7)){case 0:v=0;break;case 1:v=62.5f*rnd(-160,160);break;case 2:v=R.nextFloat()*2-1;break;case 3:v=R.nextBoolean()?-0.0f:-0.4999f;break;case 4:v=(R.nextFloat()*2-1)*32768;break;default:v=(R.nextFloat()*2-1)*12000;}
        long at=0x2002a35cL+c*32+4*j; wfl(at,v); o.write(rd(at,4)); } w8(VOLT+8,0); break; }
    default: for(int c=0;c<3;c++){ long at=0x2002a2ecL+c*28+12; wfl(at,fixed>=0?TONES[fixed++%TONES.length]:tone()); o.write(rd(at,4)); } } }
  // the first four give other cents when their product is rounded before the subtraction
  static final float[] TONES={Float.intBitsToFloat(0x41fb1cef),Float.intBitsToFloat(0x420a6e6b),Float.intBitsToFloat(0x4204de71),Float.intBitsToFloat(0x42249f9d),9999.99f,10000,10001,Float.NEGATIVE_INFINITY,Float.NaN,65.4f,1e-3f,427.5f}; int fixed=-1;
  void select(int item) throws Exception { event(3,0); event(5,item-u8(MENU+0x56)); }
  // every setting with many knob turns, without pictures
  void sweep(int n,int items) throws Exception { int[] big={0,127,128,-129,255,-90,-89,-88,-91,-120,330,400,-655,32767,32768,65535,40000,-40000,0x7fffffff,0x80000000};
    for(int k=0;k<n;k++){ if(k%5==0) restore(); if(screen==5&&k%7==0) enter0(); int item=R.nextInt(3)==0&&screen==3?2+R.nextInt(3):rnd(0,items-1); select(item); event(3,0); for(int j=R.nextInt(4);j>=0;j--){ ms+=rnd(1,50); event(5,R.nextInt(3)==0?big[R.nextInt(big.length)]:rnd(-33,33)); } } }
  void enter0() throws Exception { o.write(4); call(enter); o32(o,(int)ms); state(); }
  // every setting in the menu and in the popup
  void tour(int items) throws Exception { for(int i=0;i<items;i++){ restore(); ms+=1500; select(i); draw(); ms+=310; draw(); event(3,0); ms+=310; draw(); event(5,R.nextBoolean()?1:-1); draw(); ms+=150; draw(); ms+=400; draw(); } }
  void tones() throws Exception { for(int i=0;i<TONES.length/3+TONES.length;i++){ ms+=1200; fixed=i*4; if(i%5==4){ select(0); event(3,0); event(5,i%2==0?1:-1); } data(0); draw(); } }
  float tone(){ switch(R.nextInt(9)){ case 0: return new float[]{0,-0.0f,-5,440,9999.99f,10000,1e-40f,3e9f,1,1e-3f,Float.MIN_NORMAL,Float.MAX_VALUE}[R.nextInt(12)];
    case 1: return (float)(440*Math.pow(2,rnd(-120,60)/12.0)); case 2: return (float)(440*Math.pow(2,(rnd(-60,60)+.5+(R.nextInt(5)-2)*1e-4)/12)); case 3: return (float)(440*Math.pow(2,rnd(-9600,6000)/1200.0)); case 4: return R.nextFloat()*30;
    default: return (float)(16*Math.pow(2,R.nextFloat()*10.5)); } }
  void note(int n) throws Exception { o32(o,n); for(int i=0;i<n;i++){ float x; if(i<800) x=Float.intBitsToFloat(0x3f000000+((i/8)<<16)+new int[]{0,1,2,3,0xffff,0xfffe,0x8000,0x7fff}[i%8]); else if(i<810) x=new float[]{0,-0.0f,-1,-1e30f,1e-45f,1e-39f,Float.POSITIVE_INFINITY,Float.NEGATIVE_INFINITY,Float.NaN,Float.MAX_VALUE}[i-800]; else if(i%3==0) x=Float.intBitsToFloat(R.nextInt()&0x7fffffff); else if(i%3==1) x=1+(R.nextFloat()-.5f)*.03f; else x=tone();
      o32(o,Float.floatToRawIntBits(x)); call(0x1000a0b0L,Float.floatToRawIntBits(x)&0xffffffffL); o32(o,(int)r("r0")); wfl(0x2002a2ecL+12,x); call(0x10006cd4L,TUNE,0); o32(o,(int)r("r0")); } }
  public void run() throws Exception { String what=getScriptArgs()[0],name=what+getScriptArgs()[4]+getScriptArgs()[1]; int scen=Integer.parseInt(getScriptArgs()[2]),steps=Integer.parseInt(getScriptArgs()[3]); out=getScriptArgs()[5]; String mode=getScriptArgs()[4]; if(what.equals("note")) name="note"; boot(name); long t0=System.currentTimeMillis(); o=open(name); int pictures=0,part=Integer.parseInt(getScriptArgs()[1]);
    hook(0x10007808L,()->{ led0=(int)r("r0")&0xffff; led1=(int)r("r1")&0xffff; });
    if(what.equals("note")){ note(scen); o.close(); println("EMU note ms="+(System.currentTimeMillis()-t0)); e.dispose(); return; }
    long[] f=what.equals("lissajous")?new long[]{3,0x100029f0L,0x10002a1cL,0x10002fb0L,0x100033ccL,0x10003454L,32,9}:what.equals("voltmeter")?new long[]{5,0x100034d8L,0x10003510L,0x1000368cL,0x10003934L,0x1000394cL,2,3}:new long[]{6,0x10004318L,0x10004344L,0x10004874L,0x10004a5cL,0x10004a68L,1,1};
    screen=(int)f[0]; enter=f[1]; draw=f[2]; events=f[3]; save=f[4]; restore=f[5]; saved=(int)f[6]; int items=(int)f[7]; o32(o,scen);
    for(int s=0;s<scen;s++){ reset(); w32(0x2000b6f0L,0x2000206c); call(0x10006f14L,MENU); call(0x10006254L,LISS); ms=(s+part)%3==0?rnd(0,900):3000+rnd(0,5000); w32(0x2000b71cL,(int)ms); w8(0x2002a4e4L,screen); data(s+part*scen); enter(); pictures++;
      if(mode.equals("_sweep")) sweep(steps,items); else if(mode.equals("_tour")) tour(items); else if(mode.equals("_tones")) tones(); else for(int k=0;k<steps;k++){ ms+=R.nextInt(4)==0?rnd(300,1500):rnd(11,120); int what2=R.nextInt(24); boolean open=u8(MENU+0x59)!=0;
        if(what2<2) event(3,0); else if(what2<8&&!open){ event(3,0); draw(); ms+=rnd(20,400); event(5,rnd(-items,items)); draw(); ms+=rnd(20,400); if(R.nextInt(5)>0) event(3,0); }
        else if(what2<9) event(4,0); else if(what2<10){ ms+=1500; enter(); } else if(what2<12) restore(); else if(what2<14&&(screen!=3||R.nextInt(3)==0)||what2<18&&screen==6) data(rnd(0,9));
        else { int n=(R.nextInt(3)==0?1:rnd(1,6))*(R.nextBoolean()?1:-1); if(R.nextInt(5)==0) n*=8; if(!open&&R.nextInt(12)==0) n=new int[]{0,127,128,-129,255,-90,-89,-88,-120,330,40000,-40000,0x7fffffff,0x80000000}[R.nextInt(14)]; event(5,n); }
        draw(); pictures++; }
      o.write(9); }
    o.close(); println("EMU "+name+" pictures>="+pictures+" ms="+(System.currentTimeMillis()-t0)); e.dispose(); } }
