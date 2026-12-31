import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.*;
import ghidra.program.model.listing.*;
public class FindMore extends GhidraScript {
  public void run() throws Exception {
    int made=0; long[][] rng={{0x10000000L,0x1004b890L},{0x20000110L,0x200028dcL}};
    for(int pass=0;pass<4;pass++){ int before=made;
      for(long[] r:rng) for(long a=r[0];a<r[1];a+=4){ int v; try{v=getInt(toAddr(a));}catch(Exception e){continue;}
        long p=v&0xffffffffL; if((p&1)==0)continue; p&=~1L;
        if(!((p>=0x10000200L&&p<0x1001ae00L)||(p>=0x20000220L&&p<0x20001900L)))continue;
        Address t=toAddr(p); if(getFunctionContaining(t)!=null)continue;
        if(getInstructionContaining(toAddr(a))!=null)continue;
        int h=getShort(t)&0xffff; boolean pro=(h&0xfe00)==0xb400||h==0xe92d||h==0x4770||(h&0xf800)==0x4800||(h&0xf000)==0x6000||(h&0xf000)==0x7000||(h&0xf800)==0x2000||(h&0xff00)==0x4600||(h&0xff80)==0xb080;
        if(!pro)continue;
        if(getInstructionAt(t)==null) disassemble(t);
        if(getInstructionAt(t)!=null&&createFunction(t,null)!=null)made++; }
      analyzeChanges(currentProgram); if(made==before)break; }
    println("FOUND_MORE "+made);
  }
}
