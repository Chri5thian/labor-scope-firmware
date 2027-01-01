// Runs the original's whole main() from 0x10000458 and records what goes in and what comes out in every pass of its loop.
// Only the edges are replaced: board and pins, time, USB, UART, knob and button, sampling, display, LEDs, restart, and
// littlefs (a small file system in Java memory). Arguments: scenario, number, folder, and to check the
// recorder: "slow", or the byte to fill the unused stack with before every pass. Writes app_<scenario><number>.bin.
//
// Little endian. The file is a row of runs, each begins with a power up:
//   u8 1; i8 board version (4, 3, 2 or -1); u8 1 when the file system can be mounted; u32 milliseconds; files
//   outputs of everything before the loop
//   passes: u8 1; the inputs; the outputs
//   u8 0; files as they are at the end
// A file u8 0 in place of a power up ends the row. files: u8 count, then each: text name; u16 length; bytes. text: u8 length; bytes.
// inputs, in the order in which the device gets them:
//   u32 milliseconds, the same during the whole pass
//   u16 count of sample blocks: u8 0, u32 n, n times 3 u16 (raw values of the ADC) or u8 1, u32 n, 3 u16 (n times the same values)
//   u8 count of events: u8 kind (2 pressed, 1 released, 3 click, 4 long press, 5 turned), i32 steps
//   u16 count of bytes that came over USB, bytes (the device takes at most 8 per pass, the rest waits); u32 write space of USB
//   u8 count of bytes that came over the UART, bytes
// outputs, in the order in which they happen, until u8 0; then u8 screen that is shown; u8 screen that is asked for:
//   1 LEDs: u16 left, u16 right     2 contrast: u8
//   3 picture to the display: u8 how: 0 the same as the last one in this run; 1 and 3: 1024 bytes follow; 2: left out, because
//     it comes from memory that means something else. With 3 a part lies outside the captures, the recorder put zeros there.
//   4 file opened: text name, u8 flags (1 read, 2 write and make, 3 read, write and make), u8 1 when it worked
//   5 file read: u16 asked, u16 got  6 file written: u32 position, u16 length, bytes  7 file closed  8 to the begin of the file
//   9 formatted  10 USB block: u8 index, 768 bytes  11 UART reply: u8 length, bytes  12 restart  13 sampling stops  14 sampling starts
// Outputs after a restart, up to the end of that pass, are what the original still does before the chip is reset. Then a new run
// begins with the same files.
// Not set by the original, 0 here: in state_n the bytes 5..7, 13, 19, 25..27, 49, 55, 61..63, 73..75, 79, 93..95 and 99.
import java.io.*; import java.util.*;
public class EmuApp extends EmuSpectrum {
  static final long MAIN=0x10000458L,TASK=0x10010030L,DRAWS=0x1000053cL,RESET=0x10004f16L,SHOWN=0x2002a4f0L,ASKED=0x2002a4e4L,OPTIONS=0x20001ddcL,CP=0x200018d8L,K=0x200018e4L,TABLE=0x20072000L,AT=0x2002a4e2L;
  static final int[] SPAN={0,1,4,9,19,49,99,199,499,999,1999}, UNSET={5,6,7,13,19,25,26,27,49,55,61,62,63,73,74,75,79,93,94,95,99};
  DataOutputStream o; TreeMap<String,byte[]> files=new TreeMap<>(); Map<Long,Object[]> opened=new HashMap<>(); boolean mounted=true,restarted; int board=4,how,t; byte[] shot; int fill=0;
  // what the next pass gets
  List<int[]> samples=new ArrayList<>(),events=new ArrayList<>(); ByteArrayOutputStream usbNew=new ByteArrayOutputStream(); ArrayDeque<Byte> usb=new ArrayDeque<>(); int space=0x2000; byte[] uart={};
  // for the log
  int passes,runs,taken; int[] shots=new int[13],changed=new int[13],recs=new int[15]; long tSample; long[] tPass=new long[13];

  @Override void fp(byte[] b){ int h1=(b[0]&255)|(b[1]&255)<<8,h2=(b[2]&255)|(b[3]&255)<<8; String d="s"+((h2>>12)*2+((h1>>6)&1)),m="s"+((h2&15)*2+((h2>>5)&1));
    if((h1&0xffbf)==0xfeb9){ wf(d,(float)Math.rint(f(m))); return; } // vrintn
    if((h1&0xffbf)==0xfebb&&(h2&0xfd0)==0xa40){ wf(d,(float)Math.floor(f(m))); return; } // vrintm
    if((h1&0xffbf)==0xeebb&&(h2&0x80)!=0){ int bits=32-((h2&15)<<1|(h2>>5&1)); wf(d,(float)(r(d)/Math.pow(2,bits))); return; } // vcvt from unsigned fixed point
    super.fp(b); }
  @Override long sp(byte[] b,long pc){ if(pc==RESET){ rec(12); restarted=true; return 0x10004f3aL; } if(pc==DRAWS) outside();
    if(quick){ if(pc==GLYPH){ bits((short)r("r11"),i32(r("sp")+4),i32(r("sp")+0xc),(int)r("r5"),(int)r("r8"),i32(r("sp")+0x1c)!=0,1); return 0x1000f120L; }
      if(pc==LARGE){ bits(i32(r("sp")+0x24),(int)r("r4"),(int)r("r1"),i32(r("sp")+8),i16(r("r8")+8),r("r10")!=0,(int)r("r9")); return 0x1000ed2eL; }
      if(pc==FETCH){ fetch(); return 0x1000619cL; }
      long to=bl.getOrDefault(pc,0L),d=r("r2"); int x=(short)r("r0"),y=(short)r("r1");
      if(to==PIXEL){ pixel(x,y,d!=0?1:0); return pc+4; }
      if(to==INVERT){ for(int i=0;i<(int)d;i++) for(int k=0;k<(int)r("r3");k++) pixel(x+i,y+k,2); return pc+4; }
      if(to==IMAGE&&u8(r("sp"))==0){ bits(x,y,i32(d+4),i16(d),i16(d+2),r("r3")!=0,1); return pc+4; }
      if(to==MOVING&&u8(r("sp")+4)==0){ bits(x,y,i32(d+4)+Math.min((int)r("r3"),i16(d+10)-1)*i16(d+8),i16(d),i16(d+2),u8(r("sp"))!=0,1); return pc+4; } }
    return super.sp(b,pc); }
  // The inner loops of drawing and of reading a capture in Java, because the emulator is slow. With the argument "slow" the original's own code runs: same recording.
  static final long GLYPH=0x1000f0b6L,LARGE=0x1000ea1cL,FETCH=0x100060eaL,PIXEL=0x1000cf2cL,INVERT=0x1000db50L,IMAGE=0x1000e428L,MOVING=0x1000e6f8L; boolean quick=true;
  void pixel(int x,int y,int how){ if(x<0||x>=128||y<0||y>=64) return; long part=i32(0x2000b720L)&0xffffffffL; if(part!=0&&(x<i16(part)||y<i16(part+2)||x>=i16(part+4)||y>=i16(part+6))) return; long at=FB+y/8*128+x; int v=u8(at),m=1<<y%8; w8(at,how==0?v&~m:how==1?v|m:v^m); }
  // rows of eight pixels high, as in the font and the images
  void bits(int x,int y,int from,int wide,int high,boolean on,int size){ byte[] g=rd(from&0xffffffffL,wide*((high+7)/8)); for(int c=0;c<wide;c++) for(int i=0;i<high;i++) if((g[c+wide*(i/8)]>>i%8&1)!=0) for(int k=0;k<size*size;k++) pixel((short)(x+c*size+k/size),(short)(y+i*size+k%size),on?1:0); }
  void fetch(){ int n=i16(r("r0")+0x24)&0xffff,offset=i16(r("r4")+0x10); float phase=f("s12"),gain=Float.intBitsToFloat(i32(r("r7")+4*i16(r("r4")+0x12))); for(String[] k:new String[][]{{"r6","r2"},{"r5","r3"}}){ java.nio.ByteBuffer from=rb(r(k[0]),2*n+2); byte[] to=new byte[2*n];
      for(int i=0;i<n;i++){ int v=from.getShort(2*i),next=from.getShort(2*i+2); v=(int)Math.fma((float)(next-v),phase,(float)v); v=Math.max(-32768,Math.min(32767,(int)Math.fma((float)v,gain,(float)offset))); to[2*i]=(byte)v; to[2*i+1]=(byte)(v>>8); } wr(r(k[1])+2,to); } }
  void rec(int kind){ try{ o.write(kind); recs[kind]++; }catch(IOException x){ throw new UncheckedIOException(x); } }
  void text(String s) throws Exception { o.write(s.length()); o.writeBytes(s); }
  void files() throws Exception { o.write(files.size()); for(Map.Entry<String,byte[]> f:files.entrySet()){ text(f.getKey()); o16(o,f.getValue().length); o.write(f.getValue()); } }

