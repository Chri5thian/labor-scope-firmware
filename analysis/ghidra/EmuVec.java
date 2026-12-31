// Runs the original firmware functions in Ghidra's emulator and records inputs with results.
import ghidra.app.script.GhidraScript; import ghidra.app.emulator.EmulatorHelper; import ghidra.program.model.address.*; import ghidra.program.model.listing.*;
import java.io.*; import java.math.BigInteger; import java.nio.*; import java.util.*;
public class EmuVec extends GhidraScript {
  EmulatorHelper e; Random R; byte[] data; Map<Long,byte[]> special=new HashMap<>(); String out; long calls=0;
  Map<Long,Long> bl=new HashMap<>(); String trace="";
  static final long RET=0x10000100L;
  Address a(long x){return toAddr(x);}
  long r(String n){return e.readRegister(n).longValue()&0xffffffffL;} void w(String n,long v){e.writeRegister(n,BigInteger.valueOf(v&0xffffffffL));}
  float f(String n){return Float.intBitsToFloat((int)r(n));} void wf(String n,float v){w(n,Float.floatToRawIntBits(v)&0xffffffffL);}
  byte[] rd(long x,int n){return e.readMemory(a(x),n);} ByteBuffer rb(long x,int n){return ByteBuffer.wrap(rd(x,n)).order(ByteOrder.LITTLE_ENDIAN);}
  void wr(long x,byte[] b){e.writeMemory(a(x),b);}
  void w8(long x,int v){wr(x,new byte[]{(byte)v});} void w16(long x,int v){wr(x,new byte[]{(byte)v,(byte)(v>>8)});}
  void w32(long x,int v){wr(x,ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN).putInt(v).array());} void wfl(long x,float v){w32(x,Float.floatToRawIntBits(v));}
  int i16(long x){return rb(x,2).getShort();} int u8(long x){return rd(x,1)[0]&0xff;} int i32(long x){return rb(x,4).getInt();}
  boolean flag(String n){return r(n)!=0;}
  // --- shared base for scripts that extend this class: call boot(seed), then call(address, args...)
  interface Hook { void run() throws Exception; }
  Map<Long,Hook> hooks=new HashMap<>(); long ms=0; // ms: what the firmware reads as milliseconds
  void hook(long at,Hook h) throws Exception { hooks.put(at,h); special.put(at,new byte[4]); e.setBreakpoint(a(at)); }
  int word(int k){ return k<4?(int)r("r"+k):i32(r("sp")+4*(k-4)); }
  String str(long p){ StringBuilder t=new StringBuilder(); for(int c;(c=u8(p))!=0;p++) t.append((char)c); return t.toString(); }
  // printf with the firmware's argument layout; decimals rounded exactly, ties to even
  String format(String f,int k){ StringBuilder t=new StringBuilder(); java.util.regex.Matcher m=java.util.regex.Pattern.compile("%([+0-]*)(\\d*)(?:\\.(\\d+))?([dsfcu%])").matcher(f); int at=0;
    while(m.find()){ t.append(f,at,m.start()); at=m.end(); String v; char c=m.group(4).charAt(0);
      if(c=='%'){ t.append('%'); continue; } if(c=='s') v=str(word(k++)&0xffffffffL); else if(c=='d') v=Integer.toString(word(k++)); else if(c=='u') v=Long.toString(word(k++)&0xffffffffL); else if(c=='c') v=""+(char)word(k++);
      else { k+=k&1; double x=Double.longBitsToDouble((word(k)&0xffffffffL)|((long)word(k+1)<<32)); k+=2; int p=m.group(3)==null?6:Integer.parseInt(m.group(3));
        v=Double.isNaN(x)?"nan":Double.isInfinite(x)?(x<0?"-inf":"inf"):new java.math.BigDecimal(x).abs().setScale(p,java.math.RoundingMode.HALF_EVEN).toPlainString(); if(Double.doubleToRawLongBits(x)<0&&!v.startsWith("-")&&!v.equals("nan")) v="-"+v; }
      if(m.group(1).contains("+")&&!v.startsWith("-")) v="+"+v; int w=m.group(2).isEmpty()?0:Integer.parseInt(m.group(2)); boolean z=m.group(1).contains("0")&&"dfu".indexOf(c)>=0;
      while(v.length()<w) v=m.group(1).contains("-")?v+" ":z?(("+-".indexOf(v.charAt(0))>=0)?v.charAt(0)+"0"+v.substring(1):"0"+v):" "+v; t.append(v); }
    if(f.indexOf('%',at)>=0) throw new RuntimeException("format "+f); return t.append(f.substring(at)).toString(); }
  void snprintf(){ String v=format(str(r("r2")),3); int n=(int)r("r1"); long p=r("r0"); byte[] b=new byte[Math.min(v.length(),n-1)+1]; for(int i=0;i<b.length-1;i++) b[i]=(byte)v.charAt(i); wr(p,b); w("r0",v.length()); }
  void boot(String seed) throws Exception { e=new EmulatorHelper(currentProgram); R=new Random(seed.hashCode()); data=new byte[10192]; currentProgram.getMemory().getBytes(a(0x100490b0L),data);
    scan(0x10000244L,0x1001ae00L); scan(0x20000110L,0x200018b0L);
    byte[] code=new byte[0x1ac00]; currentProgram.getMemory().getBytes(a(0x10000200L),code); // returns that Ghidra did not disassemble
    for(int i=0;i<code.length-1;i+=2) if(code[i]==0x70&&code[i+1]==0x47&&getInstructionContaining(a(0x10000200L+i))==null){ special.put(0x10000200L+i,new byte[]{0x70,0x47,0,0}); e.setBreakpoint(a(0x10000200L+i)); }
    hook(0x1000c194L,()->w("r0",ms)); hook(0x1000bb8cL,()->snprintf()); hook(0x100189c4L,()->snprintf());
    hook(0x1001a840L,()->w("r0",str(r("r0")).length())); hook(0x1001a754L,()->wr(r("r0"),rd(r("r1"),(int)r("r2"))));
    hook(0x10019df4L,()->{ byte[] b=new byte[(int)r("r2")]; Arrays.fill(b,(byte)r("r1")); wr(r("r0"),b); });
    hook(0x10019e9cL,()->{ long p=r("r0"); int c=(int)r("r1")&255; while(u8(p)!=c&&u8(p)!=0)p++; w("r0",u8(p)==c?p:0); });
    hook(0x10019fb8L,()->{ long p=r("r0"),q=r("r1"); int n=(int)r("r2"); byte[] b=new byte[n]; for(int i=0;i<n&&u8(q+i)!=0;i++) b[i]=(byte)u8(q+i); wr(p,b); });
    hook(0x2000146cL,()->{ long v=Double.doubleToRawLongBits(Float.intBitsToFloat((int)r("r0"))); w("r0",v); w("r1",v>>>32); }); // float to double
    reset(); w32(0x2000b6f0L,0x2000206c); }
  // returns the next address
  long sp(byte[] b,long pc){ int h=(b[0]&255)|(b[1]&255)<<8;
    if(hooks.containsKey(pc)){ long back=r("lr")&~1L; try{hooks.get(pc).run();}catch(Exception x){throw new RuntimeException(x);} return back; }
    if(bl.containsKey(pc)){ w("lr",(pc+4)|1); return bl.get(pc); }
    if(h==0xe8df){ long i=r("r"+(b[2]&15)); return pc+4+2*((b[2]&16)!=0?(i16(pc+4+2*i)&0xffff):u8(pc+4+i)); }
    if(pc==0x1001a840L){ long p=r("r0"); int n=0; while(u8(p+n)!=0)n++; w("r0",n); return r("lr")&~1L; } // strlen
    if(pc==0x1000c194L){ w("r0",0); return r("lr")&~1L; } // milliseconds
    if(pc==0x1000bb8cL){ if(u8(r("r2"))!=37||u8(r("r2")+1)!=100||u8(r("r2")+2)!=0) throw new RuntimeException("format"); byte[] t=(Integer.toString((int)r("r3"))+"\0").getBytes(); wr(r("r0"),t); w("r0",t.length-1); return r("lr")&~1L; } // snprintf "%d"
    if((h&0xff80)==0x4700) return r((h>>3&15)==14?"lr":"r"+(h>>3&15))&~1L;
    if((h&0xff80)==0x4780){ long t=r("r"+(h>>3&15)); w("lr",(pc+2)|1); return t&~1L; }
    if((h&0xff00)==0xbd00) return pop((h&0xff)|0x8000);
    if(h==0xe8bd) return pop((b[2]&255)|(b[3]&255)<<8);
    if(h==0xf85d) return pop(0x8000);
    if((h&0xff7f)==0xf85f){ int g=(b[2]&255)|(b[3]&255)<<8; if(g>>12==15) return i32(((pc+4)&~3L)+((h&0x80)!=0?1:-1)*(g&0xfff))&0xfffffffeL; }
    if((h&0xfff0)==0xf850){ int g=(b[2]&255)|(b[3]&255)<<8; if((g&0xffc0)==0xf000) return i32(r("r"+(h&15))+(r("r"+(g&15))<<(g>>4&3)))&0xfffffffeL; }
    fp(b); return pc+4; }
  long pop(int list){ long s=r("sp"),next=0; for(int i=0;i<16;i++) if((list>>i&1)!=0){ long v=i32(s)&0xffffffffL; s+=4; if(i==15) next=v&~1L; else w(i==14?"lr":"r"+i,v); } w("sp",s); return next; }
  void fp(byte[] b){ int h1=(b[0]&255)|(b[1]&255)<<8,h2=(b[2]&255)|(b[3]&255)<<8;
    String d="s"+((h2>>12)*2+((h1>>6)&1)), n="s"+((h1&15)*2+((h2>>7)&1)), m="s"+((h2&15)*2+((h2>>5)&1));
    if((h1&0xff80)==0xfe00){ int c=(h1>>4)&3; boolean N=flag("NG"),V=flag("OV"),Z=flag("ZR"),t=c==0?Z:c==1?V:c==2?N==V:(!Z&&N==V); w(d,t?r(n):r(m)); return; }
    if((h1&0xffb0)==0xeea0){ float x=f(n); if((h2&0x40)!=0)x=-x; wf(d,Math.fma(x,f(m),f(d))); return; }
    if((h1&0xffb8)==0xeeb8){ int o=h1&7; boolean s=(h2&0x80)!=0;
      if(o==0){ long v=r(m); wf(d,s?(float)(int)v:(float)v); return; }
      if(o==5&&s){ w(d,(int)f(m)); return; }
      if(o==4&&s){ double v=f(m); w(d,v!=v||v<=0?0:v>=4294967295.0?0xffffffffL:(long)v); return; } }
    if((h1&0xff50)==0xf300){ boolean uns=(h1&0x80)!=0; int rn=h1&15,rdn=(h2>>8)&15,sh=((h2>>10)&0x1c)|((h2>>6)&3),sat=h2&31; int v=(int)r("r"+rn); v=(h1&0x20)!=0?v>>sh:v<<sh;
      long lo=uns?0:-(1L<<sat),hi=uns?(1L<<sat)-1:(1L<<sat)-1; w("r"+rdn,Math.max(lo,Math.min(hi,(long)v))); return; }
    throw new RuntimeException("special "+Integer.toHexString(h1)+" "+Integer.toHexString(h2)); }
  void scan(long fn){ scan((getFunctionAt(a(fn))!=null?getFunctionAt(a(fn)).getBody():new AddressSet(a(fn),a(fn+0x23)))); }
  void scan(long lo,long hi){ scan(new AddressSet(a(lo),a(hi))); }
  void scan(AddressSetView where){ InstructionIterator it=currentProgram.getListing().getInstructions(where,true);
    while(it.hasNext()){Instruction n=it.next(); if(n.getAddress().getOffset()==0) continue; String m=n.getMnemonicString(); if(m.equals("bl")) bl.put(n.getAddress().getOffset(),n.getFlows()[0].getOffset()&~1L); if(m.equals("bl")||m.startsWith("tb")||m.startsWith("vcvt")||m.startsWith("vfm")||m.startsWith("cdp2")||m.startsWith("ssat")||m.startsWith("usat")||m.equals("bx")||m.equals("blx")||((m.startsWith("pop")||m.startsWith("ldr")||m.startsWith("ldm"))&&n.toString().contains("pc")&&n.toString().matches(".*(\\{.*pc\\}| pc,\\[.*)"))){ try{special.put(n.getAddress().getOffset(),n.getBytes()); e.setBreakpoint(n.getAddress());}catch(Exception x){throw new RuntimeException(x);} } } }
  void call(long fn,long... args) throws Exception { calls++; for(int i=0;i<args.length;i++) if(i<4) w("r"+i,args[i]); else w32(0x20080000L+4*(i-4),(int)args[i]); w("sp",0x20080000L); w("lr",RET|1);
    boolean ok=e.run(a(fn),getInstructionAt(a(fn)),monitor);
    while(true){ long pc=e.getExecutionAddress().getOffset(); byte[] b=special.get(pc); if(b==null) throw new Exception("after "+trace+" stopped at "+Long.toHexString(pc)+" "+e.getLastError());
      do{ trace=Long.toHexString(pc)+" "+(trace.length()>60?trace.substring(0,60):trace); pc=sp(b,pc); }while((b=special.get(pc))!=null);
      if(pc==RET) return; w("pc",pc); ok=e.run(monitor); } }
  void reset(){ wr(0x20000110L,data); wr(0x200028e0L,new byte[0x2002a500-0x200028e0]); }
  DataOutputStream open(String n) throws Exception { return new DataOutputStream(new BufferedOutputStream(new FileOutputStream(out+"/"+n+".bin"))); }
  void o16(DataOutputStream o,int v) throws Exception{o.write(v);o.write(v>>8);} void o32(DataOutputStream o,int v) throws Exception{o16(o,v);o16(o,v>>16);}
  int rnd(int lo,int hi){return lo+R.nextInt(hi-lo+1);}
  // test signal: shape, amplitude, period, offset, noise
  int[][] sig=new int[3][]; void newSig(int maxAmp){ for(int i=0;i<3;i++) sig[i]=new int[]{rnd(0,4),rnd(0,3)==0?rnd(0,300):rnd(100,maxAmp),rnd(3,600),rnd(-2000,2000),rnd(0,2)*rnd(0,200),rnd(0,1000)}; }
  int val(int c,int t){ int[] s=sig[c]; double p=((t+s[5])%(double)s[2])/s[2],v; switch(s[0]){case 0:v=Math.sin(2*Math.PI*p);break;case 1:v=2*p-1;break;case 2:v=p<.5?1:-1;break;case 3:v=1-4*Math.abs(p-.5);break;default:v=0;}
    int x=(int)(v*s[1])+s[3]+(s[4]==0?0:rnd(-s[4],s[4])); if(quant>0) x=Math.round((float)x/quant)*quant; return Math.max(-32768,Math.min(32767,x)); }
  int quant=0,force=0; // steps, so that values hit limits exactly; forced roll/shrink
  int[] frame(int t){ return new int[]{val(0,t),val(1,t),val(2,t)}; }
  static final long BUF=0x20070000L;
  void put(int[] v){ byte[] b=new byte[6]; for(int i=0;i<3;i++){b[2*i]=(byte)v[i];b[2*i+1]=(byte)(v[i]>>8);} wr(BUF,b); }

  static final long P=0x20001c2cL,C=0x20001c74L; boolean roll,starts; int width,mode;
  void config(DataOutputStream o) throws Exception { boolean pre=R.nextInt(3)>0; roll=R.nextInt(5)==0; int time=pre?rnd(0,2):rnd(0,5),rf=500; if(roll){time=pre?rnd(1,2):rnd(1,4);rf=1;}
    width=new int[]{128,128,128,256,512}[R.nextInt(5)]; if(force>0){pre=true;roll=true;time=1;rf=1;width=force==1?512:128;} int src=R.nextInt(3),edge=R.nextInt(3); mode=R.nextInt(3); int lvl=sig[src][3]+rnd(-1,1)*rnd(0,1500),hy=rnd(0,3)==0?rnd(0,400):50,pt=!starts&&rnd(0,2)==0?rnd(0,width):width/2;
    if(quant>0){ lvl=Math.round((float)sig[src][3]/quant)*quant+rnd(-2,2)*quant; hy=rnd(0,2)*quant; } if(force>0) mode=0;
    w32(P+4,time); w16(P+0x24,width); w16(P+0x28,rf); w8(P+0x2a,pre?1:0); w8(P+0x2c,src); w8(P+0x2d,mode); w8(P+0x2e,edge); w16(P+0x30,lvl); w16(P+0x32,hy); w16(P+0x34,pt);
    o.write(pre?1:0); o16(o,time); o16(o,width); o16(o,rf); o.write(src); o.write(mode); o.write(edge); o16(o,lvl); o16(o,hy); o16(o,pt);
    for(int c=0;c<3;c++){int off=rnd(-200,200)*100,g=rnd(0,7); w16(C+c*0x44+0x10,off); w16(C+c*0x44+0x12,g); o16(o,off); o.write(g);} }
  void scope(String name,int scen,int n) throws Exception { DataOutputStream o=open(name); o32(o,scen); starts=name.startsWith("scope_start");
    for(int s=0;s<scen;s++){ reset(); if(starts){ int w0=128<<s%3; w16(P+0x24,w0); o16(o,w0); } quant=s%2==0?250:0; force=s%5==3?1:0; newSig(s%5==4?32767:12000); call(0x10005ad4L,P); config(o); int wait=0,next=force==1?700:rnd(150,900);
      for(int t=0;t<n;t++){ int[] v=frame(t); put(v); call(0x10005af4L,P,BUF); o.write(0); for(int x:v)o16(o,x); int rdy=u8(P+0x45); o.write(rdy); o.write(u8(P+0x38));
        if(rdy!=0&&wait++>=(roll?rnd(10,60):s%4)){ wait=0; int k0=R.nextInt(3); for(int c=k0;c<=k0;c++){ long q=BUF+0x100; call(0x100060bcL,P,c,q,q+0x800); o.write(1); o.write(c); o.write(rd(q,2*width)); o.write(rd(q+0x800,2*width)); o.write(rd(C+c*0x44+0x38,10)); }
          call(0x10006210L,P); o.write(2); if(mode==2){ call(0x1000622cL,P); o.write(3);} }
        if(t==next){ next+=rnd(150,900); force=force==1?2:0; config(o0(o)); }
        if(t%977==900){ call(0x1000623cL,P); o.write(4);} if(t%977==950){ call(0x1000622cL,P); o.write(3);} }
      o.write(9); }
    o.close(); }
  DataOutputStream o0(DataOutputStream o) throws Exception { o.write(5); return o; }
  void input(int scen,int n) throws Exception { DataOutputStream o=open("input"); final long CAL=0x200018e4L; o32(o,scen); o32(o,n);
    for(int s=0;s<scen;s++){ reset(); newSig(1500); boolean inv=s%4==3,volt=s%5==4; w32(0x20002064L,inv?3:4); w8(0x2002a4f0L,volt?5:0); o.write(inv?1:0); o.write(volt?0:1);
      for(int c=0;c<3;c++){ int off=rnd(1900,2200),ac=R.nextInt(2); float b=-4.88f+R.nextFloat()*.6f-.3f,g=-4.88f+R.nextFloat()*.6f-.3f; long k=CAL+c*0xd8; w16(k+0xcc,off); wfl(k+0xd0,b); wfl(k+0xd4,g); w8(0x2000b7bcL+c,ac); o16(o,off); o32(o,Float.floatToRawIntBits(b)); o32(o,Float.floatToRawIntBits(g)); o.write(ac);}
      for(int t=0;t<n;t++){ int[] v=frame(t); for(int i=0;i<3;i++){v[i]=Math.max(0,Math.min(4095,v[i]+2048)); w16(0x2000b77cL+2*i,v[i]); o16(o,v[i]);} call(0x10000244L); o.write(rd(0x20080000L-16,6)); } }
    o.close(); }
  void liss(int scen,int n) throws Exception { DataOutputStream o=open("lissajous"); final long P=0x20001be4L; long C=i32(P+0x10)&0xffffffffL; o32(o,scen); o32(o,n);
    for(int s=0;s<scen;s++){ reset(); newSig(12000); if(s%3==0) for(int[] g:sig){g[0]=rnd(0,3);g[1]=30000;} C=i32(P+0x10)&0xffffffffL; int span=s%4==0?0:rnd(1,12); w8(P+0x22,1); w32(P+8,span); o32(o,span);
      for(int c=0;c<3;c++){int off=rnd(-200,200)*100,g=rnd(0,7); w16(C+c*12+8,off); w16(C+c*12+10,g); o16(o,off); o.write(g);}
      for(int t=0;t<n;t++){int[] v=frame(t); put(v); for(int x:v)o16(o,x); call(0x10006264L,P,BUF);}
      int pos=i32(P+0x1c); o32(o,pos); for(int c=0;c<3;c++) if(pos>0) o.write(rd(i32(C+c*12+4)&0xffffffffL,2*pos)); }
    o.close(); }
  void volt(int win) throws Exception { DataOutputStream o=open("voltmeter"); final long P=0x20001b80L,C=0x2002a35cL; reset(); newSig(12000); o32(o,win);
    for(int k=0;k<win;k++){ if(k==1){newSig(12000);call(0x10006b88L,P);} o.write(u8(P+8)); for(int t=0;t<4800;t++){int[] v=frame(t); put(v); for(int x:v)o16(o,x); call(0x10006a40L,P,BUF);} for(int c=0;c<3;c++)o.write(rd(C+c*32,24)); }
    o.close(); }
  void tuner(int scen,int n) throws Exception { DataOutputStream o=open("tuner"); final long P=0x20001b6cL,C=0x2002a2ecL; o32(o,scen); o32(o,n);
    for(int s=0;s<scen;s++){ reset(); newSig(12000); quant=s%2==0?500:0; for(int[] g:sig){g[1]=rnd(900,quant>0?1600:9000);g[3]/=8;} int start=s%2==0?0:48000-rnd(200,900); w32(P+0x10,start); o32(o,start);
      for(int t=0;t<n;t++){int[] v=frame(t); put(v); for(int x:v)o16(o,x); call(0x10006b90L,P,BUF); for(int c=0;c<3;c++)o.write(rd(C+c*0x1c+0xc,4));} }
    o.close(); }
  void cal(int n) throws Exception { DataOutputStream o=open("calibration"); final long P=0x200018d8L,K=0x200018e4L; o32(o,n);
    for(int i=0;i<n;i++){ reset(); float[] x={rnd(3000,4000)+R.nextFloat(),rnd(1900,2200)+R.nextFloat(),rnd(100,1000)+R.nextFloat()}; int[] mv={-rnd(3000,9000),i%3==0?0:rnd(-900,900),rnd(3000,9000)}; for(int j=0;j<3;j++){wfl(K+8*j,x[j]);w16(K+8*j+4,mv[j]);o32(o,Float.floatToRawIntBits(x[j]));o16(o,mv[j]);}
      call(0x100012b4L,P,0); o.write(rd(K+0xcc,2)); o.write(rd(K+0xd0,8)); float mean=rnd(0,4095)+R.nextFloat(); wfl(K+0x1c,mean); o32(o,Float.floatToRawIntBits(mean)); call(0x10001354L,P,0); o16(o,(int)r("r0")); }
    reset(); int win=37; w16(P+10,win); o32(o,win); o32(o,win*6); for(int t=0;t<win*6;t++){ int[] v={rnd(0,4095),rnd(0,4095),rnd(0,4095)}; put(v); for(int x:v)o16(o,x); call(0x1000120cL,P,BUF); for(int c=0;c<3;c++)o.write(rd(K+c*0xd8+0x1c,4)); }
    o.close(); }
  static final long FB=0x2001eca4L; static final String CH=" 0123456789-.,:%+/ABCXYZabcxyzVvmHz()?!";
  void draw(String name,int n) throws Exception { DataOutputStream o=open(name); long[] fonts={0x1001ba48L,0x10035918L,0x10035900L,0x1001b760L}; long[] imgs={0x1001beb4L,0x1001bda8L,0x1001be84L,0x1001c118L,0x1001c12cL,0x10021270L,0x1002462cL,0x10026f00L};
    reset(); w32(0x2000b6f0L,0x2000206c); o32(o,n);
    for(int k=0;k<n;k++){ int op=k%9==0?0:rnd(1,17); if(R.nextInt(12)==0) op=13; boolean title=name.equals("draw4"); if(title) op=k==0?0:11; int x=rnd(-12,130),y=rnd(-12,70),x1=rnd(-12,130),y1=rnd(-12,70),c=R.nextInt(3)>0?1:0,wd=rnd(1,30),h=rnd(1,24); if(R.nextInt(4)==0){x1=x;} else if(R.nextInt(4)==0){y1=y;}
      o.write(op); switch(op){
      case 0:{ byte[] b=new byte[1024]; if(R.nextInt(3)>0) R.nextBytes(b); if(R.nextBoolean()){ byte[] q=new byte[1024]; R.nextBytes(q); for(int i=0;i<1024;i++) b[i]&=q[i]; } wr(FB,b); o.write(b); continue; }
      case 1: p(o,x,y,x1,y1,c); call(0x1000cfb0L,x,y,x1,y1,c); break;
      case 2:{ int per=rnd(1,9); p(o,x,y,x1,y1,c,per); call(0x1000d140L,x,y,x1,y1,c,per); break; }
      case 3:{ int per=rnd(1,9); p(o,x,y,x1,y1,c,per); call(0x1000d268L,x,y,x1,y1,c,per); break; }
      case 4: p(o,x,y,wd,h,c); call(0x1000d914L,x,y,wd,h,c); break;
      case 5: p(o,x,y,wd,h); call(0x1000db50L,x,y,wd,h); break;
      case 6: p(o,x,y,wd,h,c); call(0x1000d8b4L,x,y,wd,h,c); break;
      case 7: case 8:{ int rad=rnd(0,4); wd=rnd(2*rad+1,60); h=rnd(2*rad+1,40); p(o,x,y,wd,h,rad,c); call(op==7?0x1000dc80L:0x1000df08L,x,y,wd,h,rad,c); break; }
      case 9:{ int rad=rnd(0,12); p(o,x,y,rad,c); call(0x1000e300L,x,y,rad,c); break; }
      case 10:{ int im=R.nextInt(8),fr=R.nextInt(im>3?92:4),rot=im==0?0:R.nextInt(4); if(im==0)x=rnd(-20,10); p(o,im,x,y,fr,c,rot); call(0x1000e6f8L,x,y,imgs[im],fr,c,rot); break; }
      case 11: case 12:{ if(title){x=rnd(0,60);y=rnd(0,56);} int f=title?0:op==12?R.nextInt(3):R.nextInt(4),al=op==12?R.nextInt(2):R.nextInt(3),sc=op==12?rnd(1,3):1,len=rnd(title?6:1,op==12?5:9); byte[] t=new byte[len+1]; for(int i=0;i<len;i++) t[i]=(byte)(f==3?"0123456789- ".charAt(R.nextInt(12)):op==11&&R.nextInt(title?4:7)==0?'\n':f==1&&R.nextInt(4)==0?rnd(33,158):CH.charAt(R.nextInt(CH.length())));
        wr(BUF,t); p(o,f,x,y,c,al,sc,len); o.write(t,0,len); if(op==11) call(0x1000f668L,x,y,BUF,fonts[f],c,0,al,0); else if(al==0) call(0x1000ed60L,x,y,BUF,fonts[f],c,sc); else call(0x1000ede8L,x,y,BUF,fonts[f],c,sc,1); break; }
      case 13: if(i32(0x2000b720L)==0){ p(o,1,x,y,wd+20,h+15); call(0x1000cd9cL,x,y,wd+20,h+15);} else { p(o,0); call(0x1000ce88L);} break;
      case 14: case 15:{ int len=rnd(1,128),d=rnd(1,4),g=rnd(0,4); p(o,x,y,len,d,g); call(op==14?0x10006e34L:0x10006e68L,x,y,len,1,d,g); break; }
      case 16: case 17:{ int len=rnd(1,128),d=rnd(1,8); p(o,x,y,len,1,d-1); call(op==16?0x10006e9cL:0x10006ec8L,x,y,len,1,d); break; } }
      o.write(rd(FB,1024)); }
    o.close(); }
  void hookOld(long x) throws Exception { byte[] z=new byte[4]; currentProgram.getMemory().getBytes(a(x),z); special.put(x,z); e.setBreakpoint(a(x)); }
  void screens() throws Exception { DataOutputStream o=open("screens"); scan(0x100016f4L,0x10001752L); scan(0x10005868L,0x10005a3eL); hookOld(0x1000c194L); hookOld(0x1000bb8cL); reset(); w32(0x2000b6f0L,0x2000206c);
    call(0x100016f4L); o.write(rd(FB,1024));
    for(int k=0;k<10;k++){ wr(FB,new byte[1024]); w8(0x2002a4edL,k<2?0:1); w8(0x2002a4e7L,k==1?1:0); w8(0x2002a4ecL,k<2?0:k-2); call(0x10005868L); o.write(rd(FB,1024)); }
    o.close(); }
  void p(DataOutputStream o,int... v) throws Exception { for(int x:v) o16(o,x); }
  public void run() throws Exception { out=getScriptArgs()[0]; String what=getScriptArgs()[1]; int A=Integer.parseInt(getScriptArgs()[2]),N=Integer.parseInt(getScriptArgs()[3]); e=new EmulatorHelper(currentProgram);
    R=new Random(what.hashCode()); data=new byte[10192]; currentProgram.getMemory().getBytes(a(0x100490b0L),data);
    for(long x:new long[]{0x10000244L,0x10005af4L,0x100060bcL,0x10006264L,0x10006a40L,0x10006b90L,0x100012b4L,0x10001354L,0x1000120cL,0x10005ad4L,0x10006210L,0x1000622cL,0x1000623cL,0x10006b88L,0x100076e8L,0x10000b74L}) scan(x);
    if(what.startsWith("draw")||what.equals("screens")){ scan(0x1000cd84L,0x1000f840L); scan(0x10006e34L,0x10006ef0L);
      for(long[] g:new long[][]{{0x1000738cL,0x100073dcL},{0x1000f848L,0x1000f868L}}) for(long x=g[0];x<g[1];x+=2){ byte[] q=new byte[4]; currentProgram.getMemory().getBytes(a(x),q); if(q[0]==0x70&&q[1]==0x47){ special.put(x,q); e.setBreakpoint(a(x)); } }
      byte[] z=new byte[4]; currentProgram.getMemory().getBytes(a(0x1001a840L),z); special.put(0x1001a840L,z); e.setBreakpoint(a(0x1001a840L)); }
    long t0=System.currentTimeMillis();
    try{ if(what.startsWith("scope")) scope(what,A,N); else if(what.startsWith("draw")) draw(what,A); else switch(what){case "input":input(A,N);break;case "liss":liss(A,N);break;case "volt":volt(A);break;case "tuner":tuner(A,N);break;case "cal":cal(A);break;case "screens":screens();} println("EMU "+what+" calls="+calls+" ms="+(System.currentTimeMillis()-t0)); } finally{e.dispose();} } }
