// Runs the original's functions that erase and write the flash, and `change_in_ram` of the Rust version, and compares what
// they do in which order: calls of the ROM with arguments, writes to the cache and to the QMI, and the code that they run to
// read the flash again. Argument: a file with the machine code of `change_in_ram`.
import ghidra.program.model.address.*; import ghidra.program.model.listing.*; import java.util.*;
public class EmuFlash extends EmuVec {
  static final long ROM=0x1000,CODE=0x20060000L,WHAT=0x20068000L,BOOT=0x400e0000L,QMI=0x400d0000L; static final String[] NAMES={"IF","EX","RE","RP","FC"};
  List<String> log; byte[] boot=new byte[256];
  // What was written since the last call, without the RAM.
  void writes(){ StringBuilder t=new StringBuilder(); for(AddressRange g:e.getTrackedMemoryWriteSet()){ long p=g.getMinAddress().getOffset(),n=g.getLength(); if(g.getAddressSpace().equals(a(0).getAddressSpace())&&p>>>24!=0x20) for(long x=p;x<p+n;x+=p>>>28==4?4:1) t.append(" ").append(Long.toHexString(x)).append("=").append(p>>>28==4?Integer.toHexString(i32(x)):""+u8(x)); } if(t.length()>0) log.add("writes"+t); e.enableMemoryWriteTracking(false); e.enableMemoryWriteTracking(true); }
  void barrier(){ writes(); log.add("barrier"); }
  void spoil(int v){ for(int x=0x10;x<0x34;x+=4) w32(QMI+x,v*0x1010101+x); }
  void again(long at){ writes(); log.add("read again "+Arrays.equals(boot,rd(at,256))); }
  List<String> go(Runnable1 f) throws Exception { log=new ArrayList<>(); spoil(1); e.enableMemoryWriteTracking(false); e.enableMemoryWriteTracking(true); f.run(); writes(); StringBuilder t=new StringBuilder("qmi"); for(int x=0x10;x<0x34;x+=4) t.append(" ").append(Integer.toHexString(i32(QMI+x))); log.add(t.toString()); return log; }
  interface Runnable1 { void run() throws Exception; }
  public void run() throws Exception { boot("flash"); R.nextBytes(boot); wr(BOOT,boot); w16(0x16,(int)ROM|1); w32(0x1180,0); w32(0x1184,0x1180); w16(0x1180,0); w32(0x1188,0x1180);
    InstructionIterator it=currentProgram.getListing().getInstructions(new AddressSet(a(0x20000300L),a(0x20000523L)),true); while(it.hasNext()){ Instruction n=it.next(); String m=n.getMnemonicString(); if(m.equals("tt")||m.startsWith("dsb")||m.startsWith("isb")){ long pc=n.getAddress().getOffset(); int d=m.equals("tt")?n.getBytes()[3]&15:-1; hooks.put(pc,()->{}); special.put(pc,new byte[4]); tt.put(pc,d); e.setBreakpoint(n.getAddress()); } }
    hook(ROM,()->{ int c=(int)r("r0"); String s=""+(char)(c&255)+(char)(c>>8); if(s.equals("FD")){ w("r0",0x1188); return; } int i=Arrays.asList(NAMES).indexOf(s); if(i<0||r("r1")!=4) throw new Exception("looks for "+s+" "+r("r1")); w("r0",0x1011+0x10*i); });
    for(int i=0;i<5;i++){ int k=i; hook(0x1010+0x10*i,()->{ writes(); log.add(NAMES[k]+(k==2||k==3?" "+Long.toHexString(r("r0"))+" "+Long.toHexString(r("r1"))+" "+Long.toHexString(r("r2"))+(k==2?" "+Long.toHexString(r("r3")&255):""):"")); spoil(k+2); w("r1",0xbad); w("r2",0xbad); w("r3",0xbad); w("r12",0xbad); writesOff(); }); }
    hook(0x2000af54L,()->again(0x2000af54L)); hook(WHAT+20,()->again(WHAT+20));
    wr(CODE,java.nio.file.Files.readAllBytes(java.nio.file.Path.of(getScriptArgs()[0]))); for(int i=0;i<5;i++) w32(WHAT+4*i,0x1011+0x10*i); wr(WHAT+20,boot);
    // `change_in_ram` was not in the program, so find its calls and returns here.
    byte[] code=java.nio.file.Files.readAllBytes(java.nio.file.Path.of(getScriptArgs()[0])); for(int i=0;i<code.length;){ int h=(code[i]&255)|(code[i+1]&255)<<8; boolean wide=h>>>11>=0x1d; if((h&0xff80)==0x4780||(h&0xff00)==0xbd00||h==0xe8bd&&(code[i+3]&0x80)!=0||h==0xf3bf){ special.put(CODE+i,Arrays.copyOfRange(code,i,i+4)); e.setBreakpoint(a(CODE+i)); } i+=wide?4:2; }
    for(boolean erase:new boolean[]{true,false}) { long at=0x3c1000; List<String> first=go(()->{ if(erase) call(0x20000394L,at,0x1000); else call(0x20000444L,at,0x20070000L,0x300); }), ours=go(()->call(CODE,WHAT,at,erase?0x1000:0x300,erase?0:0x20070000L));
      for(String s:first) println("  original "+(s.length()>300?s.substring(0,120)+" ... "+s.substring(s.length()-60)+" "+s.split(" ").length:s)); for(int i=0;i<ours.size();i++) if(i>=first.size()||!ours.get(i).equals(first.get(i))) println("  ours     "+(ours.get(i).length()>300?ours.get(i).substring(0,120)+" "+ours.get(i).split(" ").length:ours.get(i))); println((erase?"erase ":"write ")+(first.equals(ours)?"the same":"DIFFERENT")); } }
  Map<Long,Integer> tt=new HashMap<>(); void writesOff(){ e.enableMemoryWriteTracking(false); e.enableMemoryWriteTracking(true); }
  @Override long sp(byte[] b,long pc){ Integer d=tt.get(pc); if(d!=null){ if(d<0) barrier(); else w("r"+d,1<<22); return pc+4; } int h=(b[0]&255)|(b[1]&255)<<8; if(pc>=CODE&&pc<WHAT){ if(h==0xf3bf){ barrier(); return pc+4; } if((h&0xff80)==0x4780){ w("lr",(pc+2)|1); return r("r"+(h>>3&15))&~1L; } } return super.sp(b,pc); }
}