  void edges() throws Exception {
    hook(TASK,()->{}); for(long at:quick?new long[]{RESET,GLYPH,LARGE,FETCH}:new long[]{RESET}){ special.put(at,new byte[4]); e.setBreakpoint(a(at)); }
    hook(0x10007450L,()->{ w32(0x20002064L,board); w32(0x2000b6f0L,0x2000206c); w8(0x20002068L,1); });
    hook(0x1000ff4cL,()->{}); hook(0x1000cd74L,()->picture()); hook(0x1000c328L,()->rec(14)); hook(0x1000c370L,()->rec(14)); hook(0x1000c3d0L,()->rec(13));
    hook(0x10007808L,()->{ rec(1); o16(o,(int)r("r0")); o16(o,(int)r("r1")); }); hook(0x1000c9e0L,()->{ rec(2); o.write((int)r("r1")); });
    // USB and UART
    hook(0x10010be0L,()->w("r0",usb.size())); hook(0x10010bf8L,()->{ byte[] b=new byte[Math.min(usb.size(),(int)r("r2"))]; for(int i=0;i<b.length;i++) b[i]=usb.poll(); wr(r("r1"),b); w("r0",b.length); });
    hook(0x10010d60L,()->w("r0",space)); hook(0x10010d20L,()->{ rec(10); if(r("r2")!=768) throw new Exception("block"); o.write((int)((r("r1")-0x2000b7c0L)/768)); o.write(rd(r("r1"),768)); }); hook(0x10010c90L,()->{});
    hook(0x1000c568L,()->{ wr(r("r1"),uart); w("r0",uart.length); uart=new byte[0]; }); hook(0x1000c54cL,()->{ rec(11); o.write((int)r("r2")); o.write(rd(r("r1"),(int)r("r2"))); });
    // littlefs
    hook(0x10016cc4L,()->w("r0",mounted?0:-84)); hook(0x10017090L,()->w("r0",0)); hook(0x10016aacL,()->{ rec(9); if(what.equals("gaps")&&num==7){ w("r0",-5); return; } files.clear(); mounted=true; w("r0",0); });
    hook(0x100170ccL,()->{ String n=str(r("r2")); int flags=(int)r("r3"); if(what.equals("gaps")&&num==3&&(flags&0x100)!=0&&FAIL.contains(n)){ rec(4); text(n); o.write(flags); o.write(0); w("r0",-28); return; } if((flags&0x100)!=0) files.putIfAbsent(n,new byte[0]); boolean ok=files.containsKey(n); rec(4); text(n); o.write(flags); o.write(ok?1:0); if(ok) opened.put(r("r1"),new Object[]{n,0}); w("r0",ok?0:-2); });
    hook(0x100170e0L,()->{ rec(7); if(opened.remove(r("r1"))==null) throw new Exception("close"); w("r0",0); });
    hook(0x1001721cL,()->{ Object[] f=opened.get(r("r1")); byte[] b=files.get(f[0]); int at=(int)f[1],n=(int)r("r3"),got=Math.min(n,b.length-at); wr(r("r2"),Arrays.copyOfRange(b,at,at+got)); f[1]=at+got; rec(5); o16(o,n); o16(o,got); w("r0",got); });
    hook(0x10017248L,()->{ Object[] f=opened.get(r("r1")); String name=(String)f[0]; int at=(int)f[1]; byte[] b=rd(r("r2"),(int)r("r3")); if(name.startsWith("state_")) for(int i:UNSET) b[i]=0;
      byte[] all=Arrays.copyOf(files.get(name),Math.max(files.get(name).length,at+b.length)); System.arraycopy(b,0,all,at,b.length); files.put(name,all); f[1]=at+b.length; rec(6); o32(o,at); o16(o,b.length); o.write(b); w("r0",b.length); });
    hook(0x100172d4L,()->{ opened.get(r("r1"))[1]=0; rec(8); w("r0",0); });
    // compared on their own in draw0 to draw3; done in Java because they take most of the time
    hook(0x1000cfb0L,()->line(0,0)); hook(0x1000d140L,()->line(i32(r("sp")+4)/2,i32(r("sp")+4))); hook(0x1000d268L,()->line(1,i32(r("sp")+4))); hook(0x1000d914L,()->fill()); }

  void picture() throws Exception { rec(3); int now=u8(SHOWN); shots[now]++; if(how==2){ o.write(2); return; } byte[] p=rd(FB,1024); if(Arrays.equals(p,shot)){ o.write(0); return; } shot=p; changed[now]++; o.write(how); o.write(p); }
  // Outside its captures the original reads other variables. Here it draws from a copy of the captures between zeros.
  void outside(){ int start=i32(0x20023cc0L); wr(TABLE,new byte[0x400]); wr(TABLE+0x400,rd(0x2000b7c0L,0x1800)); wr(TABLE+0x1c00,new byte[0x2000]); w32(0x20023cc8L,(int)TABLE+0x400+2*start); w32(0x20023cc4L,(int)TABLE+0x800+2*start);
    how=1; if(u8(SHOWN)!=2&&u8(ASKED)!=2) return; int now=i32(P+4),was=i32(P+8),width=i16(P+0x24); boolean steps=u8(P+0x2a)!=0,stopped=u8(P+0x44)==0; if(steps&&now>10||stopped&&steps&&was>10){ how=2; return; }
    int two=u8(0x2002a4eaL),last=two==0?u8(0x2002a4d7L):two==1?1:2,n=stopped?((steps?SPAN[now]:now)+1)/((steps?SPAN[was]:was)+1):1; if(n>1&&last*1024+512+width-1+n-1>=3072||Math.abs(i16(0x2002a4ccL))>(width-128)/2) how=3; }

