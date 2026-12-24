using System;
using System.Text;
using System.ComponentModel;
using System.Runtime.InteropServices;

// One temporary Win32 desktop per acceptance run. Never activate it.
public sealed class QaDesktop : IDisposable {
    const uint ReadObjects = 1, CreateWindows = 2, Enumerate = 64, WriteObjects = 128;
    const uint NoWindow = 0x08000000, Suspended = 4, KillOnClose = 0x2000;
    const int ObjectName = 2;

    [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)]
    struct Startup {
        public int Size;
        public string Reserved, Desktop, Title;
        public uint X,Y,XSize,YSize,XChars,YChars,Fill,Flags;
        public short Show,ReservedBytes;
        public IntPtr ReservedData,Input,Output,Error;
    }

    [StructLayout(LayoutKind.Sequential)]
    struct Child {
        public IntPtr Process, Thread;
        public int ProcessId, ThreadId;
    }

    [DllImport("user32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    static extern IntPtr CreateDesktopW(string name, IntPtr device, IntPtr mode, uint flags, uint access, IntPtr security);
    [DllImport("user32.dll", SetLastError=true)] static extern IntPtr OpenInputDesktop(uint flags, bool inherit, uint access);
    [DllImport("user32.dll", SetLastError=true)] static extern IntPtr GetThreadDesktop(uint thread);
    [DllImport("user32.dll")] static extern bool CloseDesktop(IntPtr desktop);
    [DllImport("user32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    static extern bool GetUserObjectInformationW(IntPtr obj,int info,StringBuilder name,int bytes,out int needed);
    [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    static extern bool CreateProcessW(string exe, StringBuilder command, IntPtr procAttr, IntPtr threadAttr,
        bool inherit, uint options, IntPtr environment, string cwd, ref Startup startup, out Child child);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);
    [DllImport("kernel32.dll", SetLastError=true)] static extern uint WaitForSingleObject(IntPtr handle, uint milliseconds);
    [DllImport("kernel32.dll", SetLastError=true)] static extern bool GetExitCodeProcess(IntPtr process, out uint status);

    static void Check(bool ok) {
        if (!ok) throw new Win32Exception(Marshal.GetLastWin32Error());
    }
    static string Name(IntPtr desktop) {
        Check(desktop != IntPtr.Zero);
        var text=new StringBuilder(256);
        Check(GetUserObjectInformationW(desktop, ObjectName, text, 512, out _));
        return text.ToString();
    }
    public static string Input() {
        IntPtr input=OpenInputDesktop(0,false,ReadObjects);
        try { return Name(input); } finally { if (input!=IntPtr.Zero) CloseDesktop(input); }
    }
    public static string Current() { return Name(GetThreadDesktop(GetCurrentThreadId())); }

    [StructLayout(LayoutKind.Sequential)]
    struct JobLimits {
        public long ProcessTime, JobTime;
        public uint Flags;
        public UIntPtr Minimum, Maximum;
        public uint ActiveProcesses;
        public UIntPtr Affinity;
        public uint Priority, Scheduling;
        public ulong Reads, Writes, Other, BytesRead, BytesWritten, OtherBytes;
        public UIntPtr ProcessMemory, JobMemory, PeakProcess, PeakJob;
    }
    [DllImport("kernel32.dll", SetLastError=true)] static extern IntPtr CreateJobObjectW(IntPtr security,IntPtr name);
    [DllImport("kernel32.dll", SetLastError=true)]
    static extern bool SetInformationJobObject(IntPtr job,int kind,ref JobLimits limits,int size);
    [DllImport("kernel32.dll", SetLastError=true)] static extern bool AssignProcessToJobObject(IntPtr job, IntPtr process);
    [DllImport("kernel32.dll", SetLastError=true)] static extern uint ResumeThread(IntPtr thread);
    [DllImport("kernel32.dll")] static extern bool TerminateProcess(IntPtr process, uint status);
    delegate bool WindowVisitor(IntPtr window, IntPtr data);
    [DllImport("user32.dll")] static extern bool EnumDesktopWindows(IntPtr desktop, WindowVisitor visit, IntPtr data);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);

    IntPtr desktop, job, child;
    readonly string id="NativeQA_"+Guid.NewGuid().ToString("N");
    public bool SawWindows { get; private set; }

    public static void RequireIsolated(string expected) {
        if (String.IsNullOrEmpty(expected) || !expected.StartsWith("NativeQA_",StringComparison.Ordinal)
            || expected!=Current() || String.Equals(expected,Input(),StringComparison.OrdinalIgnoreCase))
            throw new InvalidOperationException("QA desktop unavailable. No tests were started on the input desktop.");
    }

    public QaDesktop(string script,string action,string folder,string cwd) {
        if (String.Equals(id,Input(),StringComparison.OrdinalIgnoreCase)) throw new InvalidOperationException("Input desktop");
        try {
            desktop=CreateDesktopW(id,IntPtr.Zero,IntPtr.Zero,0,ReadObjects|CreateWindows|Enumerate|WriteObjects,IntPtr.Zero);
            Check(desktop!=IntPtr.Zero);
            if (Name(desktop)!=id) throw new InvalidOperationException("Unexpected QA desktop");
            job=CreateJobObjectW(IntPtr.Zero,IntPtr.Zero);
            Check(job!=IntPtr.Zero);
            var limits=new JobLimits { Flags=KillOnClose };
            Check(SetInformationJobObject(job,9,ref limits,Marshal.SizeOf<JobLimits>()));
            var start=new Startup { Size=Marshal.SizeOf<Startup>(), Desktop=@"WinSta0\"+id };
            string exe=Environment.ProcessPath;
            string args=$"\"{exe}\" -NoLogo -NoProfile -NonInteractive -WindowStyle Hidden -File \"{script}\" -Action {action} -Folder \"{folder}\" -Worker {id}";
            Check(CreateProcessW(exe,new StringBuilder(args),IntPtr.Zero,IntPtr.Zero,false,NoWindow|Suspended,
                IntPtr.Zero,cwd,ref start,out Child info));
            child=info.Process;
            try {
                // Do not resume the new worker unless we own its entire process tree.
                if (!AssignProcessToJobObject(job,child)) {
                    var error=new Win32Exception(Marshal.GetLastWin32Error());
                    TerminateProcess(child,1);
                    throw error;
                }
                Check(ResumeThread(info.Thread)!=UInt32.MaxValue);
            } finally { CloseHandle(info.Thread); }
        } catch { Dispose(); throw; }
    }

    public bool Finished() {
        uint status=WaitForSingleObject(child,400);
        if (status==0) return true;
        Check(status==258);
        if (!SawWindows)
            EnumDesktopWindows(desktop,(window,data) => {
                SawWindows=IsWindowVisible(window);
                return !SawWindows;
            },IntPtr.Zero);
        return false;
    }
    public uint ExitCode() {
        Check(GetExitCodeProcess(child,out uint result));
        return result;
    }
    public void Dispose() {
        if (job!=IntPtr.Zero) { CloseHandle(job); job=IntPtr.Zero; }
        if (child!=IntPtr.Zero) { CloseHandle(child); child=IntPtr.Zero; }
        if (desktop!=IntPtr.Zero) { CloseDesktop(desktop); desktop=IntPtr.Zero; }
    }
}
