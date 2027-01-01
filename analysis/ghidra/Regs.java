// Runs a program for the RP2350 in Ghidra's emulator with a model of the chip's registers, and writes down what it does with them.
// Works for the original (fw.bin) and for our own program (an imported ELF). Arguments: output file, then steps in order:
//   reset                 start as the chip does, from the vector table
//   until:ADDRESS         run on to this address (hexadecimal or the name of a function)
//   until:REG/MASK/VALUE run on until this register gets this value, all hexadecimal
//   call:ADDRESS/A/B      call a function with these arguments, hexadecimal
//   irq:N                 DMA channel 0 has written 111, 222, 333: call the handler of interrupt N. Lines "M address value size pc" are what it writes to memory
//   skip:ADDRESS          this function does nothing (for delays)
//   board:N               the board version that the one-time memory has, 4 at the start, -1 for a read error
//   us:N                  time since the start in microseconds, hexadecimal
//   fifo:N                this many values (800) wait in the ADC
//   show:ADDRESS          print the first registers of the processor and this word
//   memory:ADDRESS/N    write down N (hexadecimal) bytes of the memory
//   mark:NAME             write the values of all registers
// Output, one per line: "W address value pc" in order, "ROM name arguments", "RESET address pc" for a block that is used while it is
// in reset, "= NAME", and after it "F address value". Addresses are without the aliases for set, clear and XOR, and DMA registers without theirs.
// shortcut: of the blocks only the bits that programs wait for have a life of their own, more are needed for a program that waits for others.
import ghidra.app.emulator.MemoryAccessFilter; import ghidra.app.emulator.EmulatorHelper; import ghidra.program.model.address.*; import ghidra.program.model.listing.*; import ghidra.program.model.symbol.*;
import java.io.*; import java.util.*;
public class Regs extends EmuVec {
  PrintWriter log; TreeMap<Long,Integer> regs=new TreeMap<>(); Map<Long,String> cond=new HashMap<>(); int fifo=0,board=4,busy,same,spi; long us=0x1_0000_1234L-3,lastRead,haltAt=-1,haltReg=-1; int haltMask,haltValue; boolean halted,begun; long began=System.currentTimeMillis();
  static final long[] BLOCK={0x400a0000L,0x40068000L,0x50000000L,0x400c0000L,0x40090000L,0x40098000L,0x40028000L,0,0,0x40038000L,0,0x50200000L,0x50300000L,0x50400000L,0x40050000L,0x40058000L,0x400a8000L,0,0x40080000L,0x40088000L,0,0,0,0x400b0000L,0x400b8000L,0,0x40070000L,0x40078000L,0x50110000L};
  static final int[] DMA={0,1,2,3,3,0,1,2,3,2,0,1,3,1,2,0};
  static final String[] ROM={"SR","OA","GS","RB","IF","EX","RE","RP","FC","CX","XF","FO"};
  static boolean chip(long x){ return x>=0x40000000L&&x<0x50500000L||x>=0xd0000000L&&x<0xd0001000L||x>=0xe000e000L&&x<0xe000f000L; }
  static boolean aliased(long x){ return x<0x50100000L||x>=0x50110000L&&x<0x60000000L; }
  static long plain(long x){ if(!aliased(x)) { if(x>=0xe000e180L&&x<0xe000e200L) return x-0x80; if(x>=0xe000e280L&&x<0xe000e300L) return x-0x80; if(x>=0xd0000010L&&x<0xd0000050L) return 0xd0000010L+(x>=0xd0000030L?0x20:0)+(x&4); return x; }
    x&=~0x3000L; if(x>=0x50000000L&&x<0x50000400L) x=x&~0x3fL|DMA[(int)(x>>2&15)]*4; return x; }
  static int fresh(long x){if(x==0xe000ed08L) return 0x10000000;  long b=x&~0x7fffL; int o=(int)(x&0x7fff); if(b==0x40038000L) return o==0?0:0x116; if(b==0x40028000L&&o<0x180) return (o&4)!=0?0x1f:0; if(x==0x40020000L) return 0x1fffffff&~0x10100480; if(b==0x40010000L&&o<0x78&&o%12==4) return 0x10000;
    if(b==0x40050000L||b==0x40058000L) return o==0?1:o==4?0x2d:o==12?0x77000:0; if(x==0x5011004cL) return 0x8000; if(x==0x50110040L) return 4; if(b==0x40078000L||b==0x40070000L) return o==0x30?0x300:o==0x34?0x12:0; if(b==0x400a8000L&&o<0xf0) return o%20==4?0x10:o%20==16?0xffff:0; return 0; }
  int get(long x){ Integer v=regs.get(x); return v==null?fresh(x):v; }
  void held(long x){ if(!aliased(x)) return; for(int i=0;i<BLOCK.length;i++) if(BLOCK[i]!=0&&(get(0x40020000L)>>i&1)!=0&&x>=BLOCK[i]&&x<BLOCK[i]+0x8000) say("RESET "+hex(x)+" "+hex(pc())); }
  long pc(){ return e.getExecutionAddress().getOffset(); } static String hex(long x){ return Long.toHexString(x&0xffffffffL); } void say(String s){ log.println(s); }
  int read(long x){ x=plain(x); held(x); if(x==lastRead){ if(++same>200000) throw new RuntimeException("waits for "+hex(x)+" at "+hex(pc())); } else { lastRead=x; same=0; } int v=get(x); long b=x&~0xfffL;
    if(x==0x40020008L) return ~get(0x40020000L)&0x1fffffff; if(x==0x40048004L) return (get(0x40048000L)>>>12)==0xfab?0x80001000:0; if(x==0x40050000L||x==0x40058000L) return (get(x+4)&0x21)==0?v|0x80000000:v;
    if(b==0x40010000L&&x<0x40010078L&&(x&0xfff)%12==8){ int n=(int)(x&0xfff)/12,c=get(x-8); return n==4?1<<(c&3):n==5?1<<(c&1):1; }
    if(x==0x400a0000L) return (v&1)!=0&&(v&8)==0&&same>0?v|0x100:v&~0x100; if(x==0x400a0008L) return v|(fifo==0?0x100:0)|fifo<<16; if(x==0x400a000cL){ if(fifo==0) say("EMPTY "+hex(pc())); else fifo--; return 0x800; }
    if(x==0x400b0024L||x==0x400b0008L) return (int)(us>>32); if(x==0x400b0028L||x==0x400b000cL) return (int)us++; if(b==0x40108000L&&(x&0xfff)%12==0) return (v&1)!=0?v|2:v;
    if(x>=0x400e080cL&&x<0x400e082cL||x>=0xd0000100L&&x<0xd0000180L) return 1; if(x==0x40078018L||x==0x40070018L) return 0x90; if(x==0x40080008L&&spi>0) spi--; if(x==0x4008000cL) return spi>0?7:3; if(x==0x400e0000L) return 0x4770; if(x==0xd0000004L) return 0xc800;
    if(x<0x50000400L&&x>=0x50000000L&&(x&0xc)==12){ if(busy>0){ busy--; return v|1<<26; } return v&~(1<<26); } return v; }
  boolean handler; // writes to memory are logged too
  void write(long at,int size,int v){ long x=plain(at&~3L); held(x); int old=get(x),n,lane=(int)(at&3)*8; if(!aliased(at)){ int m=size==4?-1:((1<<8*size)-1)<<lane; v=size==4?v:old&~m|(v<<lane)&m; } else if(size==1) v=(v&255)*0x01010101; else if(size==2) v=(v&0xffff)*0x10001;
    int op=aliased(at)?(int)(at>>12&3):0; if(at>=0xe000e100L&&at<0xe000e300L) op=(at&0x80)!=0?3:2; if(at>=0xd0000010L&&at<0xd0000050L) op=new int[]{0,2,3,1}[(int)(at-0xd0000010L>>3&3)];
    n=op==0?v:op==1?old^v:op==2?old|v:old&~v; if(x>=0x5000040cL&&x<0x50000440L&&(x&12)==12) n=old&~v; if(x==0x50000464L){ busy=3; }
    say("W "+hex(x)+" "+hex(n)+" "+hex(pc())); regs.put(x,n); if(x==0x40080008L) spi++;
    if(x==0x40020000L) for(int i=0;i<BLOCK.length;i++) if(BLOCK[i]!=0&&(~old&n&1<<i)!=0) regs.subMap(BLOCK[i],BLOCK[i]+0x8000).clear();
    if(x<0x50000400L&&x>=0x50000000L&&(at&12)==12&&(get(x|12)>>17&63)==48) for(long to=get(x&~15L|4)&0xffffffffL,end=to+6;fifo>0&&to<end;to+=2,fifo--) w16(to,0x800); // old values go at once
    if(x==haltReg&&(n&haltMask)==haltValue){ halted=true; e.getEmulator().setHalt(true); } }

