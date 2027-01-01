// Plays one script of knob, button, time, pictures, contrast and LEDs on the original's panel and display code, or on the
// Rust version of it (an ELF file with the entries emu_start, emu_events, emu_leds, emu_contrast and emu_send), against a model
// of the chip's registers. Writes what comes out as text, one file for each, that must be equal: panel_original.txt and panel_rust.txt.
// Lines that begin with # are notes that may differ.
// On the original it also writes panel.bin, the input and output of the decoder, the button routine and the event routine:
//   u8 1, u8 a<<1|b                              the knob's decoder
//   u8 2, u8 1 when the button is up, u32 ms     the button's routine
//   u8 3, u8 count, each u8 kind, i32 steps      the events of a pass of the main loop
//   u8 0                                         the end
// Arguments: output folder, seed, length, and "held" when the button is held at the start (then it writes panel_held.bin).
// The vectors of the tests: a 200, and h 80 held. The Rust version: -import emu -processor ARM:LE:32:v8-m -readOnly
// Left out: ADC start, board version, the alarm pool's own start.
import ghidra.app.emulator.*; import ghidra.pcode.emulate.BreakCallBack; import ghidra.pcode.pcoderaw.PcodeOpRaw; import ghidra.program.model.address.*; import ghidra.program.model.listing.*;
import java.io.*; import java.math.BigInteger; import java.util.*;
public class EmuPanel extends EmuVec {
  boolean rust; StringBuilder log=new StringBuilder(); DataOutputStream vec; final Map<Long,Integer> io=new TreeMap<>(); Map<String,Long> names=new HashMap<>(); long steps;
  void say(String s){ log.append(s).append('\n'); } void note(String s){ say("# "+s); }