  // runs until the USB task at the begin of the loop
  void go(long at) throws Exception { e.run(a(at),getInstructionAt(a(at)),monitor);
    while(true){ long pc=e.getExecutionAddress().getOffset(); byte[] b=special.get(pc); if(b==null) throw new Exception("after "+trace+" stopped at "+Long.toHexString(pc)+" "+e.getLastError());
      do{ if(pc==TASK) return; trace=Long.toHexString(pc)+" "+(trace.length()>60?trace.substring(0,60):trace); pc=sp(b,pc); }while((b=special.get(pc))!=null);
      w("pc",pc); e.run(monitor); } }
  void off() throws Exception { o.write(0); files(); }
  // with null the files stay as they are
  void power(int board,Map<String,byte[]> disk) throws Exception { if(runs++>0) off(); if(disk!=null){ files.clear(); files.putAll(disk); } this.board=board; restarted=false; shot=null; opened.clear(); usb.clear(); byte[] rest=new byte[0x12000]; Arrays.fill(rest,(byte)fill); wr(0x20070000L,rest); reset();
    o.write(1); o.write(board); o.write(mounted?1:0); o32(o,(int)ms); files(); w("sp",0x20082000L); go(MAIN); out(); }
  void out() throws Exception { rec(0); o.write(u8(SHOWN)); o.write(u8(ASKED)); }
  void pass() throws Exception { if(restarted){ power(board,null); return; } long t0=System.nanoTime(); passes++; o.write(1); o32(o,(int)ms);
    long[] keep=new long[25]; for(int i=0;i<8;i++) keep[i]=r("r"+(i+4)); for(int i=0;i<16;i++) keep[8+i]=r("s"+(i+16)); keep[24]=r("sp");
    o16(o,samples.size()); for(int[] s:samples){ boolean same=s.length==4; int n=same?s[0]:s.length/3; o.write(same?1:0); o32(o,n); if(same) for(int i=1;i<4;i++) o16(o,s[i]); else for(int x:s) o16(o,x); taken+=n;
      if(same) steady(n,s); else for(int i=0;i<n;i++) sample(s,3*i); } samples.clear();
    for(int i=0;i<8;i++) w("r"+(i+4),keep[i]); for(int i=0;i<16;i++) w("s"+(i+16),keep[8+i]); w("sp",keep[24]); tSample+=System.nanoTime()-t0; t0=System.nanoTime();
    events.sort(Comparator.comparingInt(v->"21345".indexOf('0'+v[0]))); o.write(events.size()); // the order in which the original looks at them
    for(int[] v:events){ o.write(v[0]); o32(o,v[1]); if(v[0]==5) w16(0x2000cfc2L,i16(0x2000cfc4L)-v[1]); else w8(0x2000b7b0L+new int[]{0,2,1,3,5}[v[0]],1); } events.clear();
    byte[] n=usbNew.toByteArray(); usbNew.reset(); o16(o,n.length); o.write(n); for(byte x:n) usb.add(x); o32(o,space); o.write(uart.length); o.write(uart);
    if(fill!=0){ byte[] rest=new byte[(int)(keep[24]-0x20078000L)]; Arrays.fill(rest,(byte)fill); wr(0x20078000L,rest); }
    w("r0",0); go(0x100004baL); out(); tPass[shown()]+=(System.nanoTime()-t0)/1000; }
  void sample(int[] v,int at) throws Exception { for(int c=0;c<3;c++) w16(0x2000b77cL+2*c,v[at+c]); call(0x10000244L); }
  // Many times the same value. While the original only adds them up, the sums of all but the first and last of a window are made here.
  void steady(int n,int[] s) throws Exception { while(n>0){ sample(s,1); n--; int now=u8(SHOWN); if(now!=10&&now!=12) continue; int k=Math.min(n,(i16(CP+10)&0xffff)-(i16(CP+8)&0xffff)-2); if(k<1) continue;
      for(int c=0;c<3;c++){ w32(K+c*0xd8+0x18,i32(K+c*0xd8+0x18)+k*(i16(0x2000b77cL+2*c)&0xffff)); if(u8(0x2000b7bcL+c)==1){ long at=0x200018b4L+12*c; int y=i32(at+8); float g=Float.intBitsToFloat(i32(at)); for(int i=0;i<k&&y!=0;i++) y=(int)((float)y*g); w32(at+8,y); } } w16(CP+8,i16(CP+8)+k); n-=k; } }

  // --- a user
  void tick(int time) throws Exception { ms=(ms+time)&0xffffffffL; pass(); }
  void ev(int kind,int steps){ if(kind!=5||steps!=0) events.add(new int[]{kind,steps}); }
  void click() throws Exception { if(R.nextInt(4)==0){ ev(2,0); tick(rnd(5,60)); } ev(1,0); ev(3,0); tick(rnd(11,60)); }
  void hold() throws Exception { ev(2,0); tick(20); ev(4,0); tick(500); ev(1,0); tick(20); }
  void turn(int n) throws Exception { ev(5,n); tick(rnd(11,60)); }
  int[] raw(){ int[] v=new int[3]; for(int c=0;c<3;c++) v[c]=Math.max(0,Math.min(4095,2048+val(c,t)/5)); t++; return v; }
  void burst(int n){ int[] s=new int[3*n]; for(int i=0;i<n;i++) System.arraycopy(raw(),0,s,3*i,3); samples.add(s); }
  int shown(){ return u8(SHOWN); }
  void need(boolean ok,String what) throws Exception { if(!ok) throw new Exception("not reached: "+what+" on screen "+shown()); }
  void menu() throws Exception { if(shown()==1){ tick(2600); tick(20); } if(shown()==11) click(); if(shown()==10){ hold(); turn(1); click(); } else if(shown()!=9) hold(); tick(30); need(shown()==9,"menu"); }
  void open(int screen) throws Exception { if(shown()==screen) return; if(shown()!=9) menu(); int at=u8(AT)+2; if(at!=screen) turn(screen-at); click(); tick(20); need(shown()==screen,"screen "+screen); }
  void item(int n) throws Exception { if(u8(MENU+0x59)!=0) click(); if(u8(MENU+0x56)!=n){ click(); turn(n-u8(MENU+0x56)); tick(rnd(20,400)); click(); } need(u8(MENU+0x56)==n&&u8(MENU+0x59)==0,"item "+n); }
  void set(int item,int by) throws Exception { item(item); turn(by); }
  byte[] settings(int... v){ byte[] b=new byte[12]; for(int i=0;i<v.length;i++) b[i==0?0:3+i]=(byte)v[i]; return b; } // version, brightness, dim, saver, fine, trigger off, width
  // a calibration file for a channel with this offset and slope
  byte[] calib(int offset,float slope){ java.nio.ByteBuffer b=java.nio.ByteBuffer.allocate(180).order(java.nio.ByteOrder.LITTLE_ENDIAN); for(int i=0;i<21;i++){ int mv=(i-10)*1000; b.putFloat(offset+mv/slope); b.putShort((short)mv); b.putShort((short)0); } b.putShort((short)offset); b.putShort((short)0); b.putFloat(slope); b.putFloat(slope*1.01f); return b.array(); }

