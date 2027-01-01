// Runs our whole program, main loop and interrupts, in Ghidra's emulator with the input of a recording of EmuApp.java.
// firmware.py makes the input and compares the result. Arguments: input, output.
// The input comes through the hardware: samples by DMA and its interrupt, knob and button by the levels of their pins and the interrupts,
// UART bytes by the DMA ring, USB by a computer that asks and reads packets. Input, one thing per line:
//   start BOARD MS IMAGE       switch on, with the files of this image (256 KB)
//   pass MS USB UART SAMPLES ACTIONS... one pass of the main loop at this time. USB and UART in hexadecimal or -. SAMPLES a file position
//       and a number, like 12+500, in the input's .samples. Every other pass its samples come while the pass before it is busy.
//       Actions: u or d and milliseconds: the button is up or down for 26 ms, and now it is this late. t and number: turns of the knob
//   end IMAGE                  write the files
// Output: "pass N", then what came out: S 1 bytes (pixels to the display), S 0 bytes (commands), L a b (LEDs), U bytes (UART), P bytes (USB packet), ROM calls. "stack N" is how much was used.
import ghidra.program.model.mem.MemoryBlock; import java.io.*; import java.nio.file.*; import java.util.*;
public class EmuFirmware extends Regs {
  static final long FILES=0x143c0000L,DP=0x50100000L,STACK=0x20082000L; PrintWriter out; long base,now; int pins=0xc800,reads,want,ring,rx,dr; boolean picture,early,busyPass; byte[] blue; StringBuilder spiBytes=new StringBuilder(); int spiData=-1; boolean[] pid=new boolean[32];
  static String hex(byte[] b){ StringBuilder t=new StringBuilder(); for(byte x:b) t.append(String.format("%02x",x)); return t.toString(); }
  static byte[] bytes(String h){ if(h.equals("-")) return new byte[0]; byte[] b=new byte[h.length()/2]; for(int i=0;i<b.length;i++) b[i]=(byte)Integer.parseInt(h.substring(2*i,2*i+2),16); return b; }
  @Override void say(String s){ if(s.startsWith("ROM")||s.startsWith("RESET")||s.startsWith("EMPTY")) tell(s); } void tell(String s){ flush(); out.println(s); } void flush(){ if(spiData>=0) out.println("S "+spiData+" "+spiBytes); spiData=-1; spiBytes.setLength(0); }
  void display(String h){ int d=get(0xd0000010L)>>6&1; if((get(0xd0000010L)&0x20)!=0) tell("display not selected"); if(d!=spiData) flush(); spiData=d; spiBytes.append(h); }
  void stop(){ halted=true; e.getEmulator().setHalt(true); }
  @Override int read(long x){ long p=plain(x); if(p==0xd0000004L) return pins; if(p==0x50000104L&&++reads==want) stop(); if(p==0x400b0028L&&early){ early=false; busyPass=true; stop(); }
    if(p==0x4002827cL) return get(0x40028234L)&get(0x4002824cL); if(p==0x400b0048L) return get(0x400b003cL)&get(0x400b0040L); if(p==0x50110098L){ int s=get(0x50110050L); return ((get(0x50110058L)!=0?1<<4:0)|(s>>19&1)<<12|(s>>17&1)<<16)&get(0x50110090L); } return super.read(x); }
  @Override void write(long at,int size,int v){ long x=plain(at&~3L); int old=get(x);
    if(x==0x50110050L||x==0x50110058L||x==0x40028234L||x==0x400b003cL||x==0x50000420L||x==0x5000040cL||x==0x5000042cL){ regs.put(x,old&~v); return; }
    super.write(at,size,v); if(x==0x40080008L) display(String.format("%02x",v&255)); if(x==0x400a8084L) tell("L "+(v&0xffff)+" "+(v>>>16));
    if(x==0x50000450L&&(v&2)!=0){ picture=true; } if((at&~0x3000L)==0x500000dcL) tell("U "+hex(rd(get(0x500000c0L)&0xffffffffL,v))); }
  void handle(int n) throws Exception { long[] k=keep(); long[] s=new long[32]; for(int i=0;i<32;i++) s[i]=r("s"+i); long h=haltAt; haltAt=-1; w("sp",r("sp")-0x68); w("lr",RET|1); go(i32((get(0xe000ed08L)&0xffffffffL)+64+4*n)&0xfffffffeL); haltAt=h; halted=false; back(k); for(int i=0;i<32;i++) w("s"+i,s[i]); }
  void samples(RandomAccessFile f,String s) throws Exception { String[] p=s.split("\\+"); byte[] b=new byte[6*Integer.parseInt(p[1])]; f.seek(6*Long.parseLong(p[0])); f.readFully(b);
    for(int i=0;i<b.length;i+=6){ if((get(0x400a0000L)&8)==0) throw new Exception("not sampling"); long to=get(0x50000004L)&0xffffffffL; wr(to,Arrays.copyOfRange(b,i,i+6)); regs.put(0x5000042cL,1); handle(12); if(get(0x5000042cL)!=0) throw new Exception("not acknowledged"); wr(to,new byte[6]); } }
  void button(boolean up,long ms) throws Exception { pins=pins&~0x800|(up?0x800:0); us=ms*1000; regs.put(0x400b001cL,(int)(us-25000)); regs.put(0x400b003cL,8); handle(3); }
  void knob(int a,int b) throws Exception { int old=pins; pins=pins&~0xc000|a<<15|b<<14; int e=0; for(int i=14;i<16;i++) if(((old^pins)>>i&1)!=0) e|=((pins>>i&1)!=0?8:4)<<(i-8)*4; regs.put(0x40028234L,get(0x40028234L)|e); handle(21); if((get(0x40028234L)&e)!=0) throw new Exception("edge not cleared"); }
  void turn(int n) throws Exception { int[][] t=n>0?new int[][]{{0,1},{0,0},{1,0},{1,1}}:new int[][]{{1,0},{0,0},{0,1},{1,1}}; for(int i=Math.abs(n);i>0;i--) for(int[] p:t) knob(p[0],p[1]); }
  // The computer at the other end of USB. True if the endpoint had something to give or to take.
  byte[] token(int ep,boolean in,byte[] data) throws Exception { long c=DP+0x80+8*ep+(in?0:4); int w=get(c); if((w&0x400)==0) return null; long buffer=DP+(ep==0?0x100:get(DP+8*ep+(in?0:4))&0xffc0); int i=2*ep+(in?0:1); if((w>>13&1)!=(pid[i]?1:0)) throw new Exception("packet number of endpoint "+ep); pid[i]=!pid[i];
    byte[] got=new byte[w&0x3ff]; if(in) for(int j=0;j<got.length;j++) got[j]=(byte)(get(buffer+(j&~3))>>>8*(j&3)); else { for(int j=0;j<data.length;j++){ long x=buffer+(j&~3); int s=8*(j&3); regs.put(x,get(x)&~(255<<s)|(data[j]&255)<<s); } w=w&~0x3ff|data.length; }
    regs.put(c,in?w&~0x8400:w&~0x400|0x8000); regs.put(0x50110058L,get(0x50110058L)|1<<i); handle(14); return got; }
  void control(String h) throws Exception { byte[] q=bytes(h); for(int i=0;i<8;i+=4) regs.put(DP+i,(q[i]&255)|(q[i+1]&255)<<8|(q[i+2]&255)<<16|(q[i+3]&255)<<24); for(int i=0;i<2;i++){ regs.put(DP+0x80+4*i,get(DP+0x80+4*i)&~0xc00); pid[i]=true; } regs.put(0x50110050L,get(0x50110050L)|1<<17); handle(14);
    if((q[0]&0x80)==0){ if(token(0,true,null)==null) throw new Exception("no answer to "+h); return; } for(byte[] p;(p=token(0,true,null))!=null;){ tell("C "+hex(p)); if(p.length<64) break; } pid[1]=true; if(token(0,false,new byte[0])==null) throw new Exception("no end of "+h); }
  void plug() throws Exception { regs.put(0x50110050L,1<<19); handle(14); control("8006000100001200"); control("0005070000000000"); control("80060002000000"+"01"); control("0009010000000000"); Arrays.fill(pid,2,32,false); control("2122010000000000"); }
  void pass() throws Exception { // a program that hangs is stopped after a minute
    boolean[] late=new boolean[1]; Timer t=new Timer(true); t.schedule(new TimerTask(){ public void run(){ late[0]=true; stop(); } },60000); halted=false; go(now); t.cancel(); now=pc(); if(late[0]){ String from=""; for(long f=r("r7");f>=0x20000000L&&f<STACK-8&&from.length()<200;f=i32(f)&0xffffffffL) from+=" from "+hex(i32(f+4)); throw new Exception("hangs at "+hex(now)+from); } if(now==RET) throw new Exception("it returned"); }
  void boot(String[] p) throws Exception { regs.clear(); reads=0; want=-1; rx=0; spi=0; fifo=0; picture=early=busyPass=false; pins=0xc800; board=Integer.parseInt(p[1]); wr(0x20000000L,new byte[0x82000]);
    for(MemoryBlock m:currentProgram.getMemory().getBlocks()) if(m.isInitialized()&&!m.isOverlay()){ byte[] b=new byte[(int)m.getSize()]; m.getBytes(m.getStart(),b); if(!m.getName().equals(".data")) wr(m.getStart().getOffset(),b); else wr(address("__sidata"),b); }
    byte[] f=Files.readAllBytes(Path.of(p[3])); wr(FILES,f); blue=new byte[(int)Math.min(0x18000,STACK-address("_stack_end"))]; Arrays.fill(blue,(byte)0xa5); wr(STACK-blue.length,blue);
    w("sp",i32(base)); w("lr",RET|1); us=0; start=Long.parseLong(p[2])*1000; now=i32(base+4)&0xfffffffeL; pass(); } long start;
  void stack(){ byte[] b=rd(STACK-blue.length,blue.length); int i=0; while(i<b.length&&b[i]==(byte)0xa5) i++; out.println("stack "+(b.length-i)); }
  @Override void rom() throws Exception { super.rom(); Hook f=hooks.get(0x302L); hook(0x302,()->{ f.run(); us=start; }); Hook g=hooks.get(0x304L); hook(0x304,()->{ g.run(); halted=true; });
    hook(0x30c,()->{ byte[] b=new byte[(int)r("r1")]; Arrays.fill(b,(byte)255); change("erase",b); }); hook(0x30e,()->{ byte[] b=rd(r("r1"),(int)r("r2")),o=rd(0x14000000L+r("r0"),b.length); for(int i=0;i<b.length;i++) b[i]&=o[i]; change("program",b); }); }
  void change(String what,byte[] b) throws Exception { long at=0x14000000L+r("r0"); if(at<FILES||at+b.length>FILES+0x40000) throw new Exception("outside of the files: "+Long.toHexString(at)); wr(at,b); }
  public void run() throws Exception { began=Long.MAX_VALUE; String[] args=getScriptArgs(); out=new PrintWriter(args[1]); log=out; base=currentProgram.getMinAddress().getOffset(); load(); long t0=System.currentTimeMillis(); List<String> lines=Files.readAllLines(Path.of(args[0])); int n=0; boolean first=true,given=false;
    try(RandomAccessFile f=new RandomAccessFile(args[0]+".samples","r")){ for(int i=0;i<lines.size();i++){ String[] p=lines.get(i).split(" "); switch(p[0]){
      case "start": tell("start"); boot(p); first=true; given=false; button(true,0); break;
      case "pass": tell("pass "+n++); byte[] u=bytes(p[3]); if(!given) samples(f,p[4]); given=false;
        for(int j=5;j<p.length;j++){ int v=Integer.parseInt(p[j].substring(1)); if(p[j].charAt(0)=='t') turn(v); else button(p[j].charAt(0)=='u',Long.parseLong(p[1])+v); }
        if(!p[2].equals("-")){ byte[] b=bytes(p[2]); for(int j=0;j<b.length;j+=64) if(token(2,false,Arrays.copyOfRange(b,j,Math.min(b.length,j+64)))==null) throw new Exception("USB does not take it"); }
        ring=(int)(get(0x50000104L)&~0xffL); for(byte b:u) wr((ring&0xffffffffL)+(rx++&255),new byte[]{b}); regs.put(0x50000104L,ring|rx&255);
        us=Long.parseLong(p[1])*1000; reads=0; want=u.length+1; String[] q=i+1<lines.size()?lines.get(i+1).split(" "):p; early=n%2==0&&u.length==0&&q[0].equals("pass"); busyPass=false; pass(); if(busyPass){ samples(f,q[4]); given=true; pass(); }
        while(picture){ picture=false; long from=get(0x50000040L)&0xffffffffL; display(hex(rd(from,get(0x50000048L)))); regs.put(0x5000040cL,4); handle(10); }
        if(first){ first=false; plug(); } for(byte[] b;(b=token(2,true,null))!=null;) tell("P "+hex(b)); break;
      case "end": tell("end"); stack(); Files.write(Path.of(p[1]),rd(FILES,0x40000)); break; default: throw new Exception(lines.get(i)); } } println("FIRMWARE "+n+" passes, "+(System.currentTimeMillis()-t0)/1000+" s"); } catch(Exception x){ tell("FAILED in pass "+(n-1)+" "+x); println("FAILED in pass "+(n-1)+" "+x); throw x; } finally { out.close(); } }
}