  // --- the chip
  static final long SIO=0xd0000000L,BANK=0x40028000L,PADS=0x40038000L,SPI=0x40080000L,PWM=0x400a8000L,TIMER=0x400b0000L,DMA=0x50000000L,RESETS=0x40020000L,NVIC=0xe000e100L;
  int levels=0xffffffff,out,oe,rx,busy,dmaDone; long us; boolean auto; StringBuilder frame=new StringBuilder(); char kind; boolean odd;
  int reg(long a){ return io.getOrDefault(a,0); }
  int pad(int n){ return io.getOrDefault(PADS+4+4*n,0x116); }
  // edges of the knob's pins
  void pins(int now){ int was=levels; levels=now; int edges=0; for(int p=14;p<=15;p++){ int a=was>>p&1,b=now>>p&1; if(a!=b) edges|=(b==0?4:8)<<4*(p-8); } io.put(BANK+0x234,reg(BANK+0x234)|edges); }
  void time(long by){ long left=(reg(TIMER+0x1c)-us)&0xffffffffL; if(left==0) left=1L<<32; if(reg(TIMER+0x20)!=0&&left<=by){ io.put(TIMER+0x3c,reg(TIMER+0x3c)|8); io.put(TIMER+0x20,0); } us+=by; }
  void outputs(int o,int e){ int was=out&oe; out=o; int wasOe=oe; oe=e; for(int p=4;p<=6;p++) if((wasOe^oe)>>p!=0&&((wasOe^oe)>>p&1)!=0) note("pin "+p+" driven "+(oe>>p&1));
    int now=out&oe,changed=(was^now); if((changed>>4&1)!=0) say("reset "+(now>>4&1)+" at "+(us+50)/100/10.0);
    if((changed>>5&1)!=0&&(now>>5&1)!=0&&frame.length()>0){ say((kind=='d'?"pixels ":"command ")+(odd?"MIXED ":"")+frame); frame.setLength(0); odd=false; } }
  void sent(int b){ char k=(out>>6&1)!=0?'d':'c'; if(frame.length()>0&&k!=kind||(out>>5&1)!=0||(oe>>4&7)!=7) odd=true; kind=k; if(first){ first=false; say("first byte at "+(us+50)/100/10.0); regs(); } frame.append(String.format("%02x",b&255)); }
  boolean first=true;
  int load(long a){
    if(a==SIO) return 0; if(a==SIO+4) return levels; if(a>=SIO+0x100&&a<SIO+0x180) return 1;
    if(a==SPI+0xc){ int s=3|(rx>0?4:0)|(busy>0?16:0); if(busy>0) busy--; return s; } if(a==SPI+8){ if(rx>0) rx--; return 0xa5; }
    if(a==TIMER+0xc||a==TIMER+0x28){ if(auto) time(1+us%3); return (int)us; } if(a==TIMER+8||a==TIMER+0x24) return (int)(us>>32);
    if(a==BANK+0x27c) return reg(BANK+0x234)&reg(BANK+0x24c); if(a==DMA+0x40c) return dmaDone&reg(DMA+0x404);
    if(a==RESETS+8) return ~reg(RESETS); if(a>=PADS+4&&a<PADS+0xc4) return pad((int)(a-PADS-4)/4); return reg(a); }
  void store(long at,int v){
    if(at>=SIO&&at<SIO+0x1000){ switch((int)(at-SIO)){ case 0x10: outputs(v,oe); break; case 0x18: outputs(out|v,oe); break; case 0x20: outputs(out&~v,oe); break; case 0x30: outputs(out,v); break; case 0x38: outputs(out,oe|v); break; case 0x40: outputs(out,oe&~v); } return; }
    if(at>=NVIC&&at<NVIC+4){ io.put(NVIC,reg(NVIC)|v); return; }
    if(at>=0xe0000000L){ io.put(at,v); return; }
    long a=at&~0x3000L; int old=a>=PADS+4&&a<PADS+0xc4?pad((int)(a-PADS-4)/4):reg(a),how=(int)(at>>12&3); int n=how==0?v:how==1?old^v:how==2?old|v:old&~v;
    if(a==BANK+0x234){ io.put(a,old&~v); return; }
    if(a==TIMER+0x3c){ io.put(a,old&~v); return; } if(a==TIMER+0x1c){ io.put(TIMER+0x20,8); alarms++; } if(a==TIMER+0x3c+0) return;
    if(a==DMA+0x40c){ dmaDone&=~v; return; } if(a==DMA+0x450){ dma(v); return; }
    if(a>=DMA&&a<DMA+0x400&&(a&0x3f)==0x10) a-=4; // the other name of the same register
    if(a==RESETS&&(n>>18&1)!=0){ for(long x=SPI;x<SPI+0x28;x+=4) io.remove(x); rx=0; }
    if(a==SPI+8){ sent(n); rx++; busy=2; return; } if(a==SPI+0x20) return;
    io.put(a,n); }
  int alarms;
  void dma(int which){ if(which!=6) say("DMA channels "+which); long s=DMA+0x40,r=DMA+0x80; int n=reg(s+8); if(n!=reg(r+8)||reg(s+4)!=(int)SPI+8||reg(r)!=(int)SPI+8||dmaBusy) say("DMA wrong "+n); long w=reg(r+4)&0xffffffffL; if(w<0x20000000L||w>=0x20082000L) say("DMA answer to "+Long.toHexString(w));
    String c=String.format("DMA %06x %06x",reg(s+12),reg(r+12)); if(!c.equals(ctrl)) say(ctrl=c); long from=reg(s)&0xffffffffL; if(from<0x20000000L) say("DMA reads flash"); dmaFrom=from; dmaLen=n; dmaBusy=true; }
  String ctrl=""; boolean dmaBusy; long dmaFrom; int dmaLen;
  // The bytes are read at the end, so a picture that changes on its way is noticed.
  void dmaEnd() throws Exception { for(byte b:rd(dmaFrom,dmaLen)) sent(b); dmaBusy=false; dmaDone|=6; call(irq(10)); }

  // what is set up when the first byte goes out
  void regs(){ for(int p:new int[]{2,3,4,5,6,11,12,13,14,15}) say(String.format("pin %d function %d pad %03x",p,reg(BANK+4+8*p)&31,pad(p)));
    say(String.format("outputs %x",oe)); for(int i:new int[]{0,4,0x10,0x24}) say(String.format("SPI +%x %x",i,reg(SPI+i))); say(String.format("edges %x",reg(BANK+0x24c)));
    for(int i=0x78;i<=0x88;i+=4) say(String.format("PWM +%x %x",i,reg(PWM+i))); say(String.format("DMA interrupts %x, NVIC %x",reg(DMA+0x404),reg(NVIC)&~8)); note("timer interrupt "+(reg(NVIC)>>3&1)); note(String.format("priorities %08x %08x %08x",reg(0xe000e400L),reg(0xe000e408L),reg(0xe000e414L))); }

