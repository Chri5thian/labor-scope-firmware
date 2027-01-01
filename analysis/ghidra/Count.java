// Counts the instructions of a picture and of a sample, in measure.elf (our program) or in fw.bin (the original), with the same use of both.
// Argument: output file. Columns: what, screen, instructions, flash lines that the cache misses, cycles.
// Cycles are estimated on the high side: load 2, several registers 1 each more, division 12, VDIV and VSQRT 15, VFMA 3, a jump 3 more,
// and MISS for each 8 bytes that come from the flash. The cache is the chip's: 16 KB, two ways, lines of 8 bytes.
// In the original, printf and double arithmetic run in Java, so its numbers are too low by that.
import ghidra.app.emulator.MemoryAccessFilter; import ghidra.program.model.address.*; import ghidra.program.model.listing.*; import java.util.*;
public class Count extends Regs {
  static final int MISS=100; static final long LOOP=0x10010030L; boolean ours,count; long n,cycles,misses,at; long[][] ways=new long[1024][2]; Map<Long,Integer> cost=new HashMap<>(); int t;
  void line(long x){ if(x<0x10000000L||x>=0x14000000L) return; long tag=x>>3; long[] w=ways[(int)(tag&1023)]; if(w[0]==tag) return; if(w[1]!=tag) misses++; w[1]=w[0]; w[0]=tag; }
  int price(long pc) throws Exception { Instruction i=getInstructionAt(a(pc)); String s=i==null?"ldr":i.toString(),m=s.split(" ")[0]; if(m.matches("(v?ldm|v?stm|v?push|v?pop).*")||s.contains("{")&&!m.startsWith("vmov")) return 1+(i==null?4:registers(s)); if(m.startsWith("vdiv")||m.startsWith("vsqrt")) return 15; if(m.startsWith("vfm")||m.startsWith("vfn")||m.startsWith("vml")) return 3; if(m.startsWith("udiv")||m.startsWith("sdiv")) return 12; return m.startsWith("ldr")||m.startsWith("str")||m.startsWith("vldr")||m.startsWith("vstr")||m.startsWith("lda")?m.startsWith("ldrd")||m.startsWith("strd")?3:2:1; }
  int registers(String s){ int c=0; for(String r:s.substring(s.indexOf('{')+1).split("[ ,}]+")) if(r.length()>1) c++; return Math.max(c,1); }
  @Override void go(long pc) throws Exception { if(!count){ super.go(pc); return; } boolean first=true; long old=pc; while(true){ known(pc); at=pc; n++; Integer k=cost.get(pc); if(k==null) cost.put(pc,k=price(pc)); cycles+=k; line(pc); line(pc+2);
      int size=getInstructionAt(a(pc))==null?4:getInstructionAt(a(pc)).getLength(); old=pc; byte[] b=special.get(pc); if(b!=null){ w("pc",pc); pc=next(b,pc); } else { w("pc",pc); e.step(monitor); pc=pc(); String error=e.getLastError();
        if(error!=null){ byte[] x=rd(old,4); w("pc",old); Long to=extra(x,old); if(to==null&&!odd(x)) throw new Exception("cannot do "+hex(old)+" "+getInstructionAt(a(old))+" "+error); special.put(old,x); Instruction i=getInstructionAt(a(old)); if(i!=null){ java.util.regex.Matcher m=IF.matcher(i.getMnemonicString()); if(m.matches()) cond.put(old,m.group(1)); } pc=to!=null?to:next(x,old); } }
      if(pc!=old+size) cycles+=3; if(pc==RET||pc==haltAt){ w("pc",pc); return; } if((n&0xfffff)==0&&monitor.isCancelled()) throw new Exception("stopped"); } }
  void door(String f,long... args) throws Exception { long[] k=keep(); long[] fs=new long[32]; for(int i=0;i<32;i++) fs[i]=r("s"+i); for(int i=0;i<args.length;i++) w("r"+i,args[i]); w("lr",RET|1); haltAt=-1; go(address(f)); got=r("r0"); back(k); for(int i=0;i<32;i++) w("s"+i,fs[i]); } long got;
  void sample() throws Exception { int[] v=new int[3]; for(int c=0;c<3;c++) v[c]=(int)(2048+1300*Math.sin(t*(.13+.05*c)+c)+200*Math.sin(t*1.7)); t++; if(ours) door("m_sample",v[0],v[1],v[2]); else { for(int c=0;c<3;c++) w16(0x2000b77cL+2*c,v[c]); door("10000244"); } }
  int screen() throws Exception { if(!ours) return u8(0x2002a4f0L); boolean c=count; count=false; door("m_screen"); count=c; return (int)got; }
  void zero(){ n=cycles=misses=0; } void tell(String what,int per) throws Exception { say(String.format("%-34s %2d %8d %6d %9d",what,screen(),n/per,misses/per,(cycles+misses*MISS)/per)); log.flush(); }
  long most; String when="";
  // one pass of the main loop, with a picture
  void pass(int time,int kind,int steps) throws Exception { ms+=time; if(ours){ door("m_update"); if(kind>0){ if(kind!=5) door("m_event",0,0,ms); door("m_event",kind,steps,ms); } door("m_frame",ms); return; }
    if(kind==3||kind==4){ w8(0x2000b7b0L+(kind==3?3:5),1); } else if(kind==5) w16(0x2000cfc2L,i16(0x2000cfc4L)-steps); haltAt=LOOP; go(LOOP); }
  void picture(String what,int time,int kind,int steps) throws Exception { zero(); count=true; pass(time,kind,steps); count=false; tell(what,1); }
  void samples(int k) throws Exception { for(int i=0;i<k;i++) sample(); }
  void priced(int k) throws Exception { zero(); count=true; samples(k); count=false; tell("sample, mean of "+k,k); long top=0; for(int i=0;i<40;i++){ zero(); count=true; sample(); count=false; top=Math.max(top,cycles+misses*MISS); } say("sample, most of 40: "+top); }
  void open(int to) throws Exception { if(screen()!=9) pass(20,4,0); pass(20,0,0); if(screen()!=9) throw new Exception("menu "+screen()); pass(20,5,-20); pass(20,5,to-2); pass(20,3,0); pass(20,0,0); if(screen()!=to) throw new Exception("screen "+screen()); }
  void item(int i,int steps) throws Exception { pass(20,3,0); pass(20,5,-20); if(i>0) pass(20,5,i); pass(400,3,0); pass(400,0,0); pass(20,5,steps); pass(1500,0,0); pass(400,0,0); }
  // the side menu on its way in, over the picture
  void menu(String what) throws Exception { pass(20,3,0); pass(20,5,2); picture(what+", menu",150,0,0); pass(400,3,0); pass(400,0,0); pass(20,0,0); }
  public void run() throws Exception { began=Long.MAX_VALUE; ours=!currentProgram.getName().startsWith("fw"); log=new java.io.PrintWriter(getScriptArgs()[0]); load(); w("sp",i32(0x10000000L)); w("lr",RET|1); long now=i32(0x10000004L)&0xfffffffeL;
    e.getEmulator().addMemoryAccessFilter(new MemoryAccessFilter(){ protected void processRead(AddressSpace s,long x,int k,byte[] b){ if(count&&s.isMemorySpace()&&(x<at||x>at+32)) line(x); } protected void processWrite(AddressSpace s,long x,int k,byte[] b){} });
    haltAt=ours?address("main"):0x10000458L; super.go(now); now=pc(); ms=100;
    if(ours) door("m_start",ms); else { hook(0x1000c194L,()->w("r0",ms)); hook(LOOP,()->{}); hook(0x10007450L,()->{ w32(0x20002064L,4); w32(0x2000b6f0L,0x2000206c); w8(0x20002068L,1); }); for(long f:new long[]{0x1000ff4cL,0x1000cd74L,0x1000c328L,0x1000c370L,0x1000c3d0L,0x10007808L,0x1000c9e0L,0x10010c90L,0x100170e0L}) hook(f,()->{});
      for(long f:new long[]{0x10010be0L,0x10010bf8L,0x1000c568L,0x10016cc4L,0x10017090L,0x10016aacL,0x10017248L,0x1001721cL,0x100172d4L}) hook(f,()->w("r0",0)); hook(0x10010d60L,()->w("r0",0x2000)); hook(0x100170ccL,()->w("r0",-2)); hook(0x1000bb8cL,()->snprintf()); hook(0x100189c4L,()->snprintf());
      hook(0x2000146cL,()->{ long v=Double.doubleToRawLongBits(Float.intBitsToFloat((int)r("r0"))); w("r0",v); w("r1",v>>>32); }); hook(0x100092e8L,()->{ long v=Double.doubleToRawLongBits(Double.longBitsToDouble(r("r0")|r("r1")<<32)*Double.longBitsToDouble(r("r2")|r("r3")<<32)); w("r0",v); w("r1",v>>>32); }); hook(0x100093d0L,()->w("r0",Float.floatToRawIntBits((float)Double.longBitsToDouble(r("r0")|r("r1")<<32))));
      haltAt=LOOP; super.go(now); }
    pass(20,0,0); picture("welcome",20,0,0); pass(2600,0,0); pass(20,0,0); picture("menu",20,0,0); priced(50);
    open(2); samples(1500); picture("scope, 512 wide",20,0,0); samples(1500); pass(400,0,0); picture("scope, again",20,0,0); priced(400); samples(1500); menu("scope");
    open(3); samples(1500); pass(400,0,0); picture("lissajous",20,0,0); priced(400); menu("lissajous");
    open(4); item(7,9); samples(4200); picture("spectrum 4096, calculated",20,0,0); picture("spectrum 4096, no new block",20,0,0); samples(4200); menu("spectrum 4096, calculated"); priced(600); item(3,1); item(5,1); samples(4200); picture("spectrum 4096, dB and log",20,0,0); picture("same, no new block",20,0,0);
    open(5); samples(200); picture("voltmeter",20,0,0); priced(400);
    open(6); samples(600); picture("tuner",20,0,0); priced(400); log.close(); }
}
