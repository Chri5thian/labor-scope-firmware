// Runs the original's own littlefs, through the functions that its program calls, and records what goes to the flash.
// Only the block device functions, malloc and free, memcpy and memset, starting and stopping the sampling, and the restart
// are replaced, and the checksum, after a look that it gives the same. Arguments: scenario, number, folder, seconds. Writes storage_<scenario><number>.bin:
//   operations until u8 0; the image at the end
// operation: u8 kind, what it has, what goes to the flash until u8 0, what comes back
//   1 start: mount, and format when that fails   2 read: text name; comes back: u8 1 if opened, text bytes (180 after an error)   3 write: text name, text bytes, none if it could not be opened
//   4 format   5 factory reset   6 start with another image: image   7 from now on writes to some blocks have no effect: u8 count, blocks (no flash)
// flash: u8 1 erase: u8 block   u8 2 program: u8 block, u8 page, u8 count of pages, bytes
// image: u8 count, then u8 block, 4096 bytes for each block that is not erased. text: u8 length, bytes.
import java.io.*; import java.nio.*; import java.util.*;
public class EmuStorage extends EmuVec {
  static final int B=4096,N=64; static final long LFS=0x2000d2e4L,CAL=0x200018d8L,FILE=0x20070000L,NAME=0x20070100L,DATA=0x20070200L;
  byte[] flash=new byte[B*N]; TreeMap<Long,Long> heap=new TreeMap<>(); DataOutputStream o; ByteArrayOutputStream ev=new ByteArrayOutputStream(); byte[] written; int erases,programs,events;
  Set<Integer> broken=new TreeSet<>(); List<byte[]> steps; // the image after each erase, half a program, and program
  void step(){ if(steps!=null) steps.add(flash.clone()); }
  @Override long sp(byte[] b,long pc){ if(pc==0x10004f16L) return 0x10004f3aL; Long to=bl.get(pc); if(to!=null&&to==0x10017248L) written=rd(r("r2"),(int)r("r3")); return super.sp(b,pc); }
  void start(String seed) throws Exception { boot(seed); special.put(0x10004290L,rd(0x10004290L,4)); e.setBreakpoint(a(0x10004290L)); // a return that the scan does not find
    special.put(0x10004f16L,new byte[4]); e.setBreakpoint(a(0x10004f16L)); // the restart
    hook(0x10006db4L,()->{ int at=(int)(r("r1")*B+r("r2")),n=word(4); wr(r("r3"),Arrays.copyOfRange(flash,at,at+n)); w("r0",0); });
    hook(0x10006d88L,()->{ int k=(int)r("r1"),off=(int)r("r2"),n=word(4),at=k*B+off; if(off%256!=0||n%256!=0||n==0||off+n>B) throw new RuntimeException("program "+off+" "+n); byte[] d=rd(r("r3"),n);
      for(int i=0;i<n;i++){ if(i==n/2) step(); if(!broken.contains(k)) flash[at+i]&=d[i]; } step(); ev.write(2); ev.write(k); ev.write(off/256); ev.write(n/256); ev.write(d); programs++; w("r0",0); });
    hook(0x10006d5cL,()->{ int k=(int)r("r1"); Arrays.fill(flash,k*B,k*B+B,(byte)255); step(); ev.write(1); ev.write(k); erases++; w("r0",0); });
    hook(0x1000a5c0L,()->{ long n=r("r0"),p=0x20050000L; for(var x:heap.entrySet()) if(p+n>x.getKey()) p=Math.max(p,x.getValue()); heap.put(p,p+n+7&~7L); w("r0",p); });
    hook(0x1001842cL,()->{ if(r("r0")!=0&&heap.remove(r("r0"))==null) throw new RuntimeException("free"); });
    for(int i=0;i<100;i++){ byte[] b=new byte[R.nextInt(300)]; R.nextBytes(b); int c=R.nextInt(); wr(DATA,b); call(0x10017334L,c,DATA,b.length); if((int)r("r0")!=crc(c,b,0,b.length)) throw new Exception("crc"); } // the same, so this one may go faster
    hook(0x10017334L,()->w("r0",crc((int)r("r0"),rd(r("r1"),(int)r("r2")),0,(int)r("r2"))));
    hook(0x1000c3d0L,()->{}); hook(0x1000c370L,()->{}); hook(0x1000bff0L,()->println("  says "+str(r("r0")))); }
  void text(byte[] b) throws Exception { o.write(b.length); o.write(b); } void text(String s) throws Exception { text(s.getBytes("US-ASCII")); }
  void image() throws Exception { int n=0; for(int pass=0;pass<2;pass++){ if(pass==1) o.write(n); for(int k=0;k<N;k++){ boolean clean=true; for(int i=0;i<B&&clean;i++) clean=flash[k*B+i]==-1; if(!clean){ if(pass==0) n++; else { o.write(k); o.write(flash,k*B,B); } } } } }
  void events() throws Exception { events+=ev.size(); o.write(ev.toByteArray()); ev.reset(); o.write(0); }
  void power(){ reset(); heap.clear(); w32(0x2000b6f0L,0x2000206c); } // RAM as after a power up
  void mount() throws Exception { power(); call(0x10006dd8L); o.write(1); events(); }
  void format() throws Exception { call(0x10006e04L); o.write(4); events(); }
  void mount(byte[] image) throws Exception { flash=image.clone(); o.write(6); image(); power(); call(0x10006dd8L); events(); }
  void breakBlocks(Integer... k) throws Exception { broken.addAll(Arrays.asList(k)); o.write(7); o.write(k.length); for(int b:k) o.write(b); }
  byte[] read(String n) throws Exception { wr(NAME,(n+"\0").getBytes("US-ASCII")); o.write(2); text(n); byte[] got={}; call(0x100170ccL,LFS,FILE,NAME,1); int ok=(int)r("r0"); if(ok==0){ wr(DATA,new byte[180]); call(0x1001721cL,LFS,FILE,DATA,180); int c=(int)r("r0"); if(c!=0) got=rd(DATA,c<0?180:c); call(0x100170e0L,LFS,FILE); }
    events(); o.write(ok==0?1:0); text(got); return ok==0?got:null; }
  byte[] bytes(int n){ byte[] b=new byte[n]; R.nextBytes(b); return b; }
  // Name of the file -> the original's function for it.
  void write(String n) throws Exception { int k=n.charAt(n.length()-1)-'0'; written=null;
    if(n.equals("settings")){ byte[] b=bytes(12); b[0]=1; b[1]=b[2]=b[3]=0; wr(0x20001dd8L,b); call(0x10001480L); }
    else if(n.startsWith("calib")){ wr(CAL+12+0xd8*k+0x24,bytes(180)); call(0x10001134L,CAL,k); }
    else if(n.startsWith("factory")){ wr(DATA,bytes(180)); call(0x100011a4L,CAL,k,DATA); }
    else { for(int c=0;c<3;c++){ w16(0x20001c74L+0x44*c+0x10,rnd(-200,200)*100); w8(0x20001c74L+0x44*c+0x12,rnd(0,7)); } wr(0x2007f000L,bytes(0x1000)); call(0x100015b0L,k); }
    o.write(3); text(n); text(written==null?new byte[0]:written); events(); }
  void reboot() throws Exception { call(0x10004eb0L); o.write(5); events(); }
  static final String[] ALL={"settings","calib_0","calib_1","calib_2","factory_0","factory_1","factory_2","state_0","state_1","state_2","state_3","state_4","state_5","state_6","state_7"};
  void readAll() throws Exception { for(String n:ALL) read(n); }
  String any(){ return ALL[R.nextInt(ALL.length)]; }
  // The crc of littlefs, and the tags of a block: where the last tail is, or where the crc of the first commit goes.
  static final int[] CRC=new int[256]; static { for(int i=0;i<256;i++){ int c=i; for(int k=0;k<8;k++) c=(c>>>1)^((c&1)!=0?0xedb88320:0); CRC[i]=c; } }
  int crc(int c,byte[] b,int at,int n){ for(int i=at;i<at+n;i++) c=c>>>8^CRC[(c^b[i])&255]; return c; } int crc(int at,int n){ return crc(-1,flash,at,n); }
  ByteBuffer at(int k,int off){ return ByteBuffer.wrap(flash,k*B+off,4).slice().order(ByteOrder.LITTLE_ENDIAN); } int rev(int k){ return at(k,0).getInt(0); } void set(int k,int off,int v){ at(k,off).putInt(0,v); }
  int find(int k,boolean tail){ int off=4,tag=-1,found=0; while(off<B-8){ tag^=Integer.reverseBytes(at(k,off).getInt(0)); if(tag<0) break; int n=(tag&1023)==1023?0:tag&1023,type=tag>>>20; if(!tail&&(type&0x780)==0x500&&type!=0x5ff) return off+4; if(tail&&type>>8==6) found=off+4; if((type&0x780)==0x500&&type!=0x5ff) tag^=(type&1)<<31; off+=4+n; } return found; }
  void fix(int k){ int c=find(k,false); set(k,c,crc(k*B,c)); }
  boolean used(int k){ int c=find(k,false); return c!=0&&at(k,c).getInt(0)==crc(k*B,c); }
  // Gives each pair a revision that is `left` compactions away from a move.
  void tire(int left){ int a=0,b=1,pairs=0; while(a>=0&&a<N){ pairs++; boolean ua=used(a),ub=used(b); int now=ua&&(!ub||rev(a)-rev(b)>0)?a:b,old=a+b-now; set(now,0,1000-left); fix(now); if(ua&&ub){ set(old,0,999-left); fix(old); } int t=find(now,true); if(t==0) break; a=at(now,t).getInt(0); b=at(now,t+4).getInt(0); } println("  pairs "+pairs); }

