import ghidra.app.script.GhidraScript; import ghidra.program.model.listing.*; import ghidra.program.model.address.*;
public class DisRange extends GhidraScript { public void run() throws Exception { String[] s=getScriptArgs(); for(int i=0;i+1<s.length;i+=2){ println("== "+s[i]);
  InstructionIterator it=currentProgram.getListing().getInstructions(new AddressSet(toAddr(Long.decode(s[i])),toAddr(Long.decode(s[i+1]))),true); while(it.hasNext()){Instruction n=it.next(); println("I "+n.getAddress()+" "+n);} } } }
