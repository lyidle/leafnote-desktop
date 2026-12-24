using System;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

// Send messages to the isolated test window only. No foreground activation,
// global input injection, cursor movement or system-wide keyboard shortcuts.
public static class CaptionProbe
{
    [StructLayout(LayoutKind.Sequential)] struct Box { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] struct Point { public int X, Y; }
    delegate bool EnumCallback(IntPtr window, IntPtr context);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumCallback visit, IntPtr context);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder name, int size);
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h, out Box bounds);
    [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr h);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h, ref Point point);
    [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr h, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] static extern IntPtr SendMessageTimeoutW(IntPtr h, uint msg, IntPtr w, IntPtr l, uint flags, uint ms, out IntPtr result);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out int pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);

    public static IntPtr Find(int pid)
    {
        var result = IntPtr.Zero;
        EnumWindows((h, data) => {
            GetWindowThreadProcessId(h, out int owner);
            if (owner != pid || !IsWindowVisible(h)) return true;
            var name = new StringBuilder(128);
            GetClassName(h, name, name.Capacity);
            if (name.ToString() != "Zed::Window") return true;
            result = h;
            return false;
        }, IntPtr.Zero);
        return result;
    }

    static IntPtr Pack(Point p) => (IntPtr)((p.Y << 16) | (p.X & 65535));

    static void Check(IntPtr h, int pid)
    {
        GetWindowThreadProcessId(h, out int owner);
        if (owner != pid || !IsWindowVisible(h)) throw new Exception("Unowned or missing QA window");
    }

    static void Send(IntPtr h, int pid, uint msg, int w = 0, IntPtr l = default)
    {
        Check(h, pid);
        if (!PostMessageW(h, msg, (IntPtr)w, l)) throw new Exception("Cannot post window message");
    }

    public static void Escape(IntPtr h, int pid)
    {
        Send(h, pid, 0x100, 27, (IntPtr)0x10001);
        Thread.Sleep(60);
        Send(h, pid, 0x101, 27, (IntPtr)(-1073676287));
    }

    public static void Restore(IntPtr h, int pid) => Send(h, pid, 0x112, 0xF120);

    // 34 logical pixels per control. Track the pointer through GPUI's hit map
    // before asking Windows which caption button owns the coordinates.
    public static int Hit(IntPtr h, int pid, int index, bool click = false, bool client = false)
    {
        Check(h, pid);
        var previous = SetThreadDpiAwarenessContext((IntPtr)(-4));
        try {
            if (!GetClientRect(h, out var bounds)) throw new Exception("Missing client bounds");
            double scale = GetDpiForWindow(h) / 96.0;
            var p = new Point { X = bounds.Right - (int)Math.Round(scale * (17 + 34 * index)), Y = (int)Math.Round(scale * 16) };
            var screen = p;
            if (!ClientToScreen(h, ref screen)) throw new Exception("Missing origin");
            for (int n = 3; n >= 0; n--) {
                var motion = p;
                motion.X -= n;
                Send(h, pid, 0x200, 0, Pack(motion));
                Thread.Sleep(48);
            }
            if (SendMessageTimeoutW(h, 0x84, IntPtr.Zero, Pack(screen), 2, 2000, out var part) == IntPtr.Zero)
                throw new Exception("WM_NCHITTEST timeout");
            int hit = part.ToInt32();
            if (!click) return hit;
            int expected = index == 0 ? 20 : index == 1 ? 9 : 8;
            if (hit != expected) throw new Exception($"Wrong hit test: got {hit}, expected {expected}");
            if (client) {
                Send(h, pid, 0x201, 1, Pack(p));
                Thread.Sleep(65);
                Send(h, pid, 0x202, 0, Pack(p));
            } else {
                Send(h, pid, 0xA1, hit, Pack(screen));
                Thread.Sleep(65);
                Send(h, pid, 0xA2, hit, Pack(screen));
            }
            return hit;
        } finally {
            if (previous != IntPtr.Zero) SetThreadDpiAwarenessContext(previous);
        }
    }
}