  long t0,limit; boolean time(){ return System.currentTimeMillis()-t0<limit; }
  void fill() throws Exception { List<String> l=new ArrayList<>(Arrays.asList(ALL)); Collections.shuffle(l,R); for(String n:l) write(n); }
  // Does `act` where the recording does not have it, and returns the flash.
  interface Act { void run() throws Exception; } byte[] quiet(Act act) throws Exception { DataOutputStream real=o; o=new DataOutputStream(OutputStream.nullOutputStream()); act.run(); o=real; return flash.clone(); }
  byte[] image(int writes) throws Exception { return quiet(()->{ Arrays.fill(flash,(byte)255); mount(); fill(); for(int i=0;i<writes;i++) write(any()); }); }

  public void run() throws Exception { String[] a=getScriptArgs(); String name=a[0]; int n=Integer.parseInt(a[1]); out=a[2]; start(name+n); t0=System.currentTimeMillis(); limit=1000L*Integer.parseInt(a[3]); Arrays.fill(flash,(byte)255); o=open("storage_"+name+n); byte[] blank=flash.clone();
    if(name.equals("life")){ mount(blank); readAll(); fill(); readAll(); int w=0; while(time()){ write(any()); if(++w%40==0){ if(w%80==0) mount(); readAll(); } } readAll(); println("writes "+w); }
    if(name.equals("reset")){ mount(blank); write("settings"); reboot(); mount(); fill(); reboot(); mount(); readAll(); fill(); format(); readAll(); reboot(); write("calib_1"); mount(); readAll(); }
    // Blocks wear out after 1000 compactions: first the superblock gets its own pair, then the files move.
    if(name.equals("move")){ byte[] image=image(rnd(0,20)); int w=0; while(time()){ flash=image; tire(rnd(0,2)); mount(flash); for(int i=0;i<50&&time();i++,w++) write(any()); readAll(); image=flash.clone(); } println("writes "+w); }
    if(name.equals("damaged")){ byte[] image=null; while(time()){ if(image==null||rnd(0,3)==0) image=image(rnd(0,20)); flash=image.clone(); int k=rnd(0,1),at=rnd(0,3)==0?rnd(0,40):rnd(0,B-1),len=rnd(0,2)==0?B:rnd(1,300); for(int i=at;i<Math.min(B,at+len);i++) flash[k*B+i]=(byte)(len==1?flash[k*B+i]^1<<rnd(0,7):rnd(0,1)==0?255:rnd(0,255)); mount(flash); readAll(); write(any()); write(any()); mount(); read(any()); } }
    // A write that stopped early and left the first bytes of its page alone: only the FCRC shows that the page is not free.
    if(name.equals("half")){ while(time()){ flash=image(rnd(0,20)); for(int k=0;k<2;k++){ int end=B; while(end>0&&flash[k*B+end-1]==-1) end--; end=(end+255)/256*256; if(end>0&&end<B) flash[k*B+end+rnd(4,255)]=(byte)rnd(0,254); } mount(flash); readAll(); write(any()); write(any()); mount(); readAll(); } }
    // Version 2.0, newer than 2.1, and another size.
    if(name.equals("old")){ byte[] image=image(n*9); for(int c=0;c<6;c++){ flash=image.clone(); for(int k=0;k<2;k++) if(used(k)){ if(at(k,8).getInt(0)!=0x7474696c) throw new Exception("superblock"); if(c<4) set(k,20,c<2?0x20000:c==2?0x20002:0x30000); else set(k,c==4?28:24,c==4?63:8192); fix(k); } mount(flash); readAll(); write(c==1?"settings":any()); write(any()); mount(); readAll(); } }
    if(name.equals("broken")){ while(time()){ broken.clear(); mount(blank); breakBlocks(rnd(0,2)==0?new Integer[]{1,rnd(2,9)}:new Integer[]{rnd(2,5),rnd(6,20),rnd(21,63)}); fill(); for(int i=0;i<15&&time();i++) write(any()); readAll(); mount(); read(any()); } }
    // An image that the Rust version made, <folder>/rust.bin, and then the 15 files as texts: the original must read them.
    if(name.equals("rust")){ ByteBuffer f=ByteBuffer.wrap(java.nio.file.Files.readAllBytes(java.nio.file.Path.of(out,"rust.bin"))); for(int c=f.get();c>0;c--) f.get(flash,f.get()*B,B); int was=erases+programs; mount(flash);
      for(String x:ALL){ byte[] want=new byte[f.get()&255]; f.get(want); if(!Arrays.equals(want,read(x))) throw new Exception("lost "+x); } if(erases+programs!=was) throw new Exception("formatted"); println("read all files of the Rust version"); for(int i=0;i<30;i++) write(any()); readAll(); }
    if(name.equals("cut")){ while(time()){ byte[] image=image(rnd(0,20)); if(rnd(0,2)==0){ flash=image; tire(0); image=flash; } mount(image); for(int i=0;i<20&&time();i++){ steps=new ArrayList<>(); String f=any(); write(f); List<byte[]> l=steps; steps=null; byte[] now=flash; if(l.size()<4&&rnd(0,3)>0) continue; for(byte[] s:l) if(l.size()<12||rnd(0,2)==0){ mount(s); read(f); read(any()); if(rnd(0,3)==0) write(any()); } mount(now); } } }
    o.write(0); image(); o.close(); println("done "+name+n+" erases "+erases+" programs "+programs+" bytes "+events+" calls "+calls+" ms "+(System.currentTimeMillis()-t0)); }
}
