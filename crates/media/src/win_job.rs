/// Windows Job Object guard ensuring FFmpeg process trees terminate reliably when a Tokio future
/// is cancelled or dropped (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, PRD §22.3).
pub struct ChildJobGuard {
    #[cfg(target_os = "windows")]
    job_handle: isize,
}

impl ChildJobGuard {
    #[cfg(target_os = "windows")]
    pub fn attach(pid: Option<u32>) -> Self {
        let Some(pid) = pid else {
            return Self { job_handle: 0 };
        };
        const PROCESS_SET_QUOTA: u32 = 0x0100;
        const PROCESS_TERMINATE: u32 = 0x0001;
        const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS: u32 = 9;
        const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;

        #[repr(C)]
        #[derive(Default)]
        #[allow(non_snake_case)]
        struct JOBOBJECT_BASIC_LIMIT_INFORMATION {
            PerProcessUserTimeLimit: i64,
            PerJobUserTimeLimit: i64,
            LimitFlags: u32,
            MinimumWorkingSetSize: usize,
            MaximumWorkingSetSize: usize,
            ActiveProcessLimit: u32,
            Affinity: usize,
            PriorityClass: u32,
            SchedulingClass: u32,
        }
        #[repr(C)]
        #[derive(Default)]
        #[allow(non_snake_case)]
        struct IO_COUNTERS {
            ReadOperationCount: u64,
            WriteOperationCount: u64,
            OtherOperationCount: u64,
            ReadTransferCount: u64,
            WriteTransferCount: u64,
            OtherTransferCount: u64,
        }
        #[repr(C)]
        #[derive(Default)]
        #[allow(non_snake_case)]
        struct JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
            BasicLimitInformation: JOBOBJECT_BASIC_LIMIT_INFORMATION,
            IoInfo: IO_COUNTERS,
            ProcessMemoryLimit: usize,
            JobMemoryLimit: usize,
            PeakProcessMemoryUsed: usize,
            PeakJobMemoryUsed: usize,
        }

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn CreateJobObjectW(lpJobAttributes: *const std::ffi::c_void, lpName: *const u16) -> isize;
            fn SetInformationJobObject(
                hJob: isize,
                JobObjectInformationClass: u32,
                lpJobObjectInformation: *const std::ffi::c_void,
                cbJobObjectInformationLength: u32,
            ) -> i32;
            fn OpenProcess(dwDesiredAccess: u32, bInheritHandle: i32, dwProcessId: u32) -> isize;
            fn AssignProcessToJobObject(hJob: isize, hProcess: isize) -> i32;
            fn CloseHandle(hObject: isize) -> i32;
        }

        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job == 0 {
                return Self { job_handle: 0 };
            }
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let set_ok = SetInformationJobObject(
                job,
                JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS,
                (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if set_ok == 0 {
                CloseHandle(job);
                return Self { job_handle: 0 };
            }
            let proc = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid);
            if proc != 0 {
                let _ = AssignProcessToJobObject(job, proc);
                CloseHandle(proc);
            }
            Self { job_handle: job }
        }
    }

    #[cfg(not(target_os = "windows"))]
    pub fn attach(_pid: Option<u32>) -> Self {
        Self {}
    }
}

impl Drop for ChildJobGuard {
    fn drop(&mut self) {
        #[cfg(target_os = "windows")]
        if self.job_handle != 0 {
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn CloseHandle(hObject: isize) -> i32;
            }
            unsafe {
                CloseHandle(self.job_handle);
            }
            self.job_handle = 0;
        }
    }
}