  void on(int board,Map<String,byte[]> disk) throws Exception { power(board,disk); tick(2501); tick(20); need(shown()==9,"menu"); }
  int free(){ return Math.max(0,i32(S+0x24)-i32(S+0x40)); }
  // enough samples for something new on this screen
  void data() throws Exception { switch(shown()){ case 2: int now=i32(P+4); burst(Math.min(800,(i16(P+0x24)&0xffff)*((u8(P+0x2a)!=0?SPAN[now]:now)+1)+rnd(20,150))); break; case 3: burst(rnd(200,600)); break; case 4: burst(Math.min(1100,free()+rnd(0,9))); break; case 5: burst(rnd(20,200)); break; case 6: burst(rnd(200,600)); break; default: burst(rnd(1,20)); } }
  // a signal that suits the screen
  void signal(int screen){ newSig(9000); for(int[] g:sig){ if(screen==6||screen==3){ g[0]%=4; g[1]=rnd(2000,9000); g[2]=rnd(20,150); g[3]/=4; g[4]=0; } else if(screen==4){ g[1]=rnd(3000,9000); g[2]=rnd(3,60); } else if(screen==2){ g[0]%=4; g[1]=rnd(3000,9000); g[2]=rnd(20,120); g[3]/=2; } } }
  // Changes one thing on a measuring screen, as a user would.
  static final int[][] MOST={{1,2,2,300,250,9,250,1,3,2,2,250,2,300,3},{2,2,9,300,2,3,3,1,3},{2,2,1,1,9,1,4,2,1,1,90},{2,1,1},{2}};
  void change() throws Exception { int now=shown(),items=MOST[now-2].length,item=rnd(0,items-1),n=rnd(1,R.nextInt(3)==0?1:MOST[now-2][item]); if(now==2&&item==0&&u8(P+0x44)==0) n=1; set(item,R.nextBoolean()?n:-n);
    if(now==2&&u8(P+0x2a)!=0&&i32(P+4)>3&&R.nextInt(3)>0) set(2,2-i32(P+4)); if(now==2&&u8(P+0x2a)==0&&i32(P+4)>9) set(2,rnd(0,4)-i32(P+4)); if(now==4&&i32(S+0x28)>1024) set(7,-2); }
  void play(int steps) throws Exception { for(int k=0;k<steps;k++){ int w=R.nextInt(12); if(w<5) change(); else if(w<8) turn(rnd(1,4)*(R.nextBoolean()?1:-1)); else if(w<9){ click(); turn(rnd(-3,3)); tick(rnd(50,400)); click(); } else if(w<10){ ev(1,0); ev(3,0); ev(5,rnd(-3,3)); tick(20); if(u8(MENU+0x59)!=0) click(); } else tick(rnd(300,1500)); if(R.nextInt(3)>0) data(); tick(rnd(11,150)); tick(rnd(1,20)); }
    int far=new int[]{127,128,-129,255,32767,-32767,32768}[R.nextInt(7)]; if(shown()!=2||u8(P+0x44)!=0){ set(rnd(0,MOST[shown()-2].length-1),far); tick(20); turn(-far/2); tick(20); if(shown()==3) set(2,-30); } }
  TreeMap<String,byte[]> disk(int... v){ TreeMap<String,byte[]> d=new TreeMap<>(); if(v.length>0) d.put("settings",settings(v)); return d; }

