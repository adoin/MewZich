using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Text;

// Independent, fail-closed Windows process-tree resource launcher.
public static class ResourceJob {
    [StructLayout(LayoutKind.Sequential)] struct STARTUPINFO {
        public uint cb; public IntPtr reserved, desktop, title;
        public uint x,y,xSize,ySize,xChars,yChars,fill,flags;
        public ushort show,reserved2; public IntPtr reservedPtr,input,output,error;
    }
    [StructLayout(LayoutKind.Sequential)] struct PROCESS_INFORMATION { public IntPtr process,thread; public uint pid,tid; }
    [StructLayout(LayoutKind.Sequential)] struct BASIC_LIMIT {
        public long processTime,jobTime; public uint flags; public UIntPtr minWorking,maxWorking;
        public uint activeProcesses; public UIntPtr affinity; public uint priority,scheduling;
    }
    [StructLayout(LayoutKind.Sequential)] struct IO_COUNTERS { public ulong a,b,c,d,e,f; }
    [StructLayout(LayoutKind.Sequential)] struct EXTENDED_LIMIT {
        public BASIC_LIMIT basic; public IO_COUNTERS io;
        public UIntPtr processMemory,jobMemory,peakProcess,peakJob;
    }
    [StructLayout(LayoutKind.Sequential)] struct CPU_LIMIT { public uint flags,rate; }
    [DllImport("kernel32.dll", SetLastError=true, CharSet=CharSet.Unicode)] static extern IntPtr CreateJobObject(IntPtr attributes,string name);
    [DllImport("kernel32.dll", SetLastError=true)] static extern bool SetInformationJobObject(IntPtr job,int info,IntPtr data,uint length);
    [DllImport("kernel32.dll", SetLastError=true)] static extern bool AssignProcessToJobObject(IntPtr job,IntPtr process);
    [DllImport("kernel32.dll", SetLastError=true, CharSet=CharSet.Unicode)] static extern bool CreateProcess(string application,StringBuilder command,IntPtr pa,IntPtr ta,bool inherit,uint flags,IntPtr env,string cwd,ref STARTUPINFO startup,out PROCESS_INFORMATION process);
    [DllImport("kernel32.dll", SetLastError=true)] static extern uint ResumeThread(IntPtr thread);
    [DllImport("kernel32.dll", SetLastError=true)] static extern uint WaitForSingleObject(IntPtr handle,uint milliseconds);
    [DllImport("kernel32.dll", SetLastError=true)] static extern bool GetExitCodeProcess(IntPtr process,out uint code);
    [DllImport("kernel32.dll", SetLastError=true)] static extern bool TerminateProcess(IntPtr process,uint code);
    [DllImport("kernel32.dll", SetLastError=true)] static extern bool CloseHandle(IntPtr handle);
    [DllImport("kernel32.dll")] static extern IntPtr GetCurrentProcess();
    [DllImport("kernel32.dll", SetLastError=true)] static extern bool GetProcessAffinityMask(IntPtr process,out UIntPtr available,out UIntPtr system);
    static void Check(bool success) { if(!success) throw new Win32Exception(Marshal.GetLastWin32Error()); }
    static void Configure<T>(IntPtr job,int kind,T value) where T:struct {
        int size=Marshal.SizeOf(typeof(T)); IntPtr pointer=Marshal.AllocHGlobal(size);
        try { Marshal.StructureToPtr(value,pointer,false); Check(SetInformationJobObject(job,kind,pointer,(uint)size)); }
        finally { Marshal.FreeHGlobal(pointer); }
    }
    public static int Run(string executable,string arguments,string cwd,int cpuPercent,int cores,int memoryMiB) {
        if(cpuPercent<1 || cpuPercent>100 || cores<1 || memoryMiB<64) throw new ArgumentOutOfRangeException("Invalid resource limit");
        IntPtr job=CreateJobObject(IntPtr.Zero,null); Check(job!=IntPtr.Zero);
        PROCESS_INFORMATION process=new PROCESS_INFORMATION(); bool resumed=false;
        try {
            // Create suspended: no child instruction executes before all limits and assignment succeed.
            var startup=new STARTUPINFO(); startup.cb=(uint)Marshal.SizeOf(typeof(STARTUPINFO));
            Check(CreateProcess(executable,new StringBuilder("\""+executable+"\" "+arguments),IntPtr.Zero,IntPtr.Zero,true,0x4|0x4000,IntPtr.Zero,cwd,ref startup,out process));
            UIntPtr available,system; Check(GetProcessAffinityMask(GetCurrentProcess(),out available,out system));
            ulong mask=0,allowed=available.ToUInt64(); int selected=0;
            for(int i=0;i<IntPtr.Size*8 && selected<cores;i++) if((allowed&(1UL<<i))!=0) { mask|=1UL<<i; selected++; }
            if(selected!=cores) throw new InvalidOperationException("Requested logical processors unavailable");
            var limit=new EXTENDED_LIMIT(); limit.basic.flags=0x2000|0x200|0x10|0x20;
            limit.basic.affinity=new UIntPtr(mask); limit.basic.priority=0x4000;
            limit.jobMemory=new UIntPtr(checked((ulong)memoryMiB*1024*1024));
            Configure(job,9,limit);
            Configure(job,15,new CPU_LIMIT {flags=0x1|0x4,rate=(uint)cpuPercent*100});
            Check(AssignProcessToJobObject(job,process.process));
            Check(ResumeThread(process.thread)!=uint.MaxValue); resumed=true;
            Check(WaitForSingleObject(process.process,uint.MaxValue)==0);
            uint code; Check(GetExitCodeProcess(process.process,out code)); return unchecked((int)code);
        } finally {
            if(process.process!=IntPtr.Zero && !resumed) TerminateProcess(process.process,1);
            if(process.thread!=IntPtr.Zero) CloseHandle(process.thread);
            if(process.process!=IntPtr.Zero) CloseHandle(process.process);
            CloseHandle(job); // KILL_ON_JOB_CLOSE includes descendants, even if the launcher fails.
        }
    }
}