  // --- running code
  @Override void scan(AddressSetView where){ super.scan(where); InstructionIterator it=currentProgram.getListing().getInstructions(where,true);
    while(it.hasNext()){ Instruction n=it.next(); String m=n.getMnemonicString(); int c=CONDITIONS.indexOf(m.replaceAll(".*\\.(..)$","$1")); if(m.matches(".*\\...")&&c>=0) conditions.put(n.getAddress().getOffset(),c/2); if(m.equals("mcrr")||m.equals("mrs")||n.toString().equals("pop.w pc")) try{ special.put(n.getAddress().getOffset(),n.getBytes()); e.setBreakpoint(n.getAddress()); }catch(Exception x){ throw new RuntimeException(x); } } }
  // Returns and calls inside an IT block: their condition, by its number in the code.
  static final String CONDITIONS="eqnecsccmiplvsvchilsgeltgtle"; Map<Long,Integer> conditions=new HashMap<>();
  boolean met(int c){ boolean v=switch(c>>1){ case 0->flag("ZR"); case 1->flag("CY"); case 2->flag("NG"); case 3->flag("OV"); case 4->flag("CY")&&!flag("ZR"); case 5->flag("NG")==flag("OV"); default->!flag("ZR")&&flag("NG")==flag("OV"); }; return v==((c&1)==0); }
  int exception;
  @Override long sp(byte[] b,long pc){ if(hooks.containsKey(pc)) return super.sp(b,pc); if(conditions.containsKey(pc)&&!met(conditions.get(pc))) return pc+b.length; int h=(b[0]&255)|(b[1]&255)<<8,g=b.length<4?0:(b[2]&255)|(b[3]&255)<<8;
    if((h&0xfff0)==0xec40){ long pin=r("r"+(g>>12)),v=r("r"+(h&15)); int bit=1<<pin; if((g&0xff0)!=0x040) throw new RuntimeException("mcrr"); if((g&15)==0) outputs(v!=0?out|bit:out&~bit,oe); else if((g&15)==4) outputs(out,v!=0?oe|bit:oe&~bit); else throw new RuntimeException("mcrr"); return pc+4; }
    if(h==0xf3ef){ w("r"+(g>>8&15),(g&255)==5?exception:0); return pc+4; }
    if(pc==0x1000cbd0L&&!rust){ op(1); op((int)(r("r1")<<1|r("r2"))); w("r2",r("r2")|r("r1")<<1); return pc+4; }
    return super.sp(b,pc); }
  void op(int v){ try{ vec.write(v); }catch(IOException x){ throw new UncheckedIOException(x); } }
  long irq(int n){ exception=16+n; return rust?names.get(n==10?"DMA_IRQ_0":n==21?"IO_IRQ_BANK0":"TIMER0_IRQ_3"):n==10?0x1000c5f8L:n==21?0x10007868L:0x10008470L; }
  void prepare() throws Exception { rust=currentProgram.getName().startsWith("emu"); e=new EmulatorHelper(currentProgram); R=new Random(getScriptArgs()[1].hashCode()); out=0; super.out=getScriptArgs()[0];
    e.registerDefaultCallOtherCallback(new BreakCallBack(){ @Override public boolean pcodeCallback(PcodeOpRaw op){ return true; } });
    e.getEmulator().addMemoryAccessFilter(new MemoryAccessFilter(){
      boolean io(AddressSpace s,long a){ return s.isMemorySpace()&&!s.isRegisterSpace()&&(a&0xffffffffL)>=0x40000000L; }
      protected void processRead(AddressSpace s,long a,int n,byte[] b){ if(!io(s,a)) return; a&=0xffffffffL; int v=load(a&~3L)>>>8*(a&3); for(int i=0;i<n;i++) b[i]=(byte)(v>>>8*i); }
      protected void processWrite(AddressSpace s,long a,int n,byte[] b){ if(!io(s,a)) return; a&=0xffffffffL; int v=0; if(a>=0xe000e400L&&n==1){ long w=a&~3L; v=reg(w)&~(255<<8*(a&3))|(b[0]&255)<<8*(a&3); store(w,v); return; } if(n!=4) throw new RuntimeException("write of "+n+" bytes to "+Long.toHexString(a)); for(int i=0;i<4;i++) v|=(b[i]&255)<<8*i; store(a,v); } });
    e.setBreakpoint(a(RET)); special.put(RET,new byte[4]); hooks.put(RET,()->{});
    if(rust){ for(MemoryBlockRange m:blocks()) scan(m.from,m.to); for(Symbol2 s:symbols()) names.put(s.name,s.at); }
    else { data=new byte[10192]; currentProgram.getMemory().getBytes(a(0x100490b0L),data); scan(0x10000244L,0x1001ae00L); scan(0x20000110L,0x200018b0L); special.put(0x1000cbd0L,new byte[]{0x42,(byte)0xea,0x41,0x02}); e.setBreakpoint(a(0x1000cbd0L)); vec=open(getScriptArgs().length>3?"panel_held":"panel"); edges(); reset(); } }
  static class MemoryBlockRange { long from,to; } static class Symbol2 { String name; long at; }
  List<MemoryBlockRange> blocks(){ List<MemoryBlockRange> l=new ArrayList<>(); for(ghidra.program.model.mem.MemoryBlock b:currentProgram.getMemory().getBlocks()) if(b.isExecute()&&b.isInitialized()&&b.getStart().getAddressSpace().isMemorySpace()&&!b.isOverlay()){ MemoryBlockRange m=new MemoryBlockRange(); m.from=b.getStart().getOffset(); m.to=b.getEnd().getOffset(); l.add(m); } return l; }
  List<Symbol2> symbols(){ List<Symbol2> l=new ArrayList<>(); for(ghidra.program.model.symbol.Symbol s:currentProgram.getSymbolTable().getAllSymbols(false)){ if(!s.getAddress().isMemoryAddress()) continue; Symbol2 t=new Symbol2(); t.name=s.getName(); t.at=s.getAddress().getOffset()&~1L; l.add(t); } return l; }
  @Override void call(long fn,long... args) throws Exception { for(int i=0;i<args.length;i++) w("r"+i,args[i]); w("sp",0x20080000L); w("lr",RET|1); run(fn,RET); }
  void run(long at,long until) throws Exception { Instruction n=getInstructionAt(a(at)); if(n==null) throw new Exception("no code at "+Long.toHexString(at)); e.run(a(at),n,monitor);
    while(true){ long pc=e.getExecutionAddress().getOffset(); byte[] b=special.get(pc); if(b==null) throw new Exception("after "+trace+" stopped at "+Long.toHexString(pc)+" "+getInstructionContaining(a(pc))+" "+e.getLastError());
      do{ if(pc==until) return; trace=Long.toHexString(pc)+" "+(trace.length()>60?trace.substring(0,60):trace); pc=sp(b,pc); }while((b=special.get(pc))!=null); w("pc",pc); e.run(monitor); } }

