// Records what the screens share: the side menu, the popup and the time of the last knob turn, and rare situations of the
// scope screen. Arguments: rare|fine|random|switch, seed, scenarios, steps, folder. The first three record for the scope
// screen like EmuView, with extra steps: 4 width setting, 5 frame in which the screen opens, 6 knob turned on another
// screen, 7 fine time setting. `switch` runs the original's own event loop and frame, and walks through its main menu.
import java.io.*; import java.util.*;
public class EmuUi extends EmuMeters {
  static final long SHOWN=0x2002a4f0L,ASKED=0x2002a4e4L,TURNED=0x2000d2e0L,Z=0x20072000L; int undefined;
  // Outside its channels the original reads other variables. Here it draws from a copy of the channels between zeros.
  void zeros(){ wr(Z,new byte[0x400]); wr(Z+0x400,rd(0x2000b7c0L,0x1800)); wr(Z+0x1c00,new byte[0x2000]); int start=i32(0x20023cc0L); w32(0x20023cc8L,(int)Z+0x400+2*start); w32(0x20023cc4L,(int)Z+0x800+2*start); }
  // Leaves out a stopped screen whose fine time is taken for a preset past the table.
  @Override boolean readsClock(){ zeros(); if(u8(P+0x44)==0&&u8(P+0x2a)!=0&&i32(P+8)>10){ undefined++; return true; } return false; }
  void width(int w) throws Exception { o.write(4); o.write(w); call(0x100013f0L,w); }
  void fine(int v) throws Exception { o.write(7); o.write(v); call(0x100013c0L,v); if(i32(P+4)!=0||u8(P+0x2a)!=1-v) throw new Exception("fine"); }
  @Override void enter() throws Exception { if(readsClock()) throw new Exception("enter"); o.write(5); o32(o,(int)ms); call(0x1000f910L,ms); call(0x10001764L); led0=led1=-1; call(0x10001794L); o16(o,led0); o16(o,led1); o.write(u8(P+0x38)); o.write(rd(FB,1024)); }
  void elsewhere() throws Exception { o.write(6); o32(o,(int)ms); w32(TURNED,(int)ms); w32(0x2000d2dcL,(int)ms); }
  void turn(int n) throws Exception { event(o,5,n); } void click() throws Exception { event(o,3,0); }
  void look(int... after) throws Exception { long t=ms; for(int x:after){ ms=(t+x)&0xffffffffL; update(o); draw(o); } }
  void begin(int wide,int time) throws Exception { reset(); w32(0x2000b6f0L,0x2000206c); newSig(9000); last=0; ms=5000; for(int[] g:sig){ g[0]%=4; g[1]=6000; g[2]=50; g[3]=0; }
    call(0x10006f14L,MENU); call(0x10005ad4L,P); call(0x100013f0L,wide); w8(P+0x2a,1); w16(P+4,time); o.write(wide); o.write(1); o.write(time); w32(0x2000b71cL,(int)ms); call(0x10001764L);
    push(o,(128<<wide)*(span(time)+1)+100); update(o); draw(o); }
  void pick(int item) throws Exception { click(); turn(item-u8(MENU+0x56)); click(); look(2000,4000); }
  void stop() throws Exception { pick(0); turn(-1); look(2000); }
  void widths() throws Exception { o32(o,6);
    // The screen is scrolled to an end, then the width goes from 512 to 128 columns. Stopped, then running on each channel and on a pair.
    begin(2,0); pick(3); turn(-192); push(o,1500); look(2000); stop(); width(0); enter(); look(2000); o.write(9);
    for(int ch=0;ch<3;ch++){ begin(2,0); if(ch>0){ pick(1); turn(ch); } pick(3); turn(-192); push(o,1500); look(2000); width(ch==2?1:0); enter(); look(2000); push(o,1500); look(300); if(ch==1){ pick(7); turn(1); look(2000); } o.write(9); }
    begin(2,0); pick(3); turn(192); push(o,1500); look(2000); width(0); enter(); look(2000); push(o,1500); look(300); stop(); o.write(9);
    begin(0,0); width(2); enter(); look(2000); stop(); o.write(9);
  }
  void opened() throws Exception { o32(o,10);
    // Scrolled just before a finished screen and back just after it, then stopped, and scrolled and back without one.
    for(int samples:new int[]{1500,0}){ begin(2,0); pick(3); look(100); push(o,samples); turn(40); update(o); draw(o); turn(-40); look(2000,2100); stop(); pick(3); turn(-9); look(2000); o.write(9); }
    // Menu left at item 5, screen opened again, turned to item 5, then to others.
    begin(1,0); pick(5); enter(); look(2000); click(); look(400); turn(5); look(0,100,200,300,1000); turn(-1); look(50,400); turn(1); look(50,400); o.write(9);
    // Knob turned on another screen just before this one opens, or long before.
    for(int age:new int[]{100,950,1000,1001}){ begin(1,0); ms+=5000; elsewhere(); ms+=age; enter(); look(10,50,300,400,800,950,1300); o.write(9); }
    // The screen opens while the popup slides away, or the menu. Then the clock runs over while they slide in.
    begin(1,0); turn(1); look(400,1010,1050); ms+=20; enter(); look(10,60,120,400); o.write(9);
    begin(1,0); click(); look(400); turn(3); look(30); click(); look(30); ms+=20; enter(); look(10,60,120,400); o.write(9);
    begin(1,0); ms=0xffffff80L; update(o); draw(o); click(); look(20,100,140,200,400,1000); click(); look(20,400); turn(1); look(20,400,1100,1500); ms=0xffffff80L; update(o); draw(o); turn(1); look(20,100,140,200,400,900,1100,1500); o.write(9); }
  void fineTimes(int scenarios) throws Exception { o32(o,scenarios); for(int s=0;s<scenarios;s++){ begin(0,s%3==2?1:3); if(s%3==1) look(100); else stop(); fine(1); enter(); look(2000); pick(2); turn(rnd(1,9)); look(2000); push(o,300); look(300); if(s>2){ pick(0); turn(1); push(o,2000); look(100); turn(-1); look(2000); } fine(0); enter(); look(2000); pick(2); turn(2); look(2000); o.write(9); } }
  void random(int scenarios,int steps) throws Exception { o32(o,scenarios); for(int s=0;s<scenarios;s++){ begin(R.nextInt(3),R.nextInt(3)); for(int k=0;k<steps;k++){ int what=R.nextInt(14);
      if(what<2) width(R.nextInt(3)); else if(what<4) push(o,rnd(50,500)); else if(what<5&&s%2==0) fine(R.nextInt(2)); else set(o,new int[]{0,0,1,2,3,3,3,4,5,7,8,8,10,12,12}[R.nextInt(15)]);
      ms+=rnd(5,900); if(R.nextInt(3)>0) update(o); if(R.nextInt(6)==0&&!readsClock()) enter(); else draw(o); } o.write(9); } }

