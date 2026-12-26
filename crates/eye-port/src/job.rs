//! 子のプロセスを、閉じると中のプロセスが止まる箱（Job Object）に入れる。
//!
//! 画面のプロセスが落ちたときに目が残らないように、目をこの箱に入れる。
//! 箱は `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` を立てた Job Object で、最後のハンドルが閉じると中のプロセスを止める。
//! プロセスが落ちてもOSがハンドルを閉じるので、目が自分の親を見張る必要はない。
//!
//! std にも libc にも Job Object のAPIが無いので、Win32 の関数と構造体をここで宣言する。
//! `windows` はビルドが重く、この crate に依存する `app` は頻繁にビルドするため、依存に加えない。
//! `unsafe` はこのモジュールだけに閉じ込め、外には箱を作る関数と、子を入れる関数だけを出す。
//! 構造体の欄と大きさは Windows SDK の `JOBOBJECT_EXTENDED_LIMIT_INFORMATION` に合わせ、下のテストで大きさと位置を確かめる。
#![cfg_attr(
    windows,
    expect(
        unsafe_code,
        reason = "the Win32 job object API is called through unsafe extern"
    )
)]

#[cfg(windows)]
mod platform {
    use std::ffi::c_void;
    use std::io;
    use std::mem::{size_of, zeroed};
    use std::os::windows::io::AsRawHandle;

    /// Win32 のハンドル。
    type Handle = *mut c_void;
    /// Win32 の `BOOL`。
    type Bool = i32;
    /// Win32 の `DWORD`。
    type Dword = u32;

    /// `JobObjectExtendedLimitInformation`（`JOBOBJECTINFOCLASS` の9）。
    const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION: Dword = 9;
    /// 箱の最後のハンドルが閉じたら、中のプロセスを止める。
    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: Dword = 0x0000_2000;

    /// Windows SDK の `JOBOBJECT_BASIC_LIMIT_INFORMATION`。
    #[repr(C)]
    struct BasicLimitInformation {
        per_process_user_time_limit: i64,
        per_job_user_time_limit: i64,
        limit_flags: Dword,
        minimum_working_set_size: usize,
        maximum_working_set_size: usize,
        active_process_limit: Dword,
        affinity: usize,
        priority_class: Dword,
        scheduling_class: Dword,
    }

    /// Windows SDK の `IO_COUNTERS`。
    #[repr(C)]
    struct IoCounters {
        read_operation_count: u64,
        write_operation_count: u64,
        other_operation_count: u64,
        read_transfer_count: u64,
        write_transfer_count: u64,
        other_transfer_count: u64,
    }

    /// Windows SDK の `JOBOBJECT_EXTENDED_LIMIT_INFORMATION`。
    #[repr(C)]
    struct ExtendedLimitInformation {
        basic_limit_information: BasicLimitInformation,
        io_info: IoCounters,
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory_used: usize,
        peak_job_memory_used: usize,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateJobObjectW(attributes: *mut c_void, name: *const u16) -> Handle;
        fn SetInformationJobObject(
            job: Handle,
            information_class: Dword,
            information: *const c_void,
            length: Dword,
        ) -> Bool;
        fn AssignProcessToJobObject(job: Handle, process: Handle) -> Bool;
        fn CloseHandle(handle: Handle) -> Bool;
    }

    /// 閉じたら中のプロセスを止める箱。
    ///
    /// この値を落とすと箱のハンドルを閉じるので、入れたプロセスは止まる。
    pub struct Job {
        handle: Handle,
    }

    impl Job {
        /// 空の箱を作る。
        pub fn create() -> io::Result<Self> {
            // SAFETY: 引数はどちらも null でよい（名前無し・既定の属性）。
            // 返ったハンドルはこの型が1つだけ持ち、`Drop` で閉じる。
            let handle = unsafe { CreateJobObjectW(std::ptr::null_mut(), std::ptr::null()) };
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            let job = Self { handle };
            job.kill_on_close()?;
            Ok(job)
        }