  // --- the original's parts that are left out or need more than the emulator has
  static final long POOL=0x2007f000L; long repeat; List<int[]> got=new ArrayList<>(); int claimed;
  void edges() throws Exception {
    hook(0x1000c1bcL,()->{}); // ADC
    hook(0x10007e3cL,()->note("handler "+r("r0")+" at "+Long.toHexString(r("r1")))); hook(0x10008ef0L,()->w("r0",150000000)); hook(0x1000c04cL,()->w("r0",++claimed));
    hook(0x1000c1b8L,()->time(1000*r("r0")));
    hook(0x1000c194L,()->{ long ms=us/1000; if(r("lr")==0x20000127L){ op(2); op(r("r4")!=0?1:0); o32(vec,(int)ms); } w("r0",ms); });
    hook(0x10006d34L,()->{ long p=r("r0"); got.add(new int[]{u8(p+1),i32(p+8)}); if(u8(p)!=(u8(p+1)==5?1:0)) say("source"); });
    // Starts a timer. Its list is made here, as it is when the first interrupt has sorted the new one in.
    hook(0x10008b38L,()->{ long d=r("r2")|r("r3")<<32,cb=i32(r("sp")),user=i32(r("sp")+4); repeat=i32(r("sp")+8)&0xffffffffL; note("timer "+d+" us"); w32(repeat,(int)d); w32(repeat+4,(int)(d>>32)); w32(repeat+8,(int)POOL); w32(repeat+16,(int)cb); w32(repeat+20,(int)user);
      w32(i32(0x10008744L)+12,(int)POOL); w8(POOL,3); w16(POOL+2,0xffff); w16(POOL+4,0xffff); w16(POOL+8,0); w32(POOL+12,(int)TIMER); w32(POOL+20,(int)POOL+0x100); w16(POOL+0x100,0xffff); w16(POOL+0x102,1); w32(POOL+0x110,i32(0x1000874cL)); w32(POOL+0x114,(int)repeat); due(us+2000); w("r0",1); });
    special.put(0x10007568L,new byte[4]); e.setBreakpoint(a(0x10007568L)); }
  void due(long at){ w32(POOL+0x108,(int)at); w32(POOL+0x10c,(int)(at>>32)); io.put(TIMER+0x1c,(int)at); io.put(TIMER+0x20,8); io.put(TIMER+0x40,8); }

