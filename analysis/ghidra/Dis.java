import ghidra.app.script.GhidraScript; import ghidra.program.model.listing.*; import java.io.*;
public class Dis extends GhidraScript { public void run() throws Exception {
  try(PrintWriter p=new PrintWriter(getScriptArgs()[0]+"/core_asm.txt","UTF-8")){
  for(int i=1;i<getScriptArgs().length;i++){ Function f=getFunctionAt(toAddr(Long.decode(getScriptArgs()[i]))); p.println("== "+f.getName());
    InstructionIterator it=currentProgram.getListing().getInstructions(f.getBody(),true); while(it.hasNext()){Instruction n=it.next(); StringBuilder b=new StringBuilder(); for(byte x:n.getBytes()) b.append(String.format("%02x",x)); p.println(n.getAddress()+" "+b+" "+n);} } } } }
