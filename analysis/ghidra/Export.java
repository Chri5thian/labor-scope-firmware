import ghidra.app.script.GhidraScript;
import ghidra.app.decompiler.*;
import ghidra.program.model.listing.*;
import java.io.*; import java.util.*; import java.util.concurrent.*;
public class Export extends GhidraScript {
  public void run() throws Exception {
    String out=getScriptArgs()[0];
    List<Function> fs=new ArrayList<>(); for(Function f:currentProgram.getFunctionManager().getFunctions(true)) fs.add(f);
    int n=Math.min(6,Runtime.getRuntime().availableProcessors()/2); String[] res=new String[fs.size()];
    ExecutorService ex=Executors.newFixedThreadPool(n); 
    for(int t=0;t<n;t++){final int k=t; ex.submit(()->{ DecompInterface d=new DecompInterface(); DecompileOptions o=new DecompileOptions(); o.grabFromProgram(currentProgram); d.setOptions(o); d.openProgram(currentProgram);
      for(int i=k;i<fs.size();i+=n){ try{ DecompileResults r=d.decompileFunction(fs.get(i),40,monitor); res[i]=r.decompileCompleted()?r.getDecompiledFunction().getC():"/* FAILED "+r.getErrorMessage()+" */"; }catch(Throwable e){res[i]="/* "+e+" */";} } d.dispose(); });}
    ex.shutdown(); ex.awaitTermination(8,TimeUnit.MINUTES);
    try(PrintWriter c=new PrintWriter(out+"/decompiled.c","UTF-8"); PrintWriter x=new PrintWriter(out+"/functions.tsv","UTF-8")){
      for(int i=0;i<fs.size();i++){Function f=fs.get(i);
        List<String> cal=new ArrayList<>(); for(Function g:f.getCalledFunctions(monitor)) cal.add(g.getName());
        x.println(f.getEntryPoint()+"\t"+f.getName()+"\t"+f.getBody().getNumAddresses()+"\t"+f.getCallingFunctions(monitor).size()+"\t"+String.join(",",cal));
        c.println("// ==== "+f.getEntryPoint()+" "+f.getName()+" size="+f.getBody().getNumAddresses()+"\n"+res[i]);}}
    println("EXPORTED "+fs.size());
  }
}