  // --- what both can do
  void begin() throws Exception { auto=rust; if(rust) call(names.get("emu_start")); else { w("sp",0x20080000L); run(0x10007450L,0x10007568L); } auto=false; note("alarm in "+(reg(TIMER+0x1c)-(int)us)); }
  void poll() throws Exception { got.clear(); if(rust){ call(names.get("emu_events"),0x20070000L); int n=(int)r("r0"); for(int i=0;i<n;i++) got.add(new int[]{i32(0x20070000L+8*i),i32(0x20070004L+8*i)}); }
    else { call(0x100076f4L); op(3); op(got.size()); for(int[] g:got){ op(g[0]); o32(vec,g[1]); } }
    if(!got.isEmpty()){ StringBuilder s=new StringBuilder("events"); for(int[] g:got) s.append(' ').append(g[0]<3?0:g[0]).append(':').append(g[1]); note(us+" us, alarm "+(reg(TIMER+0x1c)-(int)us)); say(s.toString()); polls++; } } int polls;
  void knob() throws Exception { if(load(BANK+0x27c)!=0) call(irq(21)); if(load(BANK+0x27c)!=0) say("edge left"); }
  // The clock stands still while code runs. The original needs it to go on a little: it sets no new alarm within the microsecond of the last one, also when it makes up for lost time.
  void button() throws Exception { if(((int)us-reg(TIMER+0x1c))%2000==0) us++; if((reg(TIMER+0x3c)&reg(TIMER+0x40)&8)!=0){ call(irq(3)); if(watch) poll(); } } boolean watch;
  boolean sending(){ return dmaBusy; }
  void send() throws Exception { byte[] p=new byte[1024]; R.nextBytes(p); if(R.nextInt(3)==0) Arrays.fill(p,(byte)R.nextInt(256)); boolean was=dmaBusy; say("picture"+(was?" while one is on its way":"")); long at=rust?0x20070000L:i32(0x20002070L)&0xffffffffL; wr(at,p); call(rust?names.get("emu_send"):0x100073e4L,at);
    byte[] other=new byte[1024]; R.nextBytes(other); wr(rust?at:i32(0x20002070L)&0xffffffffL,other); }
  int bright;
  void contrast(int v) throws Exception { say("contrast"); if(rust) call(names.get("emu_contrast"),v); else { call(0x100077ccL,v); call(0x100077d8L); } }

  // --- the script
  static final int[] TURN={3,1,0,2};
  void turns(int n) throws Exception { int at=0; for(int k=0;k<n;k++){ int how=R.nextInt(12),dir=R.nextBoolean()?1:3;
      int moves=how<8?4*rnd(1,3):how<10?rnd(1,7):0; int l=levels;
      if(moves==0) for(int i=rnd(1,8);i>0;i--){ pins(l&~0xc000|R.nextInt(4)<<14); if(R.nextInt(4)>0) knob(); }
      for(int i=0;i<moves;i++){ at=(at+dir)&3; for(int b=R.nextInt(3);b>0;b--){ pins(levels&~0xc000|TURN[at]<<14); knob(); pins(levels&~0xc000|TURN[(at+4-dir)&3]<<14); knob(); } pins(levels&~0xc000|TURN[at]<<14); if(how!=7||R.nextInt(3)>0) knob(); }
      if(how==11&&R.nextInt(4)==0) for(int i=0;i<80;i++){ at=(at+dir)&3; pins(levels&~0xc000|TURN[at]<<14); knob(); }
      if(R.nextInt(3)>0) poll(); } knob(); poll(); }
  void pass(int us,boolean blocked) throws Exception { while(us>0){ int d=Math.min(us,rnd(50,2100)); time(d); us-=d; if(!blocked) button(); } }
  void level(boolean up) throws Exception { for(int b=R.nextInt(4);b>0;b--){ pins(levels^0x800); pass(rnd(20,4000),false); } pins(up?levels|0x800:levels&~0x800); }
  static final int[] HELD={10,20,26,100,370,398,400,402,425,700,990,998,1000,1002,1030,2500};
  void presses(int n) throws Exception { for(int k=0;k<n;k++){ boolean slow=R.nextInt(4)==0; watch=R.nextInt(3)==0; level(false); int ms=HELD[R.nextInt(HELD.length)]+rnd(0,30); hold(ms,slow); level(true); hold(rnd(5,300),slow); if(R.nextInt(3)>0) poll(); } watch=false; poll(); }
  void hold(int ms,boolean slow) throws Exception { if(R.nextInt(6)==0){ pass(1000*rnd(20,Math.max(21,Math.min(300,ms))),true); button(); } pass(1000*ms,false); if(!slow) poll(); }
  void pictures(int n) throws Exception { for(int k=0;k<n;k++){ send(); int more=R.nextInt(3); while(dmaBusy){ if(more>0&&R.nextInt(6)==0){ send(); more--; } if(R.nextInt(12)==0) poll(); dmaEnd(); } if(R.nextInt(2)==0){ int v; do v=R.nextInt(101); while(v==bright); contrast(bright=v); }
      int x=R.nextInt(256),y=R.nextInt(256); if(rust) call(names.get("emu_leds"),x,y); else call(0x10007808L,x,y); say(String.format("LEDs %x",reg(PWM+0x84))); } }
  void clock(long at){ us=at; if(rust){ io.put(TIMER+0x1c,(int)(us+2000)); io.put(TIMER+0x20,8); } else due(us+2000); }