  // --- scenarios
  void starts() throws Exception { int[][] all={{1,70,2,0,0,2,0},{1,5,0,3,1,0,1},{1,100,10,10,0,5,2},{1,0,1,1,1,3,0},{},{1,250,4,2,0,4,1},{2,33,3,3,1,1,0},{}}; int[] boards={4,2,3,-1,4,3,4,2};
    for(int i=num*4;i<num*4+4;i++){ TreeMap<String,byte[]> d=disk(all[i]); signal(2); ms=rnd(0,3000); mounted=i!=4;
      if(i==1||i==5||i==6) for(int c=0;c<3;c++) d.put("factory_"+c,calib(1950+40*c,-4.7f-.1f*c)); if(i==2||i==5) for(int c=i==5?1:0;c<(i==5?3:2);c++) d.put("calib_"+c,calib(2100-30*c,-5f+.07f*c));
      power(boards[i],d); for(int t:new int[]{5,20,400,2070,5,12,20,30}) tick(t); need(shown()==9,"menu"); open(2); for(int k=0;k<4;k++){ data(); tick(200); tick(1); } open(8); for(int k=0;k<9;k++){ turn(1); tick(100); } }
    need(num==0||recs[9]==1,"format"); }
  // number 4 is short, to compare with "slow"
  void walk() throws Exception { on(num==1?3:4,disk(1,rnd(1,100),0,0,num%2,rnd(0,5),num%3)); List<Integer> all=new ArrayList<>(List.of(2,3,4,5,6,7,8,2,3,4,6)); Collections.shuffle(all,R);
    for(int now:all){ signal(now); open(now); if(now==5) burst(4900); if(now==4&&i32(S+0x24)>256) set(7,-2); if(now==4&&free()>0) data();
      if(now<7) play(num==0?9:num==2?7:num<4?6:1); else for(int k=0;k<8;k++){ turn(rnd(-2,3)); if(now==8&&R.nextInt(3)==0&&u8(0x20001f26L)<6){ click(); turn(rnd(-3,3)); click(); } tick(rnd(20,400)); } } }
  // the settings screen
  void line(int n) throws Exception { if(u8(0x2002a4e8L)!=0) click(); turn(n-u8(0x20001f26L)); need(u8(0x20001f26L)==n,"line "+n); }
  void option(int n,int by) throws Exception { line(n); click(); turn(by); click(); }
  // the states screen: saves or loads, and says whether the original went to the saved screen
  boolean state(boolean save,int slot) throws Exception { open(7); turn(save?1:-1); tick(100); click(); int by=slot-u8(0x2002a4ecL); if(by!=0) turn(by); need(u8(0x2002a4ecL)==slot&&u8(0x2002a4edL)==1,"slot"); click(); tick(rnd(12,900)); tick(30); return shown()!=7; }
  void storage() throws Exception { signal(2); if(num==0){ // settings
      on(4,disk()); open(8); int saved=recs[6]; int[] by={-30,3,-1,1,2,1}; for(int i=0;i<6;i++) option(i,by[i]); menu(); need(recs[6]==saved+1,"saved"); open(8); menu(); need(recs[6]==saved+1,"not saved twice"); // width, trigger off and fine time work at once
      open(2); for(int k=0;k<3;k++){ data(); tick(100); tick(1); } for(int i=0;i<8;i++){ open(8); option(i%6,(i&1)==0?rnd(1,120):-rnd(1,120)); tick(500); menu(); } open(8); option(5,2); option(3,-1); option(0,90); line(6); click(); tick(30); need(shown()==10,"calibration"); menu();
      open(8); option(0,-5); power(4,null); need(u8(OPTIONS)==files.get("settings")[4],"settings"); tick(2501); tick(20); open(2); data(); tick(100); open(8); for(int i=0;i<9;i++) turn(1); return; }
    TreeMap<String,byte[]> d=disk(1,60,0,0,num==2?1:0,1,0); on(4,d);
    if(num<3){ boolean[] made=new boolean[8]; need(!state(false,3),"empty"); for(int k=0;k<8;k++){ int now=2+k%5; signal(now); open(now); for(int i=0;i<4;i++) change(); if(now==4&&k<5) set(7,-3); if(now<5) set(now==2?6:now==3?2:2,k%2==0?1:-1); data(); tick(300); tick(1); need(state(true,k),"save "+k); made[k]=true; }
      power(4,null); tick(2501); tick(20); if(num==2){ open(8); option(3,-1); } for(int k=0;k<8;k++){ need(state(false,(k*3+1)%8),"load"); for(int i=0;i<2;i++){ data(); tick(1100); tick(1); } if(shown()!=2&&k%2==0){ open(2); data(); tick(100); tick(1); } } return; }
    // states that do not fit: values outside the menus, another layout number, saved with another width or with fine time
    open(2); set(7,1); signal(2); need(state(true,0),"save"); byte[] own=files.get("state_0"); open(3); need(state(true,1),"save");
    Object[][] odd={{0,4},{0,6},{0x1c,5000},{0x1c,1999},{0x1c,2000},{0x1c,3},{0x20,192},{0x20,-192},{0x26,512},{0x26,-7},{0x0a,-32000},{0x0a,32000},{0x24,-32768},{0x54,48000},{0x54,24001},{0x54,1000},{0x50,512},{0x40,500},{0x40,12000},{0x44,31}};
    for(int i=0;i<odd.length;i+=5){ TreeMap<String,byte[]> with=disk(1,60,0,0,i/5%2,1,i/5%3); for(int k=0;k<5;k++){ byte[] b=own.clone(); int at=(int)odd[i+k][0],v=(int)odd[i+k][1]; b[at]=(byte)v; if(at<0x44) b[at+1]=(byte)(v>>8); if(at==0x54||at==0x50) b[at+1]=(byte)(v>>8); b[4]=(byte)(at<0x2c?2:at<0x4c?3:4); with.put("state_"+k,b); }
      on(4,with); for(int k=0;k<5;k++){ boolean fits=i+k>1; need(state(false,k)==fits,"load "+(i+k)); if(fits){ for(int j=0;j<2;j++){ data(); tick(1100); tick(1); } if(shown()==2){ turn(1); tick(300); } } } } }
  // the calibration screen: all three channels at this many volts for more than one average
  void volts(double v){ int x=(int)Math.round(2060-v*205); samples.add(new int[]{48000+rnd(1,900),x+3,x-20,x+41}); }
  void digits(int... d) throws Exception { for(int i=0;i<4;i++){ if(d[i]!=0){ click(); turn(d[i]); click(); } turn(1); } }
  void wizard(int channel) throws Exception { if(shown()!=10){ open(8); line(6); click(); tick(20); } need(shown()==10,"calibration"); turn(channel-1); turn(1); turn(channel-u8(0x2002a4dcL)); click(); click(); turn(1); volts(0); tick(50); click(); volts(-5); tick(50); digits(-5,0,0,0); click(); volts(8.12); tick(50); digits(8,1,2,0); int w=recs[6]; click(); need(recs[6]==w+1&&u8(0x2002a4eeL)==4,"calib_"+channel); tick(300); turn(1); }
  TreeMap<String,byte[]> all(){ TreeMap<String,byte[]> d=disk(1,40,0,0,0,1,0); for(int c=0;c<3;c++){ d.put("factory_"+c,calib(2000+30*c,-4.8f)); d.put("calib_"+c,calib(2100-30*c,-5.1f)); } d.put("state_2",new byte[100]); return d; }
  void calibration() throws Exception { newSig(9000); if(num==0){ on(4,disk(1,80,0,0,0,1,0)); for(int c:new int[]{0,2,1}){ wizard(c); click(); tick(20); need(shown()==9,"done"); } power(4,null); tick(2501); tick(20); open(5); burst(4900); tick(20); tick(20); return; }
    if(num==1){ on(3,all()); wizard(2); hold(); tick(20); need(u8(0x2000b798L)!=0,"question"); turn(1); turn(-1); click(); need(shown()==10,"not left"); hold(); turn(1); click(); tick(20); need(shown()==9,"left"); // digits at their limits, and leaving in every step
      for(int step=0;step<4;step++){ open(8); line(6); click(); tick(20); if(step>0) click(); if(step>1){ turn(1); volts(.3*step); tick(20); click(); click(); turn(step==2?3:-12); turn(-20); turn(3); click(); turn(9); turn(-1); click(); turn(rnd(-40,40)); turn(R.nextBoolean()?300:-300); click(); turn(1); } if(step>2){ volts(-9); click(); click(); turn(12); turn(-30); turn(7); click(); } tick(100); ev(2,0); ev(1,0); tick(20); menu(); } return; }
    // factory reset
    on(4,all()); open(4); set(2,1); burst(300); tick(20); open(8); option(0,20); for(int no=0;no<2;no++){ line(7); click(); tick(20); need(u8(0x2000b798L)!=0,"question"); turn(no==0?-1:1); tick(20); if(no==1) turn(-1); click(); need(!restarted&&u8(0x2000b798L)==0,"no"); } click(); hold(); turn(1); int f=recs[9]; click(); need(restarted&&recs[9]==f+1,"reset"); need(files.size()==3,"files"); pass(); tick(2501); tick(20); open(8); for(int i=0;i<9;i++) turn(1); open(5); burst(4900); tick(20); tick(20);
    // without a factory calibration
    on(2,disk(1,40,0,0,0,1,0)); open(8); line(7); click(); turn(2); click(); need(restarted&&files.isEmpty(),"empty"); pass(); tick(100); }
  static final int[] WAIT={0,10000,30000,60000,120000,300000,600000,900000,1800000,2700000,3600000};
  void idle() throws Exception { signal(2); if(num==0){ on(4,disk(1,9,1,2,0,1,0)); ms=0xffffffffL-9000; tick(0); tick(20); need(shown()==11,"saver"); click(); tick(20); // left alone for weeks, then the clock runs over while it waits
      for(int k=0;k<2;k++){ if(k==0) open(2); else menu(); data(); tick(20); tick(9999); tick(1); for(int i=0;i<12;i++) tick(k==0?11:3); need(u8(0x2002a4e6L)==0||k==1,"dark"); turn(1); need(u8(0x2002a4e6L)==9,"light"); tick(9999); tick(1); tick(12); click(); }
      for(int now:new int[]{2,4,5,8,10,7}){ if(now==10){ open(8); line(6); click(); tick(20); } else open(now); data(); tick(30000); need(shown()==now,"still "+now); tick(1); tick(11); need(shown()==11,"saver"); for(int i=0;i<(now==2?150:8);i++) tick(rnd(11,60)); if(now==2){ for(int i=0;i<20;i++) tick(rnd(1,9)); } if(now==4) turn(3); else if(now==5) hold(); else if(now==7){ ev(2,0); tick(20); } else click(); tick(20); need(shown()==now||now==5||now==7,"awake "+now+" "+shown()); if(shown()==11) click(); tick(20); }
      open(8); line(7); click(); tick(20); tick(31000); tick(20); need(shown()==11&&u8(0x2000b798L)!=0,"question"); tick(20); click(); tick(20); if(shown()==11) click(); tick(20); return; }
    if(num==1){ for(int i=0;i<=10;i++){ ms=R.nextInt()&0xffffffffL; power(4,disk(1,rnd(1,100),i,10-i,0,1,0)); need(shown()==1,"welcome"); tick(2501); tick(20); int now=rnd(2,6); open(now); long t0=ms; int[] at={WAIT[i],WAIT[10-i]}; Arrays.sort(at); long since=ms-i32(0x2000d2dcL)&0xffffffffL; for(int w:at) if(w>0) for(int by=-1;by<3;by++){ long to=w+by; if(to>since){ tick((int)(to-since)); since=to; tick(0); } } for(int j=0;j<6;j++) tick(rnd(11,99)); turn(1); tick(20); }
      return; }
    // the clock runs over during the welcome, a message, a turn of the knob and the side menu
    for(int before:new int[]{1000,2500,2520}){ ms=0x100000000L-before; power(4,disk(1,50,0,0,0,1,0)); for(int i=0;i<9;i++) tick(300); tick(20); need(shown()==9,"menu"); }
    for(int k=0;k<6;k++){ open(2); data(); tick(20); if(k<2){ open(7); turn(1); click(); ms=0x100000000L-500; } else ms=0x100000000L-(k-1)*150; if(k<2){ click(); need(shown()==7||recs[6]>0,"saved"); for(int by:new int[]{400,599,1,1,20}) tick(by); } else { if(k%2==0) click(); turn(1); for(int i=0;i<12;i++) tick(rnd(11,150)); } }
    // the end of a message to the millisecond
    for(int slot=0;slot<3;slot++){ open(7); turn(1); click(); turn(slot-u8(0x2002a4ecL)); long t0=ms+20; ev(3,0); tick(20); tick((int)(t0+999-ms)); tick(1); tick(0); tick(1); tick(11); } }
  void usbBytes(int... v){ for(int x:v) usbNew.write(x); }
  void ask(int what){ usbBytes(0xee,0xff,0xc0,0xa5,num,0,what,what>>8); }
  void usbs() throws Exception { signal(2); on(4,disk(1,50,0,0,0,1,num)); need(recs[10]==0,"block"); ask(1); tick(20); need(recs[10]==1,"first"); // before there is a capture
    open(2); for(int k=0;k<3;k++){ data(); tick(30); tick(1); } for(int round=0;round<3;round++){ int had=recs[10]; ask(1); tick(20); for(int k=1;k<8;k++){ if(round>0&&k%3==0){ data(); tick(5); } if(round==1){ space=0x2000-rnd(1,700); ask(2); tick(rnd(1,20)); int n=recs[10]; tick(3); need(recs[10]==n,"space"); space=0x2000; tick(1); } else { ask(2); tick(rnd(1,20)); } } need(recs[10]==had+8,"eight"); for(int k=0;k<round+1;k++){ ask(2); tick(20); } if(round==2) ask(1); for(int k=0;k<3;k++){ data(); tick(30); tick(1); } }
    // again from the begin halfway, two requests at once, twice the same, in pieces, not a request
    ask(1); ask(2); ask(2); tick(1); tick(1); tick(1); tick(1); ask(1); ask(1); tick(2); data(); tick(2); ask(2); byte[] whole=usbNew.toByteArray(); usbNew.reset(); usbNew.write(whole,0,5); tick(20); usbNew.write(whole,5,3); tick(20); usbBytes(1,2,3,4,5,6,1,0); tick(3); ask(3); tick(3); ask(0x101); tick(3); ask(0x102); tick(3); usbBytes(0xee,0xff,0xc0,0xa5,1,0); tick(3); usbBytes(2,0); tick(3); usbBytes(9,9,9); ask(1); tick(3); tick(3); usbBytes(0,0,0,0,0); tick(3);
    for(int k=0;k<3;k++){ data(); tick(30); tick(1); } for(int now:new int[]{3,9,8}){ if(now==9) menu(); else open(now); ask(now==3?1:2); data(); tick(20); tick(3); } open(2); set(0,-1); ask(1); tick(20); while(recs[10]%8!=3){ ask(2); tick(20); if(recs[10]>90) break; } set(0,1); data(); tick(30); for(int k=0;k<6;k++){ ask(2); tick(40); data(); } tick(20); }
  void say(int... v){ uart=new byte[v.length]; for(int i=0;i<v.length;i++) uart[i]=(byte)v[i]; }
  void point(int k){ samples.add(new int[]{48000+rnd(1,900),2050-(k-10)*203,2030-(k-10)*201,2071-(k-10)*205}); }
  void uarts() throws Exception { signal(2); on(num==1?3:4,num==1?all():disk(1,50,0,0,0,1,0)); for(int wrong:new int[]{0,1,0xa5,0xff}){ say(0xa5,0,wrong); tick(20); need(shown()==9,"wrong key"); } say(0x5a,0x12,0,1,2); tick(20); say(0xa5,3,0); tick(20); say(0xa5,0xa5,0x5a,0xa5,1); tick(20); say(4); tick(5); // point 4 without the screen
    say(0xa5,0,0x5a); tick(20); tick(20); need(shown()==12,"factory"); int fits=num==1?2:1; for(int fit=0;fit<fits;fit++){ for(int k=0;k<=20;k++){ if(fit==1&&k%4!=0) continue; int q=num==1?20-k:k; point(q); tick(rnd(1,30)); if(k%5==0){ say(0xa5); tick(3); say(1); tick(1); say(q); } else say(0xa5,1,q); tick(rnd(1,30)); } for(int far:new int[]{21,22,127,128,255}){ say(0xa5,1,far); tick(12); }
      if(num==1&&fit==1) hold(); int had=recs[6]; say(0xa5,2,fit*7); tick(20); need(recs[6]==had+3,"factory files"); tick(20); need(shown()==9,"left"); if(fit+1<fits){ say(0xa5,0,0x5a); tick(20); tick(20); need(shown()==12,"factory"); } }
    // 255 bytes in one pass: many commands, the last one cut off
    int[] many=new int[255]; say(0xa5,0,0x5a); tick(20); tick(20); for(int i=0;i<255;i++) many[i]=i%3==0?0xa5:i%3==1?1:i/3%24; if(num==1) many[100]=0xa5; point(13); tick(20); say(many); tick(20); if(num==1) say(0xa5,2); else say(0xa5,2,0,0xa5,0,0x5a,0xa5,1,3); tick(20); if(num==1){ say(0,0xa5,0,0x5a); tick(20); } tick(20); need(shown()==12,"factory"); say(0xa5,2,0); tick(20); tick(20);
    byte[] made=files.get("factory_1").clone(); power(4,null); need(Arrays.equals(made,rd(K+0xd8+0x24,180))||num==1,"factory calibration used"); tick(2501); tick(20); open(5); burst(4900); tick(20); tick(20); }