        /// 箱の最後のハンドルが閉じたら中のプロセスを止める制限を立てる。
        fn kill_on_close(&self) -> io::Result<()> {
            // SAFETY: 全欄が0の `ExtendedLimitInformation` は有効な値。この後、制限を1つだけ立てる。
            let mut information: ExtendedLimitInformation = unsafe { zeroed() };
            information.basic_limit_information.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let length = u32::try_from(size_of::<ExtendedLimitInformation>())
                .expect("the limit information fits in a DWORD");
            // SAFETY: `information` はこの関数の生きたローカル変数で、`length` はその大きさ。
            let ok = unsafe {
                SetInformationJobObject(
                    self.handle,
                    JOB_OBJECT_EXTENDED_LIMIT_INFORMATION,
                    (&raw const information).cast(),
                    length,
                )
            };
            if ok == 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(())
            }
        }

        /// `child` をこの箱に入れる。箱を閉じると、入れたプロセスは止まる。
        pub fn assign(&self, child: &std::process::Child) -> io::Result<()> {
            let process = child.as_raw_handle().cast();
            // SAFETY: `self.handle` はこの型が持つ有効な Job Object のハンドル。
            // `process` は生きた子のプロセスハンドルで、この呼び出しの間だけ使う。
            let ok = unsafe { AssignProcessToJobObject(self.handle, process) };
            if ok == 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(())
            }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: `self.handle` は `create` が返したハンドルで、ここで1回だけ閉じる。
            // 最後のハンドルなら、箱の中のプロセスはOSが止める。
            unsafe { CloseHandle(self.handle) };
        }
    }

    // SAFETY: Job Object のハンドルはスレッドをまたいで使える。
    // この型はハンドルを1つ持ち、`Drop` で1回だけ閉じる。
    unsafe impl Send for Job {}

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::mem::offset_of;

        /// 構造体の大きさと欄の位置を、Windows SDK の定義と比べる。欄の位置を比べるのは64ビットだけ。
        #[test]
        fn the_limit_information_matches_the_sdk_layout() {
            #[cfg(target_pointer_width = "64")]
            {
                assert_eq!(size_of::<BasicLimitInformation>(), 64);
                assert_eq!(size_of::<IoCounters>(), 48);
                assert_eq!(size_of::<ExtendedLimitInformation>(), 144);
                assert_eq!(
                    offset_of!(ExtendedLimitInformation, basic_limit_information),
                    0
                );
                assert_eq!(offset_of!(ExtendedLimitInformation, io_info), 64);
                assert_eq!(
                    offset_of!(ExtendedLimitInformation, process_memory_limit),
                    112
                );
                assert_eq!(offset_of!(ExtendedLimitInformation, job_memory_limit), 120);
                assert_eq!(
                    offset_of!(ExtendedLimitInformation, peak_process_memory_used),
                    128
                );
                assert_eq!(
                    offset_of!(ExtendedLimitInformation, peak_job_memory_used),
                    136
                );
            }
            #[cfg(target_pointer_width = "32")]
            {
                assert_eq!(size_of::<BasicLimitInformation>(), 48);
                assert_eq!(size_of::<IoCounters>(), 48);
                assert_eq!(size_of::<ExtendedLimitInformation>(), 112);
            }
        }
    }
}

#[cfg(windows)]
pub use platform::Job;

#[cfg(not(windows))]
mod platform {
    use std::io;

    /// Job Object を持たない環境。製品は Windows だけなので、作れないことを明示の誤りにする。
    pub struct Job;

    impl Job {
        pub fn create() -> io::Result<Self> {
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "the job object is only supported on Windows",
            ))
        }

        pub fn assign(&self, _child: &std::process::Child) -> io::Result<()> {
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "the job object is only supported on Windows",
            ))
        }
    }
}

#[cfg(not(windows))]
pub use platform::Job;
