# Only inspect a process started by the measurement script. MainWindowHandle
# excludes hidden windows, so use the native handle to close a hidden run.
if (!("LeafNoteWindowProbe" -as [type])) {
    Add-Type -TypeDefinition @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class LeafNoteWindowProbe {
    private delegate bool Visitor(IntPtr handle, IntPtr state);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] private static extern int GetWindowLongW(IntPtr h, int index);
    public static bool NoActivate(IntPtr h) { return (GetWindowLongW(h,-20) & 0x08000000) != 0; }
    [DllImport("user32.dll")] public static extern uint GetCaretBlinkTime();
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h,IntPtr dc,uint flags);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr mode);
    [DllImport("user32.dll")] private static extern bool EnumWindows(Visitor callback, IntPtr state);
    [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr handle, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern int GetWindowText(IntPtr handle, StringBuilder s, int n);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern int GetClassName(IntPtr handle, StringBuilder s, int n);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr handle);
    [DllImport("user32.dll")] private static extern bool PostMessage(IntPtr h, uint m, IntPtr a, IntPtr b);
    public static string Title(IntPtr h) {
        var buf = new StringBuilder(1024);
        GetWindowText(h, buf, 1024);
        return buf.ToString();
    }
    public static string Class(IntPtr h) {
        var buf = new StringBuilder(256);
        GetClassName(h, buf, 256);
        return buf.ToString();
    }
    public static IntPtr[] Owned(int pid) {
        var windows = new List<IntPtr>();
        EnumWindows((h, _) => {
            uint who; GetWindowThreadProcessId(h, out who);
            if (who==pid) windows.Add(h);
            return true;
        }, IntPtr.Zero);
        return windows.ToArray();
    }
    [DllImport("user32.dll", EntryPoint="PostMessageW", ExactSpelling=true)]
    private static extern bool PostMessageW(IntPtr h, uint m, IntPtr a, IntPtr b);
    // Exercise Windows UTF-16 character input on the test app only, without
    // taking global keyboard focus or modifying the clipboard.
    public static bool SampleInput(IntPtr h, int pid, string sample) {
        if (Class(h) != "Zed::Window") return false;
        foreach (char c in sample) {
            uint who;
            GetWindowThreadProcessId(h, out who);
            if (who != pid || !PostMessageW(h, 0x0102, (IntPtr)(int)c, (IntPtr)1)) return false;
        }
        return true;
    }
    [StructLayout(LayoutKind.Sequential)]
    private struct PageInfo {
        public IntPtr Address, Flags;
    }
    [DllImport("kernel32.dll", SetLastError=true)]
    private static extern bool K32QueryWorkingSetEx(IntPtr process, [In,Out] PageInfo[] pages, uint bytes);
    // Count already resident pages of the test executable's mapping. Query
    // only page metadata, without accessing any page contents or faulting
    // the embedded font and resources into the target's working set.
    public static long ResidentImageBytes(System.Diagnostics.Process process) {
        var image = process.MainModule;
        if (image == null || image.ModuleMemorySize < 1 || image.ModuleMemorySize > 128*1024*1024)
            return -1;
        int step = Environment.SystemPageSize;
        int count = (image.ModuleMemorySize + step - 1) / step;
        var pages = new PageInfo[count];
        for (int i=0; i<count; i++) pages[i].Address = IntPtr.Add(image.BaseAddress, i*step);
        if (!K32QueryWorkingSetEx(process.Handle, pages, (uint)(count * 2 * IntPtr.Size))) return -1;
        long bytes=0;
        foreach (var page in pages) if ((page.Flags.ToInt64() & 1) != 0) bytes+=step;
        return bytes;
    }
    public static bool Close(IntPtr h, int pid) {
        uint who; GetWindowThreadProcessId(h, out who);
        return who==pid && PostMessage(h, 0x0010, IntPtr.Zero, IntPtr.Zero);
    }
}
"@
}
if (!('LeafNoteIoProbe' -as [type])) {
    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class LeafNoteIoProbe {
    [StructLayout(LayoutKind.Sequential)]
    public struct Counters {
        public ulong Reads, Writes, Other, ReadBytes, WrittenBytes, OtherBytes;
    }
    [DllImport("kernel32.dll", SetLastError = true)]
    public static extern bool GetProcessIoCounters(IntPtr handle, out Counters counters);
}
"@
}