  static final List<String> FAIL=List.of("state_6","calib_1","factory_2"); String what="";
  void message(int at) throws Exception { long t0=ms+20; ev(3,0); tick(20); tick((int)(t0+at-ms)); tick(12); }
  void noisy(int k) throws Exception { for(int i=0;i<30;i++) samples.add(new int[]{rnd(700,3000),2050-(k-10)*203+rnd(0,3),2030-(k-10)*201+rnd(0,3),2071-(k-10)*205+rnd(0,3)}); }
  void look() throws Exception { int was=shown(); for(int now:new int[]{5,6,2}){ open(now); if(now==5) burst(4900); else data(); tick(20); tick(1100); tick(1); } }
  void gaps() throws Exception { signal(2);
    if(num==0){ on(4,disk(1,50,0,0,0,1,0)); open(2); set(6,1); for(int i=0;i<3;i++){ data(); tick(20); } menu(); burst(300); tick(20); open(2); data(); tick(1100); tick(1); data(); tick(20);
      for(int i=0;i<3;i++){ burst(40+30*i); tick(20); open(7); burst(77); tick(20); open(2); burst(60); tick(20); burst(200); tick(1100); tick(1); ask(1); tick(20); }
      need(state(true,3),"save"); for(int at:new int[]{999,1000,1001}){ open(7); turn(-1); click(); message(at); } for(int at:new int[]{999,1000,1001}){ open(7); turn(1); click(); message(at); }
      for(int mode:new int[]{0,1,2}){ open(2); set(0,1); set(8,-3); set(8,mode); data(); tick(20); if(mode==2){ data(); tick(20); data(); tick(20); } set(0,-1); tick(20); state(false,3); for(int i=0;i<3;i++){ data(); tick(1100); tick(1); } } open(2); set(0,1);
      open(5); set(0,2); set(1,1); open(6); turn(2); open(2); set(7,3); need(state(true,4),"save 4"); open(5); set(0,-2); set(1,-1); open(6); turn(-2); open(2); set(7,-3); need(state(false,4),"load 4"); data(); tick(1100); tick(1); look();
      space=0x1000; ask(1); tick(3); ask(3); tick(3); space=0x2000; int had=recs[10]; tick(3); need(recs[10]==had+1,"block");
      menu(); say(0xa5,3,0xa5,0,0x5a); tick(20); tick(20); need(shown()==9,"no factory");
      TreeMap<String,byte[]> d=disk(1,50,0,0,0,1,0); byte[] b=files.get("state_4").clone(); b[1]=1; d.put("state_0",b); for(int i=0;i<3;i++){ b=files.get("state_4").clone(); for(int c=0;c<3;c++){ b[8+6*c+4]=(byte)(c==i?1:0); b[44+6*c+4]=(byte)(c==(i+1)%3?1:0); b[76+c]=(byte)(c==(i+2)%3?1:0); } d.put("state_"+(i+1),b); }
      on(4,d); need(!state(false,0),"layout"); for(int i=1;i<4;i++){ need(state(false,i),"load "+i); for(int k=0;k<2;k++){ data(); tick(1100); tick(1); } set(1,-3); set(6,0); click(); turn(1); tick(20); click(); tick(20); } return; }
    if(num==1){ on(4,disk(1,60,0,0,1,1,0)); open(2); set(2,299); tick(20); need(state(true,0),"save"); set(2,-262); need(state(true,1),"save"); set(2,-17); need(state(true,2),"save"); byte[] own=files.get("state_0").clone(); TreeMap<String,byte[]> d=new TreeMap<>(files); int[] odd={1999,2000,5000,0x8001,1998}; for(int i=0;i<5;i++){ byte[] b=own.clone(); b[0x1c]=(byte)odd[i]; b[0x1d]=(byte)(odd[i]>>8); d.put("state_"+(3+i),b); }
      for(int fine=1;fine>=0;fine--){ TreeMap<String,byte[]> x=new TreeMap<>(d); x.put("settings",settings(1,60,0,0,fine,1,0)); on(4,x); for(int k=0;k<8;k++){ need(state(false,k),"load "+k); data(); tick(1100); tick(1); set(2,1); tick(1100); } } return; }
    if(num==2){ on(4,disk(1,50,0,0,0,1,0)); burst(700); tick(20); say(0xa5,0,0x5a); tick(20); tick(20); need(shown()==12,"factory"); samples.add(new int[]{23999,2100,1900,2001}); tick(20); say(0xa5,1,0); tick(20); samples.add(new int[]{1,2100,1900,2001}); tick(20); say(0xa5,1,0); tick(20);
      for(int k=0;k<=20;k++){ noisy(k); tick(20); say(0xa5,1,k); tick(20); } say(0xa5,2,0); tick(20); tick(20); need(shown()==9,"menu"); wizard(0); click(); tick(20); power(4,null); tick(2501); tick(20); open(5); burst(4900); tick(20); tick(20);
      for(int k=0;k<4;k++){ menu(); tick(400); ev(5,k%2==0?3:-3); tick(12); ev(3,0); tick(12); say(0xa5,2,0); tick(12*(k+1)); for(int i=0;i<6;i++) tick(12+20*k); tick(400); } return; }
    if(num==3){ TreeMap<String,byte[]> d=all(); d.put("factory_0",Arrays.copyOf(d.get("factory_0"),100)); d.remove("calib_0"); d.put("calib_1",Arrays.copyOf(d.get("calib_1"),174)); d.remove("calib_2"); on(4,d); look(); need(!state(true,6),"save"); tick(1100); menu(); need(state(true,5),"save 5"); tick(1100); wizard(0); click(); tick(20); try{ wizard(1); }catch(Exception x){ println("EMU "+x); } turn(1); tick(300); if(shown()==10) click(); tick(20); if(shown()==10){ hold(); turn(1); click(); tick(20); } look(); menu(); say(0xa5,2,0); tick(20); tick(20); open(8); line(7); click(); turn(1); click(); need(restarted,"reset"); pass(); tick(100); return; }
    if(num==4){ byte[] b=settings(1,60,0,0,0,1,0); b[10]=7; b[11]=9; TreeMap<String,byte[]> d=disk(); d.put("settings",b); on(4,d); open(8); menu(); open(8); option(0,5); menu(); return; }
    if(num==7){ on(4,all()); open(8); line(7); click(); turn(1); click(); println("EMU restarted "+restarted+" formats "+recs[9]+" writes "+recs[6]); pass(); tick(100); return; }
    if(num==6){ on(4,disk(1,60,0,0,1,1,0)); open(2); set(2,-300); set(2,4); need(state(true,0),"save"); byte[] b=files.get("state_0").clone(); b[0x1c]=(byte)0xcf; b[0x1d]=7; TreeMap<String,byte[]> d=new TreeMap<>(files); d.put("settings",settings(1,60,0,0,1,1,0)); d.put("state_1",b); on(4,d); open(2); need(state(false,1),"load 1"); tick(1100); tick(1); set(2,-1); tick(1100); need(state(false,0),"load 0");
      set(8,-3); set(8,1); set(12,-600); for(int i=0;i<4;i++){ burst(5000); tick(1100); tick(1); ask(1); tick(20); } set(12,256);
      for(int i=0;i<2;i++){ set(8,2); burst(5000); tick(20); burst(5000); tick(1100); tick(1); need(state(false,0),"load 0"); for(int k=0;k<2;k++){ burst(5000); tick(1100); tick(1); } set(0,1); tick(20); set(8,2); for(int k=0;k<4;k++){ burst(5000); tick(20); } menu(); open(2); need(state(true,2),"save 2"); need(state(false,2),"load 2"); for(int k=0;k<3;k++){ burst(5000); tick(1100); tick(1); } } return; }
    on(4,disk(1,50,0,0,0,1,0)); say(0xa5,2,0); tick(20); tick(20); look(); open(8); line(6); click(); tick(20); volts(2); tick(20); tick(20); }