  // The original never comes back when it wants to send the contrast while a picture is on its way.
  void wait(int v) throws Exception { note("contrast while a picture is on its way"); send(); for(int i=0;i<3;i++) dmaEnd(); int size=log.length(); long fn=rust?names.get("emu_contrast"):0x100077d8L; if(!rust) call(0x100077ccL,v); else w("r0",v); w("sp",0x20080000L); w("lr",RET|1);
    long pc=fn; int n=0,left=13; while(pc!=RET&&n<20000){ if(n>0&&n%700==0&&dmaBusy){ String[] all={"r0","r1","r2","r3","r4","r5","r6","r7","r8","r9","r10","r11","r12","sp","lr","NG","ZR","CY","OV"}; long[] keep=new long[all.length]; for(int i=0;i<keep.length;i++) keep[i]=r(all[i]); dmaEnd(); left--; for(int i=0;i<keep.length;i++) w(all[i],keep[i]); w("pc",pc); }
      byte[] b=special.get(pc); if(b!=null){ pc=sp(b,pc); w("pc",pc); } else { w("pc",pc); if(!e.step(monitor)) throw new Exception("step "+e.getLastError()); pc=e.getExecutionAddress().getOffset(); } n++; }
    note((pc==RET?"came back":"still at "+Long.toHexString(pc))+", parts left "+left); }

  public void run() throws Exception { int n=Integer.parseInt(getScriptArgs()[2]); prepare(); long t=System.nanoTime(); us=5000; boolean held=getScriptArgs().length>3; if(held) levels&=~0x800; // a fourth argument: the button is held at the start

    try {
      begin(); println("start "+(System.nanoTime()-t)/1000000+" ms");
      hold(40,false); level(!held); hold(40,false); level(held); hold(40,false); level(true); hold(40,false);
      for(int ms:new int[]{1500,600,200}){ clock((1L<<32)*1000-300000L); level(false); hold(ms,false); level(true); hold(40,false); }
      clock((1L<<32)*1000-3000000L); presses(n/8); turns(n/2); println("keys "+(System.nanoTime()-t)/1000000);
      clock((1L<<32)*7-2500000L); presses(n/8); pictures(n/40); turns(n/2); pictures(n/40);
      println("pictures "+(System.nanoTime()-t)/1000000+" ms, polls with events "+polls);
      wait((bright+1)%100);
      if(rust){ // while the handler makes up for lost time, the clock goes on
        for(int k=0;k<40;k++){ long from=us; int was=alarms,last=reg(TIMER+0x1c); auto=true; time(rnd(1,60000)); button(); auto=false; int done=(reg(TIMER+0x1c)-last)/2000; if(alarms-was!=done||reg(TIMER+0x1c)-(int)us<=0||reg(TIMER+0x1c)-(int)us>2000) note("WRONG catching up "+done+" "+(alarms-was)+" "+(reg(TIMER+0x1c)-(int)us)); } }
    } finally { try(Writer w=new FileWriter(super.out+"/panel_"+(rust?"rust":"original")+".txt")){ w.write(log.toString()); } if(!rust){ op(0); vec.close(); } println("log "+log.length()); } }
}
