# Check a real GPUI window in the temporary profile created by smoke-windows.
# Only the supplied window receives messages. Do not reposition the user's cursor.
if (!('LeafNoteEdgeProbe' -as [type])) {
    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Diagnostics;

public static class LeafNoteEdgeProbe {
    [StructLayout(LayoutKind.Sequential)]
    struct Pt { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)]
    struct Box {
        public int L,T,R,B;
        public int W => R-L;
        public int H => B-T;
        public override string ToString() => L+","+T+" "+W+"x"+H;
    }
    [StructLayout(LayoutKind.Sequential)]
    struct Monitor { public int Size; public Box Full,Work; public uint Flags; }
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h,out uint pid);
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr mode);
    [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr h);
    [DllImport("user32.dll")] static extern int GetWindowLongW(IntPtr h,int field);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h,out Box box);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h,out Box box);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h,ref Pt p);
    [DllImport("user32.dll")] static extern IntPtr MonitorFromWindow(IntPtr h,uint flags);
    [DllImport("user32.dll")] static extern bool GetMonitorInfoW(IntPtr m,ref Monitor monitor);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int ht,uint flags);
    [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr h,uint msg,IntPtr a,IntPtr b);
    [DllImport("user32.dll")] static extern int GetWindowRgn(IntPtr h,IntPtr rgn);
    [DllImport("gdi32.dll")] static extern IntPtr CreateRectRgn(int x,int y,int x2,int y2);
    [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr rgn);
    [DllImport("gdi32.dll")] static extern bool PtInRegion(IntPtr rgn,int x,int y);
    [DllImport("gdi32.dll")] static extern int GetRgnBox(IntPtr rgn,out Box b);
    [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr h,IntPtr dc,uint flags);
    [DllImport("gdi32.dll")] static extern IntPtr CreateCompatibleDC(IntPtr dc);
    [DllImport("gdi32.dll")] static extern IntPtr CreateCompatibleBitmap(IntPtr dc,int width,int height);
    [DllImport("gdi32.dll")] static extern IntPtr SelectObject(IntPtr dc,IntPtr obj);
    [DllImport("gdi32.dll")] static extern bool DeleteDC(IntPtr dc);
    [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr h);
    [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr h, IntPtr dc);
    [DllImport("gdi32.dll")] static extern uint GetPixel(IntPtr dc,int x,int y);
    static void Require(bool condition,string message) {
        if (!condition) throw new Exception(message);
    }
    static void Check(IntPtr h,int pid) {
        uint owner;
        GetWindowThreadProcessId(h,out owner);
        Require(owner == pid && IsWindowVisible(h),"Missing test window");
    }
    static Box Client(IntPtr h) {
        Box b;
        Pt p = new Pt();
        Require(GetClientRect(h,out b),"Client size unavailable");
        Require(ClientToScreen(h,ref p),"Client origin unavailable");
        b.L=p.X; b.T=p.Y; b.R+=p.X; b.B+=p.Y;
        return b;
    }
    static void Move(IntPtr h,int pid,int x,int y,int width,int height) {
        Check(h,pid);
        Box whole;
        Require(GetWindowRect(h,out whole),"Frame size unavailable");
        Box client = Client(h);
        Require(SetWindowPos(h,IntPtr.Zero,x+whole.L-client.L,y+whole.T-client.T,
                width+whole.W-client.W,height+whole.H-client.H,0x14),"Cannot move test window");
    }
    static void Pause(Process app,int ms) {
        Require(!app.WaitForExit(ms),"Unexpected exit");
    }
    // Render one frame from the verified test window. This also works when
    // the desktop is inactive. Never inspect the screen or global cursor.
    static uint[] Pixels(IntPtr h,int pid,int x,int y,int dx,int dy,int radius=1) {
        Check(h,pid);
        Box client=Client(h);
        Require(x>=radius*dx && y>=radius*dy && x+radius*dx<client.W && y+radius*dy<client.H,"Outside test window");
        IntPtr source=GetDC(h), dc=IntPtr.Zero, bitmap=IntPtr.Zero, saved=IntPtr.Zero;
        Require(source!=IntPtr.Zero,"Window DC unavailable");
        try {
            dc=CreateCompatibleDC(source);
            bitmap=CreateCompatibleBitmap(source,client.W,client.H);
            Require(dc!=IntPtr.Zero && bitmap!=IntPtr.Zero,"Cannot allocate frame");
            saved=SelectObject(dc,bitmap);
            Require(saved!=IntPtr.Zero && PrintWindow(h,dc,3),"Cannot render test window");
            Check(h,pid);
            var samples=new uint[2*radius+1];
            for (int i=-radius;i<=radius;i++) {
                uint pixel=GetPixel(dc,x+i*dx,y+i*dy);
                Require(pixel!=0xffffffff,"Test pixel unavailable");
                samples[radius+i]=(pixel&0xff)<<16 | (pixel&0xff00) | (pixel>>16&0xff);
            }
            return samples;
        } finally {
            if(saved!=IntPtr.Zero) SelectObject(dc,saved);
            if(bitmap!=IntPtr.Zero) DeleteObject(bitmap);
            if(dc!=IntPtr.Zero) DeleteDC(dc);
            ReleaseDC(h,source);
        }
    }
    static uint Handle(uint paper,uint sub) {
        uint result=0;
        for (int shift=0;shift<24;shift+=8) {
            uint channel=(((paper>>shift)&255)*36+((sub>>shift)&255)*64)/100;
            result|=channel<<shift;
        }
        return result;
    }
    static string Color(IntPtr h,int pid,Box r,bool horizontal,uint? paper=null,uint? sub=null) {
        int x=r.L+r.W/2,y=r.T+r.H/2,dx=horizontal?r.W/4:0,dy=horizontal?0:r.H/4;
        uint[] colors=Pixels(h,pid,x,y,dx,dy);
        uint first=colors[0], middle=colors[1], last=colors[2];
        string actual="#"+first.ToString("X6")+" / #"+middle.ToString("X6");
        Require(first==last,"Inconsistent background "+actual+" and "+last.ToString("X6"));
        Require(paper.HasValue ? first==paper.Value : first==0xffffff || first==0x1d202a,
                "Unexpected sticky paper "+actual);
        uint expected=Handle(first,sub ?? (first==0xffffff ? 0x5e6a7fu : 0xbdc3d0u));
        Require(middle==expected,"Expected icon shade #"+expected.ToString("X6")+" in "+r+", got "+actual);
        return actual;
    }
    // Title bar controls have fixed logical widths. Post to this test HWND
    // only. The test never uses SendInput, SetCursorPos or the clipboard.
    static void ToggleTheme(Process app,IntPtr h) {
        Check(h,app.Id);
        double scale=GetDpiForWindow(h)/96.0;
        // The sticky keeps only the theme button before the divider and the
        // three 34 px caption controls. Aim at the centre for either density.
        int fromRight=Client(h).W < 550*scale ? 102+5+12 : 102+13+4+15;
        int at=((int)Math.Round(16*scale)<<16)|(Client(h).W-(int)Math.Round(fromRight*scale));
        Require(PostMessageW(h,0x200,IntPtr.Zero,(IntPtr)at),"Cannot hover");
        Require(PostMessageW(h,0x201,(IntPtr)1,(IntPtr)at),"Cannot press");
        Require(PostMessageW(h,0x202,IntPtr.Zero,(IntPtr)at),"Cannot release");
    }
    public static bool Folded(Process app,IntPtr h) {
        Check(h,app.Id);
        IntPtr shape = CreateRectRgn(0,0,0,0);
        try {return GetWindowRgn(h,shape)>1;} finally {DeleteObject(shape);}
    }
    static IntPtr Location(Process app,IntPtr h,double x,double y) {
        Check(h,app.Id);
        double scale=GetDpiForWindow(h)/96.0;
        return (IntPtr)(((int)Math.Round(y*scale)<<16)|(int)Math.Round(x*scale));
    }
    public static void StandardLayout(Process app,IntPtr h) {
        IntPtr prev=SetThreadDpiAwarenessContext((IntPtr)(-4));
        try {
            Check(h,app.Id);
            Monitor m=new Monitor{Size=Marshal.SizeOf<Monitor>()};
            Require(GetMonitorInfoW(MonitorFromWindow(h,2),ref m),"Missing workspace display");
            double scale=GetDpiForWindow(h)/96.0;
            int width=(int)Math.Round(1216*scale), height=(int)Math.Round(782*scale);
            Require(m.Work.W>=width && m.Work.H>=height,"The test window needs 1216 by 782 logical pixels");
            Move(h,app.Id,m.Work.L+(m.Work.W-width)/2,m.Work.T+(m.Work.H-height)/2,width,height);
            Pause(app,700);
            Box b=Client(h);
            Require(Math.Abs(b.W-width)<=1 && Math.Abs(b.H-height)<=1,"Unexpected client size");
        } finally { if (prev!=IntPtr.Zero) SetThreadDpiAwarenessContext(prev); }
    }
    public static void Tap(Process app,IntPtr h,int x,int y) {
        // The test driver may run in a DPI-virtualized PowerShell process.
        IntPtr prev=SetThreadDpiAwarenessContext((IntPtr)(-4));
        try {
            IntPtr at=Location(app,h,x,y);
            Require(PostMessageW(h,0x200,IntPtr.Zero,at),"Cannot point");
            Require(PostMessageW(h,0x201,(IntPtr)1,at),"Cannot press");
            Require(PostMessageW(h,0x202,IntPtr.Zero,at),"Cannot release");
            Pause(app,260);
        } finally { if (prev!=IntPtr.Zero) SetThreadDpiAwarenessContext(prev); }
    }
    public static void Scrub(Process app,IntPtr h) {
        IntPtr prev=SetThreadDpiAwarenessContext((IntPtr)(-4));
        try { DragThumb(app,h); }
        finally { if (prev!=IntPtr.Zero) SetThreadDpiAwarenessContext(prev); }
    }
    static void DragThumb(Process app,IntPtr h) {
        // Match the editor test: the track ends 5 logical pixels inside the pane.
        double width=Client(h).W/(GetDpiForWindow(h)/96.0);
        double thumbX=width-5-6;
        IntPtr start=Location(app,h,thumbX,148);
        Require(PostMessageW(h,0x200,IntPtr.Zero,start),"Cannot find thumb");
        Pause(app,180);
        Require(PostMessageW(h,0x201,(IntPtr)1,start),"Cannot grab thumb");
        IntPtr at=start;
        try {
            foreach(int y in new[]{237,311,659,515}) {
                Pause(app,70);
                at=Location(app,h,thumbX,y);
                Require(PostMessageW(h,0x200,(IntPtr)1,at),"Cannot drag");
            }
            Pause(app,550);
        } finally {
            Check(h,app.Id);
            Require(PostMessageW(h,0x202,IntPtr.Zero,at),"Cannot release thumb");
        }
        Pause(app,240);
    }
    static void CheckGripSize(Process app,IntPtr h,int length,int thickness) {
        Box b=LocalGrip(app,h);
        double scale=GetDpiForWindow(h)/96.0;
        Require(b.H==(int)Math.Floor(length*scale+0.5) && b.W==(int)Math.Floor(thickness*scale+0.5),
                "Live size expected "+thickness+"x"+length+" at "+scale+", measured "+b);
        Console.WriteLine("Live grip "+b.W+"x"+b.H);
    }
    // StandardLayout uses a 1216px client, a 180px sidebar and a centered 886px lane.
    // Subtract lane and card padding once. The track belongs to the pane.
    const int ControlsRight = (1216+180+886)/2-26-18;
    // The font row changes the initial offset. Locate the last enabled switch
    // in this seeded profile instead of assuming the user's wheel speed.
    static int GripControls(Process app,IntPtr main) {
        double scale=GetDpiForWindow(main)/96.0;
        int Pixel(double dp)=>(int)Math.Round(dp*scale);
        for(int attempt=0;attempt<6;attempt++) {
            int radius=Pixel(200), top=Pixel(510)-radius;
            uint[] column=Pixels(main,app.Id,Pixel(ControlsRight-26),Pixel(510),0,1,radius);
            int bottom=-1, center=-1;
            for(int i=column.Length-1;i>=0;i--) {
                uint rgb=column[i];
                int blue=(int)(rgb&255), red=(int)(rgb>>16);
                if(blue-red>45) {
                    if(bottom<0) bottom=i;
                } else if(bottom>=0) {
                    if(bottom-i>=Pixel(16) && bottom-i<=Pixel(24)) {
                        center=(int)Math.Round((top+(bottom+i+1)/2.0)/scale);
                        break;
                    }
                    bottom=-1;
                }
            }
            Require(center>=0,"Cannot locate the enabled grip switch");
            // Both steppers must be completely inside the settings viewport.
            if(center<=590) return center;
            var at=new Pt { X=Pixel(740), Y=Pixel(520) };
            Require(PostMessageW(main,0x200,IntPtr.Zero,Location(app,main,740,520)),"Cannot hover settings");
            Pause(app,80);
            Require(ClientToScreen(main,ref at),"Cannot locate the settings view");
            IntPtr screen=(IntPtr)((at.Y<<16)|(at.X&65535));
            Require(PostMessageW(main,0x20a,(IntPtr)(-120<<16),screen),"Cannot scroll settings");
            Pause(app,410);
        }
        throw new Exception("The grip controls did not scroll into view");
    }
    public static void ResizeFolded(Process app,IntPtr main,IntPtr sticky) {
        IntPtr prev=SetThreadDpiAwarenessContext((IntPtr)(-4));
        try {
            PrepareFolded(app,sticky);
            CheckGripSize(app,sticky,68,14);
            // StandardLayout uses a 1216 x 782 logical client area.
            Tap(app,main,1084,16);
            Pause(app,420);
            int row=GripControls(app,main);
            Tap(app,main,ControlsRight-16,row+78);
            CheckGripSize(app,sticky,69,14);
            Tap(app,main,ControlsRight-16,row+142);
            CheckGripSize(app,sticky,69,15);
            Tap(app,main,ControlsRight-66,row);
            CheckGripSize(app,sticky,68,14);
            Tap(app,main,ControlsRight-18,row);
            Pause(app,390);
            Require(!Folded(app,sticky),"Disabled auto-hide should restore the window");
        } finally { if (prev!=IntPtr.Zero) SetThreadDpiAwarenessContext(prev); }
    }
    static Box PositionAtSide(Process app,IntPtr h) {
        Monitor m=new Monitor{Size=Marshal.SizeOf<Monitor>()};
        Require(GetMonitorInfoW(MonitorFromWindow(h,2),ref m),"Missing work area");
        Box work=m.Work, client=Client(h);
        int width=Math.Min(client.W,work.W/2-30);
        int height=Math.Min(client.H,work.H-80);
        int x=work.L+4;
        Move(h,app.Id,x,work.T+(work.H-height)/2,width,height);
        return work;
    }
    public static void PrepareFolded(Process app,IntPtr h) {
        Check(h,app.Id);
        IntPtr prev=SetThreadDpiAwarenessContext((IntPtr)(-4));
        try {
            Box work=PositionAtSide(app,h);
            Stopwatch t=Stopwatch.StartNew();
            while(!Folded(app,h) && t.ElapsedMilliseconds<4500) Pause(app,50);
            if(!Folded(app,h)) {
                Box client=Client(h);
                throw new Exception("Did not fold for measurement after "+t.ElapsedMilliseconds+
                    " ms, client "+client+", work "+work);
            }
            Pause(app,700);
        } finally {
            if (prev!=IntPtr.Zero) SetThreadDpiAwarenessContext(prev);
        }
    }
    static Box LocalGrip(Process app, IntPtr h) {
        Check(h,app.Id);
        IntPtr shape=CreateRectRgn(0,0,0,0);
        try {
            Box r,frame;
            Require(GetWindowRgn(h,shape)>1,"Expected the grip to stay folded");
            Require(GetRgnBox(shape,out r)>1,"Cannot locate a folded note");
            Require(GetWindowRect(h,out frame),"Cannot locate the window");
            Box client=Client(h);
            r.L+=frame.L-client.L; r.R+=frame.L-client.L;
            r.T+=frame.T-client.T; r.B+=frame.T-client.T;
            return r;
        } finally { DeleteObject(shape); }
    }
    // Model actual pointer travel within the narrow side grip. GPUI may
    // discard a single WM_MOUSEMOVE at its previous position as a repaint.
    // Both points are inside the same test window. Never move the OS cursor.
    static void HoverGrip(Process app,IntPtr h,Box b) {
        int x=b.L+b.W/2,y=b.T+b.H/2;
        Require(b.W>=6 && b.H>=6,"Grip too small for a hover path");
        foreach (int offset in new[]{-2,0}) {
            Check(h,app.Id);
            int at=((y+offset)<<16)|x;
            Require(PostMessageW(h,0x200,IntPtr.Zero,(IntPtr)at),"Cannot hover the grip");
            if (offset!=0) Pause(app,14);
        }
    }
    // Inspect the synthetic SVG at the center of the test document, using
    // the same window-owner check as the grip. Restore by hovering and
    // moving this window back into the work area, leaving the cursor alone.
    public static void Picture(Process app,IntPtr h,bool restore,uint expected) {
        Check(h,app.Id);
        IntPtr prev=SetThreadDpiAwarenessContext((IntPtr)(-4));
        try {
            if (restore) {
                Box b=LocalGrip(app,h);
                HoverGrip(app,h,b);
                Stopwatch t=Stopwatch.StartNew();
                while(Folded(app,h) && t.ElapsedMilliseconds<2500) Pause(app,18);
                Require(!Folded(app,h),"Cannot reopen the image note");
                Monitor m=new Monitor{Size=Marshal.SizeOf<Monitor>()};
                Require(GetMonitorInfoW(MonitorFromWindow(h,2),ref m),"Missing work area");
                Box f=Client(h), w=m.Work;
                Move(h,app.Id,w.L+(w.W-f.W)/2,w.T+(w.H-f.H)/2,f.W,f.H);
                Pause(app,2400);
            }
            Require(!Folded(app,h),"Image note should be open");
            Box view=Client(h);
            int x=view.W/2,y=view.H/2;
            foreach(uint pixel in Pixels(h,app.Id,x,y,0,2)) {
                Require(pixel==expected,"Unexpected image color #"+pixel.ToString("X6"));
            }
        } finally {
            if (prev!=IntPtr.Zero) SetThreadDpiAwarenessContext(prev);
        }
    }
    public static void Preferences(Process app,IntPtr h,bool enabled,uint paper,uint sub) {
        Check(h,app.Id);
        IntPtr prev=SetThreadDpiAwarenessContext((IntPtr)(-4));
        try {
            Require((GetWindowLongW(h,-20)&8)!=0,"Standalone note should start pinned");
            if (enabled) {
                PrepareFolded(app,h);
                Box grip=LocalGrip(app,h);
                double scale=GetDpiForWindow(h)/96.0;
                Require(grip.W==(int)Math.Floor(19*scale+0.5) && grip.H==(int)Math.Floor(113*scale+0.5),
                        "Custom grip dimensions not applied: "+grip);
                string swatch=Color(h,app.Id,grip,false,paper,sub);
                Console.WriteLine("Custom grip "+grip.W+"x"+grip.H+", sticky paper and handle "+swatch);
            } else {
                ToggleTheme(app,h);
                Pause(app,700);
                PositionAtSide(app,h);
                Box start=Client(h);
                Pause(app,1600);
                Require(!Folded(app,h) && Client(h).Equals(start),"Auto-hide disabled but note snapped or folded");
            }
        } finally {
            if (prev!=IntPtr.Zero) SetThreadDpiAwarenessContext(prev);
        }
    }
    public static void Together(Process app,IntPtr first,IntPtr second) {
        Check(first,app.Id);
        Check(second,app.Id);
        Require(first!=second && (GetWindowLongW(second,-20)&8)!=0,"Missing new pinned note");
        IntPtr prev=SetThreadDpiAwarenessContext((IntPtr)(-4));
        try {
            Tap(app,second,56,16);
            Pause(app,450);
            Require((GetWindowLongW(second,-20)&8)==0 && (GetWindowLongW(first,-20)&8)!=0,"Pin state leaked across windows");
            Tap(app,second,56,16);
            Pause(app,450);
            Require((GetWindowLongW(second,-20)&8)!=0,"Cannot restore second pin");
            PrepareFolded(app,first);
            Box note=Client(first);
            Box a=LocalGrip(app,first);
            string before=Color(first,app.Id,a,false);
            ToggleTheme(app,second);
            Pause(app,870);
            string after=Color(first,app.Id,LocalGrip(app,first),false);
            Require(before!=after,"Folded note did not follow the new mode");
            Move(second,app.Id,note.L,note.T,note.W,note.H);
            Stopwatch timer=Stopwatch.StartNew();
            while(!Folded(app,second) && timer.ElapsedMilliseconds<4500) Pause(app,50);
            Pause(app,290);
            Box b=LocalGrip(app,second);
            Require(Client(second).Equals(note),"Expected both open windows at the same location");
            Require(b.B<a.T || b.T>a.B,"Grips overlap");
            Require(Color(first,app.Id,a,false)==after && Color(second,app.Id,b,false)==after,"Grips diverged");
            Console.WriteLine("Separate pin states, folded theme "+before+" to "+after+" and two non-overlapping grips passed");
        } finally {
            if (prev!=IntPtr.Zero) SetThreadDpiAwarenessContext(prev);
        }
    }
    public static void Exercise(Process app, IntPtr h) {
        int pid=app.Id;
        Check(h,pid);
        IntPtr prev = SetThreadDpiAwarenessContext((IntPtr)(-4));
        IntPtr shape = CreateRectRgn(0,0,0,0);
        try {
            Require((GetWindowLongW(h,-20)&8)!=0,"Expected a new sticky to be topmost");
            Monitor m=new Monitor{Size=Marshal.SizeOf<Monitor>()};
            Require(GetMonitorInfoW(MonitorFromWindow(h,2),ref m),"Missing work area");
            Box work=m.Work;
            double scale=GetDpiForWindow(h)/96.0;
            int width=(int)Math.Round(474*scale),height=(int)Math.Round(306*scale);
            int depth=(int)Math.Floor(14*scale+0.5), length=(int)Math.Floor(68*scale+0.5);
            Require(work.W>width*2+60 || work.H>height*2+60, "Test needs more screen space");
            Tap(app,h,56,16);
            Pause(app,440);
            Require((GetWindowLongW(h,-20)&8)==0,"Unpin failed");
            Tap(app,h,56,16);
            Pause(app,440);
            Require((GetWindowLongW(h,-20)&8)!=0,"Pin failed");
            Console.WriteLine("Default pin, unpin and repin passed");
            string previous=null;
            foreach (var edge in new[]{"Left","Top","Right","Bottom"}) {
                bool top=edge=="Top", side=edge=="Left"||edge=="Right";
                int x=side?(edge=="Left"?work.L+6:work.R-width-6):work.L+28;
                int y=side?work.T+28:(top?work.T+6:work.B-height);
                Move(h,pid,x,y,width,height);
                Stopwatch timer=Stopwatch.StartNew();
                int closing=0,opening=0,last=width+height;
                do {
                    Pause(app,12);
                    if (GetWindowRgn(h,shape)<=1) continue;
                    if (edge=="Bottom") break;
                    Require(GetRgnBox(shape,out Box sample)>1,"Missing fold sample");
                    int span=sample.W+sample.H;
                    Require(span<=last && span>=length+depth,"Unexpected shrink "+sample);
                    if (span==length+depth) break;
                    if (span<last) closing++;
                    last=span;
                } while(timer.ElapsedMilliseconds < (edge=="Bottom"?1150:4800));
                Box client=Client(h);
                if (edge=="Bottom") {
                    Require(GetWindowRgn(h,shape)<=1,"Bottom must not collapse");
                    Console.WriteLine("Bottom stayed expanded");
                    continue;
                }
                Box b,outer;
                Require(GetWindowRgn(h,shape)>1,edge+" did not fold at "+client+" in "+work);
                Require(GetRgnBox(shape,out b)>1,"Missing grip region");
                Require(GetWindowRect(h,out outer),"No frame");
                int corners=(PtInRegion(shape,b.L,b.T)?1:0) | (PtInRegion(shape,b.R-1,b.T)?2:0)
                          | (PtInRegion(shape,b.L,b.B-1)?4:0) | (PtInRegion(shape,b.R-1,b.B-1)?8:0);
                Require(corners==(top?3:edge=="Left"?5:10),edge+" wrong square corners "+corners);
                Require(b.W==(top?length:depth) && b.H==(top?depth:length),"Wrong grip dimensions "+b);
                Require(top?outer.T+b.T==work.T:edge=="Left"?outer.L+b.L==work.L:outer.L+b.R==work.R,
                        edge+" grip is not flush with work area: "+b+" frame "+outer+" area "+work);
                Require(client.W==width && client.H==height,"Editor was resized");
                Require((GetWindowLongW(h,-20)&8)!=0,"Lost topmost flag");
                b.L+=outer.L-client.L; b.R+=outer.L-client.L;
                b.T+=outer.T-client.T; b.B+=outer.T-client.T;
                Pause(app,220);
                string color=Color(h,pid,b,top);
                Require(previous!=color,"Switching modes must change the grip color");
                previous=color;
                int at=((b.T+b.H/2)<<16)|(b.L+b.W/2);
                Check(h,pid);
                if (top) {
                    Require(PostMessageW(h,0x201,(IntPtr)1,(IntPtr)at),"Failed grip click");
                    PostMessageW(h,0x202,IntPtr.Zero,(IntPtr)at);
                } else {
                    HoverGrip(app,h,b);
                }
                timer.Restart();
                last=length+depth;
                // Windows may report no region during a transition between two clips.
                // Require consecutive samples instead of racing an immediate second read.
                int expanded=0;
                while(timer.ElapsedMilliseconds<2200) {
                    if (GetWindowRgn(h,shape)<=1) {
                        if (++expanded==2) break;
                        Pause(app,12);
                        continue;
                    }
                    expanded=0;
                    Require(GetRgnBox(shape,out Box sample)>1,"Missing unfold sample");
                    int span=sample.W+sample.H;
                    // During SetWindowRgn(NULL) Windows can briefly return the
                    // entire non-client frame before reporting no region.
                    bool restoredFrame=sample.L==0 && sample.T==0 && sample.W==outer.W && sample.H==outer.H;
                    Require(span>=last && ((sample.W<=width && sample.H<=height) || restoredFrame),
                            "Unexpected expansion "+sample+" in "+outer);
                    if (restoredFrame && last!=span) Console.WriteLine(edge+" restored OS frame "+sample);
                    if (span>last && span<width+height) opening++;
                    last=span;
                    Pause(app,12);
                }
                Console.WriteLine(edge+" intermediate frames "+closing+" closing, "+opening+" opening");
                Require(expanded==2,edge+" did not restore within "+timer.ElapsedMilliseconds+"ms, final clip span "+last);
                Require(Client(h).Equals(client),"Lost original geometry");
                Move(h,pid,work.L+(work.W-width)/2,work.T+(work.H-height)/2,width,height);
                Pause(app,850);
                Require(GetWindowRgn(h,shape)<=1,"Dragging away must undock");
                Console.WriteLine(edge+" "+b.W+"x"+b.H+" "+color+" corners, size, restore and undock passed");
                if (edge!="Right") {
                    ToggleTheme(app,h);
                    Pause(app,650);
                }
            }
        } finally {
            DeleteObject(shape);
            if (prev!=IntPtr.Zero) SetThreadDpiAwarenessContext(prev);
        }
    }
}
"@
}