  int num;

  // Random use for 75 seconds, so another computer makes another recording.
  void monkey() throws Exception { signal(2); int kind=num%4; on(new int[]{4,3,2,4}[kind],kind==0?disk():kind==1?all():disk(1,rnd(0,100),rnd(0,2),rnd(0,2),num/4%2,rnd(0,5),num%3)); long end=System.currentTimeMillis()+75000;
    while(System.currentTimeMillis()<end){ if(restarted){ tick(3); continue; } int s=shown(),w=R.nextInt(100); int dir=R.nextBoolean()?1:-1;
      if(s==1){ tick(rnd(100,2600)); continue; }
      if(s==12&&w<60){ say(0xa5,R.nextInt(6)==0?2:1,rnd(0,22)); tick(rnd(1,20)); if(R.nextInt(3)==0) volts(rnd(-10,10)); continue; }
      if(s==10&&w<25){ volts(rnd(-10,10)); tick(rnd(1,30)); continue; }
      if(s==4&&i32(S+0x28)>1024&&R.nextInt(3)>0){ menu(); continue; }
      if(s==9&&w<60){ turn(rnd(1,6)*dir); click(); tick(20); if(shown()>=2&&shown()<=6&&R.nextInt(3)==0) signal(shown()); continue; }
      if(w<30) turn(rnd(1,3)*dir); else if(w<37) turn(rnd(4,40)*dir); else if(w<40) turn(rnd(41,400)*dir); else if(w<58) click(); else if(w<64) hold(); else if(w<82){ data(); tick(rnd(1,40)); } else if(w<87) tick(rnd(300,1500));
      else if(w<91){ int n=rnd(2,4); boolean[] had=new boolean[6]; for(int i=0;i<n;i++){ int k=rnd(1,5); if(!had[k]) ev(k,k==5?rnd(1,5)*dir:0); had[k]=true; } tick(rnd(0,30)); }
      else if(w<93){ if(R.nextInt(3)==0) say(0xa5,0,0x5a); else say(0xa5,rnd(1,2),rnd(0,22)); tick(rnd(1,20)); }
      else if(w<95){ ask(rnd(1,2)); tick(rnd(1,20)); } else if(w<97){ tick(rnd(9000,31000)); tick(rnd(1,30)); } else if(w<98){ power(board,null); } else if(w<99){ if(ms<0xfff00000L) ms=0x100000000L-rnd(1,3000); tick(0); } else data(); } }

