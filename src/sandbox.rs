//! OS-level sandbox for the Shell tool (SH-01).
//!
//! Windows: Job Object with kill-on-close, active-process and job-memory limits.
//! Linux: Landlock ruleset restricting filesystem writes to the authorized root.
//! Other platforms: unsupported and fail closed when `--sandbox` is requested.
use std::path::Path;
use std::process::{Child, Command};

#[cfg(windows)]
pub const MEMORY_LIMIT_BYTES: usize = 512 * 1024 * 1024;
#[cfg(windows)]
pub const ACTIVE_PROCESS_LIMIT: u32 = 32;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    #[allow(dead_code)]
    Unavailable,
    #[allow(dead_code)]
    Failed,
}

pub struct Sandbox {
    inner: platform::Sandbox,
}

impl Sandbox {
    pub fn supported() -> bool {
        platform::SUPPORTED
    }

    pub fn name() -> &'static str {
        platform::NAME
    }

    pub fn prepare(root: &Path) -> Result<Self, Error> {
        platform::Sandbox::prepare(root).map(|inner| Self { inner })
    }

    pub fn configure_command(&self, command: &mut Command) {
        self.inner.configure_command(command);
    }

    pub fn attach(&self, child: &mut Child) -> Result<(), Error> {
        self.inner.attach(child)
    }

    pub fn terminate(&self) {
        self.inner.terminate();
    }
}

#[cfg(windows)]
mod platform {
    use super::{ACTIVE_PROCESS_LIMIT, Error, MEMORY_LIMIT_BYTES};
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    use std::os::windows::process::CommandExt;
    use std::path::Path;
    use std::process::{Child, Command};
    use std::ptr;

    pub const SUPPORTED: bool = true;
    pub const NAME: &str = "job-object";

    type Handle = *mut c_void;
    const CREATE_SUSPENDED: u32 = 0x0000_0004;
    const JOB_OBJECT_LIMIT_ACTIVE_PROCESS: u32 = 0x0000_0008;
    const JOB_OBJECT_LIMIT_JOB_MEMORY: u32 = 0x0000_0200;
    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;
    const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS: u32 = 9;

    #[repr(C)]
    struct BasicLimitInformation {
        per_process_user_time_limit: i64,
        per_job_user_time_limit: i64,
        limit_flags: u32,
        minimum_working_set_size: usize,
        maximum_working_set_size: usize,
        active_process_limit: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }

    #[repr(C)]
    struct IoCounters {
        read_operation_count: u64,
        write_operation_count: u64,
        other_operation_count: u64,
        read_transfer_count: u64,
        write_transfer_count: u64,
        other_transfer_count: u64,
    }

    #[repr(C)]
    struct ExtendedLimitInformation {
        basic: BasicLimitInformation,
        io: IoCounters,
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory_used: usize,
        peak_job_memory_used: usize,
    }

