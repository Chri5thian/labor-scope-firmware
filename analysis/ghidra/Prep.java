import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.*;
import ghidra.program.model.mem.*;
import ghidra.program.model.lang.*;
import java.math.BigInteger;
public class Prep extends GhidraScript {
  public void run() throws Exception {
    Memory m=currentProgram.getMemory();
    byte[] b=new byte[10192]; m.getBytes(toAddr(0x100490b0L),b);
    MemoryBlock r=m.createInitializedBlock("ram_data",toAddr(0x20000110L),new java.io.ByteArrayInputStream(b),b.length,monitor,false);
    r.setPermissions(true,true,true);
    MemoryBlock v=m.createUninitializedBlock("ram_vectors",toAddr(0x20000000L),0x110,false); v.setPermissions(true,true,false);
    MemoryBlock s=m.createUninitializedBlock("bss",toAddr(0x200028e0L),0x82000-0x28e0,false); s.setPermissions(true,true,false);
    long[][] p={{0x40000000L,0x200000},{0x50000000L,0x700000},{0xd0000000L,0x40000},{0xe0000000L,0x100000}};
    for(long[] x:p){MemoryBlock q=m.createUninitializedBlock("mmio_"+Long.toHexString(x[0]),toAddr(x[0]),x[1],false);q.setPermissions(true,true,false);q.setVolatile(true);}
    m.getBlock(toAddr(0x10000000L)).setPermissions(true,false,true);
    Register t=currentProgram.getRegister("TMode");
    currentProgram.getProgramContext().setValue(t,toAddr(0x10000000L),toAddr(0x1004b893L),BigInteger.ONE);
    currentProgram.getProgramContext().setValue(t,toAddr(0x20000110L),toAddr(0x200028dfL),BigInteger.ONE);
    java.util.HashSet<Long> es=new java.util.HashSet<>();
    for(int i=1;i<68;i++){long a=getInt(toAddr(0x10000000L+4*i))&0xffffffffL; if((a&1)==1&&a<0x1004b894L)es.add(a&~1L);}
    es.add(0x10000458L);es.add(0x1000bc48L);es.add(0x1000bc40L);
    for(long a:es){disassemble(toAddr(a)); createFunction(toAddr(a),a==0x10000458L?"main":null);}
  }
}