  static String name(String n){ return n.equals("r14")?"lr":n.equals("r13")?"sp":n; } @Override long r(String n){ return super.r(name(n)); } @Override void w(String n,long v){ super.w(name(n),v); }
  void model(){ for(long[] m:new long[][]{{0x40000000L,0x160000},{0x50000000L,0x4000},{0x50100000L,0x14000},{0xd0000000L,0x1000},{0xe000e000L,0x1000},{0,0x1000},{0x2007e000L,0x4000}}) e.writeMemory(a(m[0]),new byte[(int)m[1]]);
    wr(0x13,new byte[]{2}); wr(0x16,new byte[]{1,2});
    e.getEmulator().addMemoryAccessFilter(new MemoryAccessFilter(){
      protected void processRead(AddressSpace s,long x,int n,byte[] b){ if(!s.isMemorySpace()||!chip(x)) return; int v=read(x&~3L)>>>(x&3)*8; for(int i=0;i<n;i++) b[i]=(byte)(v>>8*i); }
      protected void processWrite(AddressSpace s,long x,int n,byte[] b){ if(handler&&s.isMemorySpace()&&x>=0x20000000L&&x<r("sp")-256){ long v=0; for(int i=0;i<n;i++) v|=(b[i]&255L)<<8*i; say("M "+hex(x)+" "+hex(v)+" "+n+" "+hex(pc())); } if(!s.isMemorySpace()||!chip(x)) return; int v=0; for(int i=0;i<n;i++) v|=(b[i]&255)<<8*i; write(x,n,v); } }); }
  void rom() throws Exception { hook(0x200,()->{ String c=""+(char)(r("r0")&255)+(char)(r("r0")>>8&255); int i=Arrays.asList(ROM).indexOf(c); if(i<0) throw new Exception("ROM "+c); w("r0",0x301+2*i); });
    for(int i=0;i<ROM.length;i++){ String c=ROM[i]; hook(0x300+2*i,()->{ say("ROM "+c+" "+hex(c.equals("OA")||c.equals("GS")?0:r("r0"))+" "+hex(r("r1"))+" "+hex(r("r2"))); long to=r("r0"),row=r("r2"); w("r0",0);
      if(c.equals("OA")){ if(board<0){ w("r0",-3); return; } byte[] t=new byte[32]; if(row==0x2010fL){ t[0]=7; t[1]=0x20; } else if(row==0x20120L) System.arraycopy(("EDUSCP"+board+"junk").getBytes(),0,t,0,11); wr(to,t); }
      if(c.equals("GS")){ wr(to,new byte[]{(byte)r("r2"),0,0,0,1,0,0,0,2,0,0,0,3,0,0,0}); w("r0",4); } }); } }
  // Conditions of instructions that run here and not in the emulator.
  static final java.util.regex.Pattern IF=java.util.regex.Pattern.compile("^(?:bl|blx|bx|pop|ldr|ldm\\w*|vcvt[rmnpa]?|vfn?m[as]|vrint.|[su]sat|vmaxnm|vminnm)(?:\\.\\w+)*?\\.?(eq|ne|cs|cc|mi|pl|vs|vc|hi|ls|ge|lt|gt|le)(?:\\..*)?$");
  @Override void scan(AddressSetView where){ super.scan(where); for(Instruction n:currentProgram.getListing().getInstructions(where,true)){ java.util.regex.Matcher m=IF.matcher(n.getMnemonicString()); long x=n.getAddress().getOffset(); if(m.matches()&&n.getMnemonicString().matches("bl\\.?..")) bl.put(x,n.getFlows()[0].getOffset()&~1L); if((bl.containsKey(x)||n.getFlowType().isComputed()||n.getFlowType().isTerminal())&&!special.containsKey(x)&&(bl.containsKey(x)||!n.getMnemonicString().startsWith("b"))){ try{ special.put(x,Arrays.copyOf(n.getBytes(),4)); e.setBreakpoint(a(x)); }catch(Exception y){ throw new RuntimeException(y); } } if(m.matches()&&special.containsKey(x)) cond.put(x,m.group(1)); } }
  boolean when(String c){ boolean n=flag("NG"),z=flag("ZR"),k=flag("CY"),v=flag("OV"); switch(c){ case "eq":return z; case "ne":return !z; case "cs":return k; case "cc":return !k; case "mi":return n; case "pl":return !n; case "vs":return v; case "vc":return !v; case "hi":return k&&!z; case "ls":return !k||z; case "ge":return n==v; case "lt":return n!=v; case "gt":return !z&&n==v; default:return z||n!=v; } }
  @Override void fp(byte[] b){ int h1=(b[0]&255)|(b[1]&255)<<8,h2=(b[2]&255)|(b[3]&255)<<8; String d="s"+((h2>>12)*2+((h1>>6)&1)),m="s"+((h2&15)*2+((h2>>5)&1));
    if((h1&0xffbf)==0xfeb9){ wf(d,(float)Math.rint(f(m))); return; } if((h1&0xffbf)==0xfebb&&(h2&0xfd0)==0xa40){ wf(d,(float)Math.floor(f(m))); return; } // vrintn, vrintm
    if((h1&0xffbf)==0xeebb&&(h2&0x80)!=0){ int bits=32-((h2&15)<<1|(h2>>5&1)); wf(d,(float)(r(d)/Math.pow(2,bits))); return; } // vcvt from unsigned fixed point
    if((h1&0xffbf)==0xeeba&&(h2&0x80)!=0){ int bits=32-((h2&15)<<1|(h2>>5&1)); wf(d,(float)((int)r(d)/Math.pow(2,bits))); return; } // and from signed
    super.fp(b); }
  long next(byte[] b,long pc){ String c=cond.get(pc); if(c!=null&&!when(c)) return pc+getInstructionAt(a(pc)).getLength(); Long s=extra(b,pc); if(s!=null) return s;
    long to=sp(b,pc); return to>=0x2007e000L&&to<0x20082000L&&i16(to)==0x4770?r("lr")&~1L:to; } // the chip's own code to read the flash, copied to the stack: here it does nothing
  // What the emulator does not know.
  Long extra(byte[] b,long pc){ if(hooks.containsKey(pc)) return null; int h=(b[0]&255)|(b[1]&255)<<8,g=b.length>3?(b[2]&255)|(b[3]&255)<<8:0;
    if((h&0xff87)==0x4687) return r("r"+(h>>3&15))&~1L; // mov pc
    if((h&0xffe8)==0xb660||(h&0xff0f)==0xbf00) return pc+2; // cps, hints
    if((h&0xffe0)==0xe8c0&&(g&0xf80)==0xf80||(h&0xffe0)==0xe8c0&&(g&0xfc0)==0xf40){ long x=r("r"+(h&15)); String t="r"+(g>>12); int k=(g&0x30)==0x20?0xaf:(g&0x30)==0?0x8f:0x9f; if((h&16)==0&&(g&15)!=15) w("r"+(g&15),0); // load and store in order, exclusive ones always succeed
      if((h&16)!=0) w(t,chip(x)?read(x):k==0xaf?i32(x):k==0x8f?u8(x):i16(x)&0xffff); else if(chip(x)) write(x,k==0xaf?4:k==0x8f?1:2,(int)r(t)); else if(k==0xaf) w32(x,(int)r(t)); else if(k==0x8f) w8(x,(int)r(t)); else w16(x,(int)r(t)); return pc+4; }
    if(h==0xf3bf&&(g&0xff00)==0x8f00) return pc+4; // barriers
    if(h==0xf3ef&&(g&0xf000)==0x8000){ w("r"+(g>>8&15),0); return pc+4; } if((h&0xfff0)==0xf380&&g>>14==2) return pc+4; // special registers, not usat
    if((h&0xfff0)==0xe840&&(g&0xf000)==0xf000&&(g&255)==0){ w("r"+(g>>8&15),0x00600000); return pc+4; } // tt: secure
    if((h&0xfff0)==0xec40&&(g&0xf00)==0){ if((g&0xf0)!=0x40||(g&0xb)!=0) throw new RuntimeException("gpio "+hex(g)); int pin=(int)r("r"+(g>>12)),on=(int)r("r"+(h&15))&1; long x=(g&15)==4?0xd0000030L:0xd0000010L; write(x,4,get(x)&~(1<<pin)|on<<pin); return pc+4; } // mcrr to the pins
    if((h&0xff00)==0xfe00&&(g&0xf00)==0x400||(h&0xff00)==0xee00&&(g&0xf00)==0x400||(h&0xfff0)==0xec50||(h&0xff00)==0xfc00) return pc+4; // arithmetic for double, not used here
    return null; }
  // Code that the listing does not have yet, because it stops at instructions that this version of the processor does not have.
  void known(long pc) throws Exception { if(pc<0x10000000L||getInstructionAt(a(pc))!=null) return; ghidra.app.cmd.disassemble.ArmDisassembleCommand c=new ghidra.app.cmd.disassemble.ArmDisassembleCommand(a(pc),null,true); c.applyTo(currentProgram,monitor); if(c.getDisassembledAddressSet()!=null) scan(c.getDisassembledAddressSet()); }
  // runs until it returns to RET, comes to haltAt, or a register halts it
  void go(long pc) throws Exception { halted=false; for(boolean first=true;;first=false){ known(pc); boolean ours=special.containsKey(pc);
      if(ours){ trace=hex(pc)+" "+(trace.length()>90?trace.substring(0,90):trace); w("pc",pc); pc=next(special.get(pc),pc); }
      else if(!begun){ begun=true; e.run(a(pc),getInstructionAt(a(pc)),monitor); pc=pc(); }
      else { w("pc",pc); e.run(monitor); pc=pc(); }
      if(halted||pc==haltAt||pc==RET){ w("pc",pc); return; } if(monitor.isCancelled()||System.currentTimeMillis()-began>90000) throw new Exception("took too long at "+hex(pc)); if(ours) continue;
      known(pc); if(special.containsKey(pc)) continue;
      byte[] x=Arrays.copyOf(rd(pc,4),4); Instruction n=getInstructionAt(a(pc)); String error=e.getLastError(); if(error==null) { if(n!=null) continue; error="no instruction"; }
      long[] k=keep(); if(extra(x,pc)==null&&!odd(x)) throw new Exception("after "+trace+" cannot do "+hex(pc)+" "+n+" "+error); back(k); special.put(pc,x); e.setBreakpoint(a(pc)); if(n!=null){ java.util.regex.Matcher m=IF.matcher(n.getMnemonicString()); if(m.matches()) cond.put(pc,m.group(1)); } } }
  boolean odd(byte[] x){ int h=(x[0]&255)|(x[1]&255)<<8; return (h&0xfe00)==0xfe00||(h&0xff00)==0xee00||(h&0xff50)==0xf300||(h&0xff00)==0x4700||h==0xf85d; }
  long address(String s){ if(s.matches("[0-9a-f]{1,8}")) return Long.parseLong(s,16); for(Symbol y:currentProgram.getSymbolTable().getSymbols(s)) return y.getAddress().getOffset()&~1L; throw new RuntimeException("no "+s); }
  long[] keep(){ long[] k=new long[17]; for(int i=0;i<13;i++) k[i]=r("r"+i); k[13]=r("sp"); k[14]=r("lr"); k[15]=pc(); k[16]=(flag("NG")?8:0)|(flag("ZR")?4:0)|(flag("CY")?2:0)|(flag("OV")?1:0); return k; }
  void back(long[] k){ for(int i=0;i<13;i++) w("r"+i,k[i]); w("sp",k[13]); w("lr",k[14]); w("pc",k[15]); w("NG",k[16]>>3&1); w("ZR",k[16]>>2&1); w("CY",k[16]>>1&1); w("OV",k[16]&1); }
  void load() throws Exception { e=new EmulatorHelper(currentProgram); for(ghidra.program.model.mem.MemoryBlock m:currentProgram.getMemory().getBlocks()) if(m.isInitialized()&&!m.isOverlay()) scan(m.getStart().getOffset(),m.getEnd().getOffset());
    special.put(RET,new byte[4]); e.setBreakpoint(a(RET)); model(); rom(); 
    if(!currentProgram.getSymbolTable().getSymbols("__sidata").hasNext()) return; long to=address("__sdata"),from=address("__sidata"); int n=(int)(address("__edata")-to); byte[] d=new byte[n]; currentProgram.getMemory().getBytes(a(to),d); wr(from,d); }
  public void run() throws Exception { String[] steps=getScriptArgs(); log=new PrintWriter(steps[0]); load(); long now=0; try { for(int i=1;i<steps.length;i++){ String[] s=steps[i].split(":"); String v=s.length>1?s[1]:""; println(steps[i]); haltAt=-1; haltReg=-1; switch(s[0]){
      case "reset": long t=currentProgram.getMinAddress().getOffset(); w("sp",i32(t)); w("lr",RET|1); now=i32(t+4)&0xfffffffeL; break;
      case "until": if(v.contains("/")){ String[] p=v.split("/"); haltReg=Long.parseLong(p[0],16); haltMask=(int)Long.parseLong(p[1],16); haltValue=(int)Long.parseLong(p[2],16); } else { haltAt=address(v); if(!special.containsKey(haltAt)){ special.put(haltAt,rd(haltAt,4)); e.setBreakpoint(a(haltAt)); } } go(now); now=pc(); if(now==RET) throw new Exception("it returned"); break;
      case "call": { long[] k=keep(); String[] p=v.split("/"); for(int j=1;j<p.length;j++) w("r"+(j-1),Long.parseLong(p[j],16)); w("lr",RET|1); go(address(p[0])); say("RETURNS "+hex(r("r0"))); back(k); break; }
      case "irq": { long[] k=keep(); int n=Integer.parseInt(v); regs.put(0x5000042cL,1); wr(get(0x50000004L)&0xffffffffL,new byte[]{0x11,1,0x22,2,0x33,3}); w("lr",RET|1); handler=true; go(i32((get(0xe000ed08L)&0xffffffffL)+64+4*n)&0xfffffffeL); handler=false; back(k); break; }
      case "skip": hook(address(v),()->us+=1000); break;
      case "board": board=Integer.parseInt(v); break; case "us": us=Long.parseLong(v,16); break; case "fifo": fifo=Integer.parseInt(v); break;
      case "show": println("r0 "+hex(r("r0"))+" r1 "+hex(r("r1"))+" r2 "+hex(r("r2"))+" r3 "+hex(r("r3"))+" r4 "+hex(r("r4"))+" "+hex(i32(Long.parseLong(v,16)))); break;
      case "memory": { String[] p=v.split("/"); StringBuilder m=new StringBuilder("MEMORY "); for(byte b:rd(address(p[0]),Integer.parseInt(p[1],16))) m.append(String.format("%02x",b)); say(m.toString()); break; }
      case "mark": say("= "+v); for(Map.Entry<Long,Integer> x:regs.entrySet()) say("F "+hex(x.getKey())+" "+hex(x.getValue())); break;
      default: throw new Exception(steps[i]); } } } finally { log.close(); } }
}