  void step(int mv) throws Exception { if(mv!=0) digits(mv,0,0,0); else turn(4); click(); }
  void aim() throws Exception { if(num==3){ on(4,all()); signal(4); open(4); set(7,20); burst(1100); tick(20); tick(20); set(7,20); burst(4200); tick(20); tick(20); burst(4200); tick(20); tick(20); set(7,4); tick(20); set(7,19); burst(4200); tick(20); tick(20); burst(4200); tick(20); tick(20); return; } on(num==0?3:4,num==0?all():disk(1,60,0,1,0,1,0)); signal(2);
    if(num==0){ wizard(1); click(); tick(20); // measured again with 0 V left in both later steps, so old points are used
      for(int k=0;k<3;k++){ open(8); line(6); click(); tick(20); turn(-3); turn(1); click(); click(); turn(1); volts(.5*k); tick(20); click(); volts(-3+k); tick(20); step(k==1?-3:0); volts(4-k); tick(20); step(k==2?4:0); tick(20); hold(); turn(1); click(); tick(20); open(5); burst(4900); tick(20); tick(20); menu(); }
      open(8); line(6); click(); tick(20); click(); samples.add(new int[]{10000,1800,1900,2000}); tick(20); say(0xa5,0,0x5a); tick(20); samples.add(new int[]{13990,1000,1100,1200}); tick(20); samples.add(new int[]{11,1000,1100,1200}); tick(20); say(0xa5,1,3); tick(20); samples.add(new int[]{5000,3000,1100,1200}); tick(20); say(0xa5,2,0); tick(20); tick(20); need(shown()==9,"left"); open(8); line(6); click(); tick(20); click(); tick(20); tick(20);
      hold(); need(u8(0x2000b798L)!=0,"question"); say(0xa5,0,0x5a); tick(20); tick(20); need(shown()==12,"factory"); turn(1); tick(20); click(); tick(20); tick(20); need(shown()==9,"cancelled");
      open(8); line(2); click(); hold(); tick(20); need(shown()==9,"menu"); open(3); data(); tick(30); open(8); turn(3); turn(-1); click(); turn(4); tick(300); menu(); tick(20); return; }
    if(num==1){ open(2); set(6,1); burst(300); tick(20); open(5); burst(3000); tick(20); menu(); burst(200); tick(20); open(5); burst(1900); tick(20); tick(20); open(2); burst(200); tick(20); tick(1);
      open(4); set(7,-2); data(); tick(20); tick(20); for(int n:new int[]{-1,3,-20,16,-1,17,40,-40,32,15,-16}){ set(6,n); data(); tick(20); } for(int n:new int[]{20,25,-40,33,32,19,-3}){ item(7); turn(n); } tick(20); set(7,-9); data(); tick(20); tick(20); data(); tick(20);
      set(0,-1); set(7,1); data(); tick(20); tick(20); set(7,-1); tick(20); open(7); turn(1); click(); click(); tick(20); tick(20); need(shown()==4,"saved"); data(); tick(20); set(7,1); tick(20); open(7); turn(-1); click(); click(); tick(20); tick(20); need(shown()==4,"loaded"); tick(20); set(0,1); data(); tick(20); tick(20); tick(20); set(3,1); set(5,1); data(); tick(20); set(6,-9); data(); tick(20); item(10); turn(200); turn(-100); turn(-30000); item(9); tick(1100); return; }
    // the screen saver, and what comes while it is on
    open(2); data(); tick(20); tick(1); tick(10100); tick(20); need(shown()==11,"saver"); say(0xa5,0,0x5a); tick(20); tick(20); tick(20); samples.add(new int[]{24010,1000,1100,1200}); tick(20); say(0xa5,2,0); tick(20); tick(20); tick(20);
    open(6); burst(500); tick(20); tick(10100); tick(20); need(shown()==11,"saver"); burst(500); ev(2,0); ev(5,3); tick(5); tick(20); ev(1,0); tick(20); tick(20); burst(500); tick(20); open(3); set(2,30); data(); data(); tick(20); set(2,-29); data(); tick(20); set(0,-1); data(); tick(20); set(0,1); data(); tick(20);
    open(7); turn(1); click(); turn(3); click(); tick(20); tick(20); open(7); click(); click(); tick(20); tick(20); menu(); turn(2); turn(-1); tick(400); turn(-9); tick(100); hold(); tick(10100); tick(20); tick(20); hold(); tick(20); tick(20); click(); tick(20); }

  @Override public void run() throws Exception { what=getScriptArgs()[0]; num=Integer.parseInt(getScriptArgs()[1]); String name="app_"+what+num; if(getScriptArgs().length>3){ quick=!getScriptArgs()[3].equals("slow"); if(quick) fill=Integer.decode(getScriptArgs()[3]); } boot(name); more(); edges(); long t0=System.currentTimeMillis();
    o=new DataOutputStream(new BufferedOutputStream(new FileOutputStream(getScriptArgs()[2]+"/"+name+".bin")));
    try{ switch(what){ case "start": starts(); break; case "walk": walk(); break; case "storage": storage(); break; case "calibration": calibration(); break; case "idle": idle(); break; case "usb": usbs(); break; case "uart": uarts(); break; case "gaps": gaps(); break; case "monkey": monkey(); break; case "aim": aim(); break; } off(); o.write(0); } finally{ o.close(); }
    println("EMU "+name+" runs="+runs+" passes="+passes+" samples="+taken+" pictures per screen="+Arrays.toString(shots)+" changed="+Arrays.toString(changed)+" outputs per kind="+Arrays.toString(recs)+" bytes="+o.size()+" sampling ms="+tSample/1000000+" passes per screen in us="+Arrays.toString(tPass)+" all ms="+(System.currentTimeMillis()-t0)); e.dispose(); } }