  final Deque<int[]> queue=new ArrayDeque<>();
  void load(int s) throws Exception { use(s); o.write(6); o.write(s); data(3); }
  void use(int s){ screen=s; if(s==3){ save=0x100033ccL; saved=32; } else if(s==5){ save=0x10003934L; saved=2; } else { save=0x10004a5cL; saved=1; } }
  void ask(int kind,int steps) throws Exception { o.write(2); o.write(kind); o32(o,steps); o32(o,(int)ms); queue.add(new int[]{kind,steps}); call(0x10000b9cL); if(!queue.isEmpty()) throw new Exception("event left"); int now=u8(SHOWN); use(now);
    if(now==2){ o.write(u8(P+0x44)); o.write(u8(0x2002a4d7L)); o.write(u8(0x2002a4eaL)); o16(o,i16(0x2002a4ccL)); } else if(now!=9){ o.write(save()); o.write(now==3?u8(LISS+0x22):now==5?u8(VOLT+8):0); }
    o.write(u8(ASKED)); o.write(u8(MENU+0x56)); o.write(u8(MENU+0x59)); o32(o,i32(TURNED)); }
  void frame() throws Exception { update(o); o.write(3); o32(o,(int)ms); zeros(); led0=led1=-1; call(0x10000c34L,ms); int now=u8(SHOWN); use(now); o.write(now); if(now!=9){ o16(o,led0); o16(o,led1); o.write(rd(FB,1024)); shots[now]++; } }
  int[] shots=new int[12]; int part;
  void wait(int t){ ms=(ms+t)&0xffffffffL; }
  void walk(int scenarios,int steps) throws Exception { int[] places={2,3,5,6}, wild={127,128,-129,32767,32768,65535,40000,-40000,0x7fffffff,0x80000000}; o32(o,scenarios);
    for(int s=0;s<scenarios;s++){ reset(); w32(0x2000b6f0L,0x2000206c); newSig(9000); last=0; ms=(s+part)%3==2?0xffffffffL-rnd(500,6000):3000+rnd(0,5000); w32(0x2000b71cL,(int)ms); call(0x10000b80L); call(0x10005ad4L,P); call(0x10006254L,LISS); int wide=R.nextInt(2); call(0x100013f0L,wide); o.write(wide); push(o,(128<<wide)+90);
      if((s+part)%4==1) load(3); call(0x10000b08L,places[(s+part)%4]); frame(); int goal=0;
      for(int k=0;k<steps;k++){ wait(R.nextInt(6)==0?rnd(250,1300):rnd(11,60)); int now=u8(SHOWN),what=R.nextInt(20);
        if(now==9){ int at=u8(0x2002a4e2L)+2; if(goal==0) goal=places[R.nextInt(4)]; if(what<4){} else if(at!=goal) ask(5,goal-at); else { ask(3,0); goal=0; } }
        else if(what<7) ask(5,R.nextInt(12)==0?wild[R.nextInt(10)]:rnd(1,R.nextInt(3)==0?9:2)*(R.nextBoolean()?1:-1)); else if(what<10) ask(3,0); else if(what<13) ask(4,0); else if(what<14&&now==2) push(o,rnd(50,200)); else if(what<14&&now!=3) load(now);
        frame(); }
      o.write(9); } }
  @Override public void run() throws Exception { String what=getScriptArgs()[0],name="ui_"+what+getScriptArgs()[1]; int scenarios=Integer.parseInt(getScriptArgs()[2]),steps=Integer.parseInt(getScriptArgs()[3]); part=scenarios*Integer.parseInt(getScriptArgs()[1]); out=getScriptArgs()[4]; boot(name); long t0=System.currentTimeMillis(); o=open(name);
    hook(0x10007808L,()->{ led0=(int)r("r0")&0xffff; led1=(int)r("r1")&0xffff; });
    hook(0x10006d40L,()->{ int[] q=queue.poll(); if(q!=null){ long p=r("r0"); wr(p,new byte[12]); w8(p,1); w8(p+1,q[0]); w32(p+8,q[1]); } w("r0",q!=null?1:0); });
    // no buttons, backlight, screen saver, display or drawing of the main menu
    for(long at:new long[]{0x100076f4L,0x100077ccL,0x100077d8L,0x1000cd74L,0x10004aa8L}) hook(at,()->{}); for(long at:new long[]{0x10001598L,0x100015a4L,0x10007838L}) hook(at,()->w("r0",0));
    switch(what){ case "rare": if(name.endsWith("0")) widths(); else opened(); break; case "fine": fineTimes(scenarios); break; case "random": random(scenarios,steps); break; default: walk(scenarios,steps); }
    o.close(); println("EMU "+name+" left out="+undefined+" pictures per screen="+Arrays.toString(shots)+" ms="+(System.currentTimeMillis()-t0)); e.dispose(); } }