    impl ExtendedLimitInformation {
        fn new() -> Self {
            Self {
                basic: BasicLimitInformation {
                    per_process_user_time_limit: 0,
                    per_job_user_time_limit: 0,
                    limit_flags: 0,
                    minimum_working_set_size: 0,
                    maximum_working_set_size: 0,
                    active_process_limit: 0,
                    affinity: 0,
                    priority_class: 0,
                    scheduling_class: 0,
                },
                io: IoCounters {
                    read_operation_count: 0,
                    write_operation_count: 0,
                    other_operation_count: 0,
                    read_transfer_count: 0,
                    write_transfer_count: 0,
                    other_transfer_count: 0,
                },
                process_memory_limit: 0,
                job_memory_limit: 0,
                peak_process_memory_used: 0,
                peak_job_memory_used: 0,
            }
        }
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateJobObjectW(attributes: *mut c_void, name: *const u16) -> Handle;
        fn SetInformationJobObject(job: Handle, class: u32, info: *mut c_void, length: u32) -> i32;
        fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
        fn TerminateJobObject(job: Handle, exit_code: u32) -> i32;
        fn CloseHandle(object: Handle) -> i32;
    }

    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtResumeProcess(process: Handle) -> i32;
    }

    pub struct Sandbox {
        job: Handle,
    }

    impl Sandbox {
        pub fn prepare(_root: &Path) -> Result<Self, Error> {
            let job = unsafe { CreateJobObjectW(ptr::null_mut(), ptr::null()) };
            if job.is_null() {
                return Err(Error::Failed);
            }
            let mut limits = ExtendedLimitInformation::new();
            limits.basic.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
                | JOB_OBJECT_LIMIT_ACTIVE_PROCESS
                | JOB_OBJECT_LIMIT_JOB_MEMORY;
            limits.basic.active_process_limit = ACTIVE_PROCESS_LIMIT;
            limits.job_memory_limit = MEMORY_LIMIT_BYTES;
            let ok = unsafe {
                SetInformationJobObject(
                    job,
                    JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS,
                    (&mut limits as *mut ExtendedLimitInformation).cast(),
                    std::mem::size_of::<ExtendedLimitInformation>() as u32,
                )
            };
            if ok == 0 {
                unsafe {
                    CloseHandle(job);
                }
                return Err(Error::Failed);
            }
            Ok(Self { job })
        }

        pub fn configure_command(&self, command: &mut Command) {
            command.creation_flags(CREATE_SUSPENDED);
        }

        pub fn attach(&self, child: &mut Child) -> Result<(), Error> {
            let process = child.as_raw_handle() as Handle;
            if unsafe { AssignProcessToJobObject(self.job, process) } == 0 {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Error::Failed);
            }
            if unsafe { NtResumeProcess(process) } != 0 {
                unsafe {
                    TerminateJobObject(self.job, 1);
                }
                let _ = child.kill();
                let _ = child.wait();
                return Err(Error::Failed);
            }
            Ok(())
        }

        pub fn terminate(&self) {
            unsafe {
                TerminateJobObject(self.job, 1);
            }
        }
    }

    impl Drop for Sandbox {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.job);
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::Error;
    use std::ffi::{CString, c_void};
    use std::fs::File;
    use std::io;
    use std::os::fd::{AsRawFd, FromRawFd};
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::process::CommandExt;
    use std::path::Path;
    use std::process::{Child, Command};

    pub const SUPPORTED: bool = true;
    pub const NAME: &str = "landlock";

    const SYS_LANDLOCK_CREATE_RULESET: usize = 444;
    const SYS_LANDLOCK_ADD_RULE: usize = 445;
    const SYS_LANDLOCK_RESTRICT_SELF: usize = 446;
    const LANDLOCK_CREATE_RULESET_VERSION: usize = 1;
    const LANDLOCK_RULE_PATH_BENEATH: usize = 1;
    const PR_SET_NO_NEW_PRIVS: i32 = 38;
    const O_PATH: i32 = 0x200_000;
    const O_CLOEXEC: i32 = 0x80_000;

    const ACCESS_FS_WRITE_FILE: u64 = 1 << 1;
    const ACCESS_FS_REMOVE_DIR: u64 = 1 << 4;
    const ACCESS_FS_REMOVE_FILE: u64 = 1 << 5;
    const ACCESS_FS_MAKE_CHAR: u64 = 1 << 6;
    const ACCESS_FS_MAKE_DIR: u64 = 1 << 7;
    const ACCESS_FS_MAKE_REG: u64 = 1 << 8;
    const ACCESS_FS_MAKE_SOCK: u64 = 1 << 9;
    const ACCESS_FS_MAKE_FIFO: u64 = 1 << 10;
    const ACCESS_FS_MAKE_BLOCK: u64 = 1 << 11;
    const ACCESS_FS_MAKE_SYM: u64 = 1 << 12;
    const ACCESS_FS_REFER: u64 = 1 << 13;
    const ACCESS_FS_TRUNCATE: u64 = 1 << 14;
    const ACCESS_FS_WRITE_BASE: u64 = ACCESS_FS_WRITE_FILE
        | ACCESS_FS_REMOVE_DIR
        | ACCESS_FS_REMOVE_FILE
        | ACCESS_FS_MAKE_CHAR
        | ACCESS_FS_MAKE_DIR
        | ACCESS_FS_MAKE_REG
        | ACCESS_FS_MAKE_SOCK
        | ACCESS_FS_MAKE_FIFO
        | ACCESS_FS_MAKE_BLOCK
        | ACCESS_FS_MAKE_SYM;

    #[repr(C)]
    struct RulesetAttr {
        handled_access_fs: u64,
    }

    #[repr(C, packed)]
    struct PathBeneathAttr {
        allowed_access: u64,
        parent_fd: i32,
    }

    unsafe extern "C" {
        fn syscall(number: usize, ...) -> isize;
        fn prctl(option: i32, ...) -> i32;
        fn open(pathname: *const std::ffi::c_char, flags: i32, ...) -> i32;
        fn close(fd: i32) -> i32;
    }

    pub struct Sandbox {
        ruleset: File,
    }

    impl Sandbox {
        pub fn prepare(root: &Path) -> Result<Self, Error> {
            let abi = unsafe {
                syscall(
                    SYS_LANDLOCK_CREATE_RULESET,
                    std::ptr::null::<c_void>(),
                    0usize,
                    LANDLOCK_CREATE_RULESET_VERSION,
                )
            };
            if abi < 1 {
                return Err(Error::Unavailable);
            }
            let mut handled = ACCESS_FS_WRITE_BASE;
            if abi >= 2 {
                handled |= ACCESS_FS_REFER;
            }
            if abi >= 3 {
                handled |= ACCESS_FS_TRUNCATE;
            }
            let attr = RulesetAttr {
                handled_access_fs: handled,
            };
            let fd = unsafe {
                syscall(
                    SYS_LANDLOCK_CREATE_RULESET,
                    (&attr as *const RulesetAttr).cast::<c_void>(),
                    std::mem::size_of::<RulesetAttr>(),
                    0usize,
                )
            };
            if fd < 0 {
                return Err(Error::Failed);
            }
            let ruleset = unsafe { File::from_raw_fd(fd as i32) };
            let path = CString::new(root.as_os_str().as_bytes()).map_err(|_| Error::Failed)?;
            let root_fd = unsafe { open(path.as_ptr(), O_PATH | O_CLOEXEC) };
            if root_fd < 0 {
                return Err(Error::Failed);
            }
            let root_file = unsafe { File::from_raw_fd(root_fd) };
            let rule = PathBeneathAttr {
                allowed_access: handled,
                parent_fd: root_file.as_raw_fd(),
            };
            let ret = unsafe {
                syscall(
                    SYS_LANDLOCK_ADD_RULE,
                    ruleset.as_raw_fd(),
                    LANDLOCK_RULE_PATH_BENEATH,
                    (&rule as *const PathBeneathAttr).cast::<c_void>(),
                    0usize,
                )
            };
            if ret != 0 {
                return Err(Error::Failed);
            }
            Ok(Self { ruleset })
        }

        pub fn configure_command(&self, command: &mut Command) {
            let fd = self.ruleset.as_raw_fd();
            unsafe {
                command.pre_exec(move || {
                    if prctl(PR_SET_NO_NEW_PRIVS, 1usize, 0usize, 0usize, 0usize) != 0 {
                        return Err(io::Error::last_os_error());
                    }
                    if syscall(SYS_LANDLOCK_RESTRICT_SELF, fd as usize, 0usize) != 0 {
                        return Err(io::Error::last_os_error());
                    }
                    close(fd);
                    Ok(())
                });
            }
        }

        pub fn attach(&self, _child: &mut Child) -> Result<(), Error> {
            Ok(())
        }

        pub fn terminate(&self) {}
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod platform {
    use super::Error;
    use std::path::Path;
    use std::process::{Child, Command};

    pub const SUPPORTED: bool = false;
    pub const NAME: &str = "unsupported";

    pub struct Sandbox;

    impl Sandbox {
        pub fn prepare(_root: &Path) -> Result<Self, Error> {
            Err(Error::Unavailable)
        }

        pub fn configure_command(&self, _command: &mut Command) {}

        pub fn attach(&self, _child: &mut Child) -> Result<(), Error> {
            Ok(())
        }

        pub fn terminate(&self) {}
    }
}
