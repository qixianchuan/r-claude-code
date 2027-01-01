//! OS-level sandbox for the Shell tool (SH-01).
//!
//! Windows: Job Object with kill-on-close, active-process and job-memory limits, plus
//! Low integrity level so that writes outside the authorized root are denied by the kernel.
//! Linux: Landlock ruleset restricting filesystem writes to the authorized root.
//! Both: sandboxed commands get their temp directory inside the root, because the system
//! one is not writable under either sandbox.
//! Other platforms: unsupported and fail closed when `--sandbox` is requested.
use std::path::{Path, PathBuf};
#[cfg(not(windows))]
use std::process::Child;
use std::process::Command;

#[cfg(windows)]
pub const MEMORY_LIMIT_BYTES: usize = 512 * 1024 * 1024;
#[cfg(windows)]
pub const ACTIVE_PROCESS_LIMIT: u32 = 32;
/// The sandbox's temporary directory inside the authorized root; rcc's own scratch space.
pub const TEMP_DIR_NAME: &str = ".rcc-sandbox-tmp";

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

#[cfg(windows)]
pub use platform::{Process, Spawned};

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

    /// Windows launches sandboxed commands at Low integrity through the sandbox itself;
    /// the returned process is already in the Job Object and running.
    #[cfg(windows)]
    pub fn spawn(
        &self,
        command_line: &str,
        root: &Path,
        envs: &[(&str, &str)],
    ) -> Result<Spawned, Error> {
        self.inner.spawn(command_line, root, envs)
    }

    #[cfg(not(windows))]
    pub fn attach(&self, child: &mut Child) -> Result<(), Error> {
        self.inner.attach(child)
    }

    pub fn terminate(&self) {
        self.inner.terminate();
    }
}

/// What the sandbox may do with the root's current mandatory label.
#[derive(Debug, PartialEq, Eq)]
#[cfg(windows)]
pub enum Verdict {
    /// No label or Medium: lower it to Low and restore afterwards.
    Lower,
    /// Higher than Medium, Untrusted, or anything unrecognized: refuse.
    Refuse,
}

/// Classify a mandatory-label RID (S-1-16-<rid>).
#[cfg(windows)]
pub fn classify(rid: u32) -> Verdict {
    match rid {
        4096 | 8192 => Verdict::Lower,
        _ => Verdict::Refuse,
    }
}

#[cfg(windows)]
mod platform {
    use super::{ACTIVE_PROCESS_LIMIT, Error, MEMORY_LIMIT_BYTES, Verdict, classify};
    use std::ffi::{OsStr, OsString, c_void};
    use std::fs::File;
    use std::io::Read;
    use std::mem::{size_of, size_of_val, zeroed};
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::os::windows::io::FromRawHandle;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::ptr::{null, null_mut};

    pub const SUPPORTED: bool = true;
    pub const NAME: &str = "job-object+low-integrity";

    type Handle = *mut c_void;
    const CREATE_SUSPENDED: u32 = 0x0000_0004;
    const CREATE_UNICODE_ENVIRONMENT: u32 = 0x0000_0400;
    const EXTENDED_STARTUPINFO_PRESENT: u32 = 0x0008_0000;
    const STARTF_USESTDHANDLES: u32 = 0x0000_0100;
    const JOB_OBJECT_LIMIT_ACTIVE_PROCESS: u32 = 0x0000_0008;
    const JOB_OBJECT_LIMIT_JOB_MEMORY: u32 = 0x0000_0200;
    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;
    const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS: u32 = 9;
    const PROC_THREAD_ATTRIBUTE_HANDLE_LIST: usize = 0x0002_0002;
    const HANDLE_FLAG_INHERIT: u32 = 0x0000_0001;
    const TOKEN_ALL_ACCESS: u32 = 0xF01FF;
    const TOKEN_INTEGRITY_LEVEL_CLASS: u32 = 25;
    const SE_GROUP_INTEGRITY: u32 = 0x40;
    const DISABLE_MAX_PRIVILEGE: u32 = 0x1;
    const SE_FILE_OBJECT: u32 = 1;
    const LABEL_SECURITY_INFORMATION: u32 = 0x10;
    const SYSTEM_MANDATORY_LABEL_ACE_TYPE: u8 = 0x11;
    const OBJECT_INHERIT_ACE: u8 = 0x1;
    const CONTAINER_INHERIT_ACE: u8 = 0x2;
    const SYSTEM_MANDATORY_LABEL_NO_WRITE_UP: u32 = 0x1;
    const LOW_RID: u32 = 4096;
    const GENERIC_READ: u32 = 0x8000_0000;
    const FILE_SHARE_READ: u32 = 1;
    const FILE_SHARE_WRITE: u32 = 2;
    const OPEN_EXISTING: u32 = 3;
    const WAIT_OBJECT_0: u32 = 0;
    const WAIT_TIMEOUT: u32 = 0x102;
    const INFINITE: u32 = u32::MAX;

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

    #[repr(C)]
    struct SidAndAttributes {
        sid: Handle,
        attributes: u32,
    }

    #[repr(C)]
    struct TokenMandatoryLabel {
        label: SidAndAttributes,
    }

    #[repr(C)]
    struct SidIdentifierAuthority {
        value: [u8; 6],
    }

    /// Windows packs this to 8 bytes: `ace_count` and `sbz2` are both WORD.
    #[repr(C)]
    struct Acl {
        revision: u8,
        sbz1: u8,
        size: u16,
        ace_count: u16,
        sbz2: u16,
    }

    #[repr(C)]
    struct AceHeader {
        ace_type: u8,
        ace_flags: u8,
        ace_size: u16,
    }

    #[repr(C)]
    struct SecurityAttributes {
        length: u32,
        descriptor: Handle,
        inherit: i32,
    }

    #[repr(C)]
    struct StartupInfoW {
        cb: u32,
        reserved: *mut u16,
        desktop: *mut u16,
        title: *mut u16,
        x: u32,
        y: u32,
        x_size: u32,
        y_size: u32,
        x_count: u32,
        y_count: u32,
        fill: u32,
        flags: u32,
        show: u16,
        reserved2_size: u16,
        reserved2: *mut u8,
        stdin: Handle,
        stdout: Handle,
        stderr: Handle,
    }

    #[repr(C)]
    struct StartupInfoExW {
        info: StartupInfoW,
        attribute_list: Handle,
    }

    #[repr(C)]
    struct ProcessInformation {
        process: Handle,
        thread: Handle,
        process_id: u32,
        thread_id: u32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateJobObjectW(attributes: *mut c_void, name: *const u16) -> Handle;
        fn SetInformationJobObject(job: Handle, class: u32, info: *mut c_void, length: u32) -> i32;
        fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
        fn TerminateJobObject(job: Handle, exit_code: u32) -> i32;
        fn CloseHandle(object: Handle) -> i32;
        fn GetCurrentProcess() -> Handle;
        fn GetProcessId(process: Handle) -> u32;
        fn WaitForSingleObject(handle: Handle, milliseconds: u32) -> u32;
        fn GetExitCodeProcess(process: Handle, code: *mut u32) -> i32;
        fn TerminateProcess(process: Handle, exit_code: u32) -> i32;
        fn CreatePipe(
            read: *mut Handle,
            write: *mut Handle,
            attributes: *const SecurityAttributes,
            size: u32,
        ) -> i32;
        fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            attributes: *const SecurityAttributes,
            disposition: u32,
            flags: u32,
            template: Handle,
        ) -> Handle;
        fn SetHandleInformation(handle: Handle, mask: u32, flags: u32) -> i32;
        fn InitializeProcThreadAttributeList(
            list: Handle,
            count: u32,
            flags: u32,
            size: *mut u32,
        ) -> i32;
        fn UpdateProcThreadAttribute(
            list: Handle,
            flags: u32,
            attribute: usize,
            value: Handle,
            size: usize,
            previous: Handle,
            return_size: *mut usize,
        ) -> i32;
        fn DeleteProcThreadAttributeList(list: Handle);
    }

    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtResumeProcess(process: Handle) -> i32;
    }

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn OpenProcessToken(process: Handle, access: u32, token: *mut Handle) -> i32;
        fn CreateRestrictedToken(
            existing: Handle,
            flags: u32,
            sid_count: u32,
            sids_to_disable: Handle,
            priv_count: u32,
            privs_to_delete: Handle,
            restricted_count: u32,
            sids_to_restrict: Handle,
            token: *mut Handle,
        ) -> i32;
        fn AllocateAndInitializeSid(
            authority: *const SidIdentifierAuthority,
            count: u8,
            s0: u32,
            s1: u32,
            s2: u32,
            s3: u32,
            s4: u32,
            s5: u32,
            s6: u32,
            s7: u32,
            sid: *mut Handle,
        ) -> i32;
        fn FreeSid(sid: Handle) -> Handle;
        fn GetLengthSid(sid: Handle) -> u32;
        fn CopySid(length: u32, destination: Handle, source: Handle) -> i32;
        fn GetAce(acl: Handle, index: u32, ace: *mut Handle) -> i32;
        #[cfg(test)]
        fn ConvertSidToStringSidW(sid: Handle, text: *mut Handle) -> i32;
        fn IsValidAcl(acl: Handle) -> i32;
        fn SetTokenInformation(token: Handle, class: u32, info: *mut c_void, length: u32) -> i32;
        fn GetSecurityDescriptorSacl(
            descriptor: Handle,
            present: *mut i32,
            sacl: *mut Handle,
            defaulted: *mut i32,
        ) -> i32;
        fn GetNamedSecurityInfoW(
            object: *const u16,
            kind: u32,
            security_info: u32,
            owner: *mut Handle,
            group: *mut Handle,
            dacl: *mut Handle,
            sacl: *mut Handle,
            descriptor: *mut Handle,
        ) -> u32;
        fn SetNamedSecurityInfoW(
            object: *const u16,
            kind: u32,
            security_info: u32,
            owner: Handle,
            group: Handle,
            dacl: Handle,
            sacl: Handle,
        ) -> u32;
        fn LocalFree(memory: Handle) -> Handle;
        fn CreateProcessAsUserW(
            token: Handle,
            app: *const u16,
            cmdline: *mut u16,
            process_attrs: Handle,
            thread_attrs: Handle,
            inherit: i32,
            flags: u32,
            env: Handle,
            cwd: *const u16,
            startup: *const StartupInfoW,
            info: *mut ProcessInformation,
        ) -> i32;
    }

    fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
        text.as_ref()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    /// `path` without the `\\?\` verbatim prefix that `canonicalize` adds, when the plain
    /// form still fits MAX_PATH. cmd.exe mistakes a verbatim working directory for a UNC
    /// share and retreats to the Windows directory, so this is what the child is given.
    pub(super) fn plain(path: &Path) -> PathBuf {
        const VERBATIM: [u16; 4] = [0x5c, 0x5c, 0x3f, 0x5c];
        let text: Vec<u16> = path.as_os_str().encode_wide().collect();
        match text.strip_prefix(&VERBATIM) {
            Some([drive, 0x3a, 0x5c, ..])
                if matches!(drive, 0x41..=0x5a | 0x61..=0x7a) && text.len() - 4 < 260 =>
            {
                PathBuf::from(OsString::from_wide(&text[4..]))
            }
            _ => path.to_path_buf(),
        }
    }

    // ---- Job Object (batch 1) ----

    pub struct Sandbox {
        job: Handle,
    }

    impl Sandbox {
        pub fn prepare(_root: &Path) -> Result<Self, Error> {
            let job = unsafe { CreateJobObjectW(null_mut(), null()) };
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
                    size_of::<ExtendedLimitInformation>() as u32,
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

        /// The sandboxed path launches through `spawn`, so `Command` needs no flags here.
        pub fn configure_command(&self, _command: &mut Command) {}

        /// Launch `command_line` at Low integrity with only the three standard handles
        /// inheritable, assign it to the Job Object while still suspended, then resume it.
        /// Assigning before the first instruction runs leaves no window outside the job.
        pub fn spawn(
            &self,
            command_line: &str,
            root: &Path,
            envs: &[(&str, &str)],
        ) -> Result<Spawned, Error> {
            let token = low_token()?;
            let result = spawn_with_token(token, self.job, command_line, root, envs);
            unsafe {
                CloseHandle(token);
            }
            result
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

    // ---- Low-integrity launch (batch 2) ----

    pub type Reader = Box<dyn Read + Send>;

    pub struct Spawned {
        pub child: Process,
        pub stdout: Reader,
        pub stderr: Reader,
    }

    /// A running process started outside `std::process::Command`, owning its handle.
    pub struct Process {
        handle: Handle,
    }

    impl Process {
        pub fn id(&self) -> u32 {
            unsafe { GetProcessId(self.handle) }
        }

        pub fn try_wait(&mut self) -> std::io::Result<Option<std::process::ExitStatus>> {
            match unsafe { WaitForSingleObject(self.handle, 0) } {
                WAIT_OBJECT_0 => self.exit_status().map(Some),
                WAIT_TIMEOUT => Ok(None),
                _ => Err(std::io::Error::last_os_error()),
            }
        }

        pub fn kill(&mut self) -> std::io::Result<()> {
            if unsafe { TerminateProcess(self.handle, 1) } == 0 {
                Err(std::io::Error::last_os_error())
            } else {
                Ok(())
            }
        }

        pub fn wait(&mut self) -> std::io::Result<std::process::ExitStatus> {
            if unsafe { WaitForSingleObject(self.handle, INFINITE) } != WAIT_OBJECT_0 {
                return Err(std::io::Error::last_os_error());
            }
            self.exit_status()
        }

        fn exit_status(&self) -> std::io::Result<std::process::ExitStatus> {
            let mut code = 0u32;
            if unsafe { GetExitCodeProcess(self.handle, &mut code) } == 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(std::os::windows::process::ExitStatusExt::from_raw(code))
        }
    }

    impl Drop for Process {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }

    /// A primary token like ours with every privilege but SeChangeNotifyPrivilege removed,
    /// at Low integrity. Needs no elevation: it is a restricted version of the caller's token.
    fn low_token() -> Result<Handle, Error> {
        unsafe {
            let mut own: Handle = null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_ALL_ACCESS, &mut own) == 0 {
                return Err(Error::Failed);
            }
            let mut primary: Handle = null_mut();
            let ok = CreateRestrictedToken(
                own,
                DISABLE_MAX_PRIVILEGE,
                0,
                null_mut(),
                0,
                null_mut(),
                0,
                null_mut(),
                &mut primary,
            );
            CloseHandle(own);
            if ok == 0 {
                return Err(Error::Failed);
            }
            let sid = match integrity_sid(LOW_RID) {
                Ok(sid) => sid,
                Err(error) => {
                    CloseHandle(primary);
                    return Err(error);
                }
            };
            let mut label = TokenMandatoryLabel {
                label: SidAndAttributes {
                    sid,
                    attributes: SE_GROUP_INTEGRITY,
                },
            };
            let ok = SetTokenInformation(
                primary,
                TOKEN_INTEGRITY_LEVEL_CLASS,
                (&mut label as *mut TokenMandatoryLabel).cast(),
                size_of::<TokenMandatoryLabel>() as u32,
            );
            FreeSid(sid);
            if ok == 0 {
                CloseHandle(primary);
                return Err(Error::Failed);
            }
            Ok(primary)
        }
    }

    fn spawn_with_token(
        token: Handle,
        job: Handle,
        command_line: &str,
        root: &Path,
        envs: &[(&str, &str)],
    ) -> Result<Spawned, Error> {
        let inherit = SecurityAttributes {
            length: size_of::<SecurityAttributes>() as u32,
            descriptor: null_mut(),
            inherit: 1,
        };
        let nul = unsafe {
            CreateFileW(
                wide("NUL").as_ptr(),
                GENERIC_READ,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                &inherit,
                OPEN_EXISTING,
                0,
                null_mut(),
            )
        };
        if nul.is_null() || nul as isize == -1 {
            return Err(Error::Failed);
        }
        let (out_read, out_write) = match pipe(&inherit) {
            Ok(pair) => pair,
            Err(error) => {
                close_all(&[nul]);
                return Err(error);
            }
        };
        let (err_read, err_write) = match pipe(&inherit) {
            Ok(pair) => pair,
            Err(error) => {
                close_all(&[nul, out_read, out_write]);
                return Err(error);
            }
        };
        // Only the three standard handles may reach the child; everything else stays ours.
        let handles = [nul, out_write, err_write];
        let Some(list) = HandleList::new(&handles) else {
            close_all(&[nul, out_read, out_write, err_read, err_write]);
            return Err(Error::Failed);
        };
        let result = unsafe {
            create_low_process(Start {
                token,
                job,
                command_line,
                root,
                envs,
                handles,
                read_ends: [out_read, err_read],
                list_ptr: list.as_ptr(),
            })
        };
        drop(list);
        if result.is_err() {
            close_all(&[out_read, err_read]);
        }
        close_all(&[nul, out_write, err_write]);
        result
    }

    /// A process attribute list carrying the inheritable-handle list. Owns its buffer;
    /// dropping it releases the list.
    struct HandleList {
        buffer: Vec<usize>,
    }

    impl HandleList {
        /// `None` when the list cannot be initialized or told which handles to pass on.
        fn new(handles: &[Handle]) -> Option<Self> {
            let mut size = 0u32;
            unsafe {
                InitializeProcThreadAttributeList(null_mut(), 1, 0, &mut size);
            }
            if size == 0 {
                return None;
            }
            let mut buffer = vec![0usize; (size as usize).div_ceil(size_of::<usize>())];
            let list = buffer.as_mut_ptr().cast::<c_void>();
            let initialized =
                unsafe { InitializeProcThreadAttributeList(list, 1, 0, &mut size) } != 0;
            if !initialized {
                return None;
            }
            let updated = unsafe {
                UpdateProcThreadAttribute(
                    list,
                    0,
                    PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
                    handles.as_ptr().cast_mut().cast(),
                    size_of_val(handles),
                    null_mut(),
                    null_mut(),
                )
            } != 0;
            if !updated {
                unsafe {
                    DeleteProcThreadAttributeList(list);
                }
                return None;
            }
            Some(Self { buffer })
        }

        fn as_ptr(&self) -> Handle {
            self.buffer.as_ptr().cast_mut().cast()
        }
    }

    impl Drop for HandleList {
        fn drop(&mut self) {
            unsafe {
                DeleteProcThreadAttributeList(self.as_ptr());
            }
        }
    }

    /// Everything `create_low_process` needs, bundled so its signature stays readable.
    struct Start<'a> {
        token: Handle,
        job: Handle,
        command_line: &'a str,
        root: &'a Path,
        envs: &'a [(&'a str, &'a str)],
        /// The child's stdin / stdout / stderr: NUL and the two pipe write ends.
        handles: [Handle; 3],
        /// The parent's private halves of the two pipes.
        read_ends: [Handle; 2],
        list_ptr: Handle,
    }

    /// The process joins `job` before it is resumed, so it never runs a single
    /// instruction outside the job.
    unsafe fn create_low_process(start: Start<'_>) -> Result<Spawned, Error> {
        let Start {
            token,
            job,
            command_line,
            root,
            envs,
            handles,
            read_ends,
            list_ptr,
        } = start;
        unsafe {
            let mut cmdline = wide(command_line);
            let cwd = wide(plain(root));
            let env = env_block(envs);
            let mut ex: StartupInfoExW = zeroed();
            ex.info.cb = size_of::<StartupInfoExW>() as u32;
            ex.info.flags = STARTF_USESTDHANDLES;
            ex.info.stdin = handles[0];
            ex.info.stdout = handles[1];
            ex.info.stderr = handles[2];
            ex.attribute_list = list_ptr;
            let mut pi: ProcessInformation = zeroed();
            let ok = CreateProcessAsUserW(
                token,
                null(),
                cmdline.as_mut_ptr(),
                null_mut(),
                null_mut(),
                1,
                CREATE_SUSPENDED
                    | CREATE_UNICODE_ENVIRONMENT
                    | EXTENDED_STARTUPINFO_PRESENT
                    // A sandboxed command is a background child like any other.
                    | crate::shell::CREATE_NO_WINDOW,
                env.as_ptr().cast_mut().cast(),
                cwd.as_ptr(),
                &ex.info,
                &mut pi,
            );
            if ok == 0 {
                return Err(Error::Failed);
            }
            CloseHandle(pi.thread);
            let joined = AssignProcessToJobObject(job, pi.process) != 0;
            let resumed = joined && NtResumeProcess(pi.process) == 0;
            if !resumed {
                TerminateProcess(pi.process, 1);
                WaitForSingleObject(pi.process, INFINITE);
                CloseHandle(pi.process);
                return Err(Error::Failed);
            }
            Ok(Spawned {
                // The process handle now belongs to the Process; its Drop closes it.
                child: Process { handle: pi.process },
                stdout: Box::new(File::from_raw_handle(read_ends[0])),
                stderr: Box::new(File::from_raw_handle(read_ends[1])),
            })
        }
    }

    fn pipe(inherit: *const SecurityAttributes) -> Result<(Handle, Handle), Error> {
        unsafe {
            let mut read: Handle = null_mut();
            let mut write: Handle = null_mut();
            if CreatePipe(&mut read, &mut write, inherit, 0) == 0 {
                return Err(Error::Failed);
            }
            // The write end reaches the child; the read end stays private to the parent.
            if SetHandleInformation(read, HANDLE_FLAG_INHERIT, 0) == 0 {
                close_all(&[read, write]);
                return Err(Error::Failed);
            }
            Ok((read, write))
        }
    }

    fn close_all(handles: &[Handle]) {
        unsafe {
            for handle in handles {
                if !handle.is_null() {
                    CloseHandle(*handle);
                }
            }
        }
    }

    /// Unicode environment block: the caller's variables minus case-insensitive duplicates
    /// of `envs`, then `envs`. Windows stores a few hidden variables with a leading `=`;
    /// those have an empty name here and are skipped.
    fn env_block(envs: &[(&str, &str)]) -> Vec<u16> {
        let mut block = Vec::new();
        for (key, value) in std::env::vars_os() {
            let name = key.to_string_lossy();
            if name.is_empty()
                || name.contains('=')
                || envs.iter().any(|(k, _)| k.eq_ignore_ascii_case(&name))
            {
                continue;
            }
            block.extend(key.encode_wide());
            block.push(b'=' as u16);
            block.extend(value.encode_wide());
            block.push(0);
        }
        for (key, value) in envs {
            block.extend(key.encode_utf16());
            block.push(b'=' as u16);
            block.extend(value.encode_utf16());
            block.push(0);
        }
        block.push(0);
        block
    }

    // ---- Mandatory label on the authorized root (batch 2) ----

    /// The one label ACE an object carries: RID, access mask and whether it is inheritable.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct LabelAce {
        pub rid: u32,
        pub mask: u32,
        pub inherit: bool,
    }

    /// What `Drop` does to the root's label.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Restore {
        /// Already exactly the sandbox's own label before we came; leave it.
        Nothing,
        /// There was no label; clear the one we set.
        Clear,
        /// Put the previous ACE back, byte for byte.
        Ace(LabelAce),
    }

    /// Lowers the authorized root to Low integrity for as long as it lives, then puts the
    /// label it found back. The OS propagates the inheritable label to existing children,
    /// so files that predate the sandbox stay writable; children it cannot relabel are
    /// skipped silently and stay read-only for the sandbox. Propagation also carries the
    /// restore: files the session left behind do not keep a Low label.
    pub struct Label {
        root: PathBuf,
        restore: Restore,
    }

    impl Label {
        pub fn acquire(root: &Path) -> Result<Self, Error> {
            let current = read_label(root)?;
            let restore = match current {
                Some(ace) if ace == low_ace() => Restore::Nothing,
                Some(ace) if classify(ace.rid) == Verdict::Lower => {
                    write_label(root, Some(low_ace()))?;
                    Restore::Ace(ace)
                }
                None => {
                    write_label(root, Some(low_ace()))?;
                    Restore::Clear
                }
                Some(_) => return Err(Error::Failed),
            };
            Ok(Self {
                root: root.to_path_buf(),
                restore,
            })
        }
    }

    impl Drop for Label {
        fn drop(&mut self) {
            let restore = match self.restore {
                Restore::Nothing => return,
                Restore::Clear => None,
                Restore::Ace(ace) => Some(ace),
            };
            let _ = write_label(&self.root, restore);
        }
    }

    fn low_ace() -> LabelAce {
        LabelAce {
            rid: LOW_RID,
            mask: SYSTEM_MANDATORY_LABEL_NO_WRITE_UP,
            inherit: true,
        }
    }

    fn integrity_sid(rid: u32) -> Result<Handle, Error> {
        unsafe {
            let authority = SidIdentifierAuthority {
                value: [0, 0, 0, 0, 0, 16],
            };
            let mut sid: Handle = null_mut();
            if AllocateAndInitializeSid(&authority, 1, rid, 0, 0, 0, 0, 0, 0, 0, &mut sid) == 0 {
                return Err(Error::Failed);
            }
            Ok(sid)
        }
    }

    /// A SACL holding one mandatory-label ACE, or no ACE at all (`None` clears the label).
    fn label_sacl(ace: Option<LabelAce>) -> Result<Vec<u64>, Error> {
        let sid = match ace {
            Some(ace) => Some((integrity_sid(ace.rid)?, ace)),
            None => None,
        };
        unsafe {
            let sid_len = sid.as_ref().map_or(0, |(sid, _)| GetLengthSid(*sid));
            let ace_len = sid.as_ref().map_or(0, |_| 4 + 4 + sid_len as usize);
            let total = size_of::<Acl>() + ace_len;
            let mut buffer = vec![0u64; (total + size_of::<u64>() - 1) / size_of::<u64>()];
            let base = buffer.as_mut_ptr().cast::<u8>();
            let acl = base.cast::<Acl>();
            (*acl).revision = 2;
            (*acl).size = total as u16;
            (*acl).ace_count = u16::from(sid.is_some());
            let valid = if let Some((sid, ace)) = &sid {
                let ace_ptr = base.add(size_of::<Acl>());
                let header = ace_ptr.cast::<AceHeader>();
                (*header).ace_type = SYSTEM_MANDATORY_LABEL_ACE_TYPE;
                (*header).ace_flags = if ace.inherit {
                    OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE
                } else {
                    0
                };
                (*header).ace_size = ace_len as u16;
                (ace_ptr.add(4) as *mut u32).write_unaligned(ace.mask);
                let copied = CopySid(sid_len, ace_ptr.add(8).cast(), *sid) != 0;
                FreeSid(*sid);
                copied
            } else {
                true
            };
            if !valid || IsValidAcl(acl.cast()) == 0 {
                return Err(Error::Failed);
            }
            Ok(buffer)
        }
    }

    fn write_label(path: &Path, ace: Option<LabelAce>) -> Result<(), Error> {
        let path = wide(path);
        let sacl = label_sacl(ace)?;
        let status = unsafe {
            SetNamedSecurityInfoW(
                path.as_ptr(),
                SE_FILE_OBJECT,
                LABEL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                null_mut(),
                sacl.as_ptr().cast_mut().cast(),
            )
        };
        if status != 0 {
            return Err(Error::Failed);
        }
        Ok(())
    }

    /// `Ok(None)` when the object carries no label ACE; `Err` when the label cannot be
    /// read or is not exactly one well-formed mandatory-label ACE.
    fn read_label(path: &Path) -> Result<Option<LabelAce>, Error> {
        let path = wide(path);
        unsafe {
            let mut descriptor: Handle = null_mut();
            let status = GetNamedSecurityInfoW(
                path.as_ptr(),
                SE_FILE_OBJECT,
                LABEL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
                &mut descriptor,
            );
            if status != 0 {
                return Err(Error::Failed);
            }
            let parsed = parse_label(descriptor);
            LocalFree(descriptor);
            parsed
        }
    }

    unsafe fn parse_label(descriptor: Handle) -> Result<Option<LabelAce>, Error> {
        unsafe {
            let mut present = 0i32;
            let mut defaulted = 0i32;
            let mut sacl: Handle = null_mut();
            if GetSecurityDescriptorSacl(descriptor, &mut present, &mut sacl, &mut defaulted) == 0 {
                return Err(Error::Failed);
            }
            if present == 0 {
                return Ok(None);
            }
            // An emptied SACL (what clearing leaves behind) reads back as present but NULL.
            if sacl.is_null() {
                return Ok(None);
            }
            match (*(sacl as *const Acl)).ace_count {
                0 => return Ok(None),
                1 => {}
                _ => return Err(Error::Failed),
            }
            let mut ace: Handle = null_mut();
            if GetAce(sacl, 0, &mut ace) == 0 {
                return Err(Error::Failed);
            }
            let base = ace as *const u8;
            let header = base.cast::<AceHeader>();
            // A label ACE is header(4) + mask(4) + one integrity SID, S-1-16-<rid>:
            // Revision(1) Count(1) Authority(6) SubAuthority[0]=RID. Anything else is refused.
            const LABEL_ACE_LEN: usize = 4 + 4 + 8 + 4;
            let authority = base.add(8 + 2);
            if (*header).ace_type != SYSTEM_MANDATORY_LABEL_ACE_TYPE
                || usize::from((*header).ace_size) < LABEL_ACE_LEN
                || *base.add(8 + 1) != 1
                || authority.cast::<[u8; 6]>().read_unaligned() != [0, 0, 0, 0, 0, 16]
            {
                return Err(Error::Failed);
            }
            let mask = base.add(4).cast::<u32>().read_unaligned();
            let rid = base.add(8 + 8).cast::<u32>().read_unaligned();
            let inherit = (*header).ace_flags & (OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE)
                == (OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE);
            Ok(Some(LabelAce { rid, mask, inherit }))
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::sandbox::Guard;

        #[test]
        fn label_classification_only_lowers_medium_or_low() {
            for rid in [0, 20480, 12288, 16384, 1, u32::MAX] {
                assert_eq!(classify(rid), Verdict::Refuse, "{rid}");
            }
            for rid in [4096, 8192] {
                assert_eq!(classify(rid), Verdict::Lower, "{rid}");
            }
        }

        #[test]
        fn label_roundtrip_restores_what_it_found() {
            let temp = tempfile::tempdir().unwrap();
            let root = temp.path().join("root");
            std::fs::create_dir(&root).unwrap();
            assert_eq!(read_label(&root).unwrap(), None);
            {
                let _label = Label::acquire(&root).unwrap();
                assert_eq!(read_label(&root).unwrap(), Some(low_ace()));
            }
            assert_eq!(read_label(&root).unwrap(), None, "label cleared");

            // Pre-existing explicit Medium labels come back exactly, including the
            // non-inheritable NO_WRITE_UP form `icacls /setintegritylevel M` writes.
            for medium in [
                LabelAce {
                    rid: 8192,
                    mask: 0,
                    inherit: true,
                },
                LabelAce {
                    rid: 8192,
                    mask: SYSTEM_MANDATORY_LABEL_NO_WRITE_UP,
                    inherit: false,
                },
            ] {
                write_label(&root, Some(medium)).unwrap();
                {
                    let _label = Label::acquire(&root).unwrap();
                    assert_eq!(read_label(&root).unwrap(), Some(low_ace()));
                }
                assert_eq!(read_label(&root).unwrap(), Some(medium));
            }

            // Already exactly ours: reused without anything to restore.
            write_label(&root, Some(low_ace())).unwrap();
            {
                let _label = Label::acquire(&root).unwrap();
            }
            assert_eq!(read_label(&root).unwrap(), Some(low_ace()));
        }

        #[test]
        fn label_refuses_other_levels_and_leaves_the_root_alone() {
            let temp = tempfile::tempdir().unwrap();
            let root = temp.path().join("root");
            std::fs::create_dir(&root).unwrap();
            // Untrusted (RID 0): lower than Low, yet not a level we take over. A Medium
            // process cannot raise a label, so Higher levels are not testable here.
            let untrusted = LabelAce {
                rid: 0,
                mask: 0,
                inherit: true,
            };
            write_label(&root, Some(untrusted)).unwrap();
            assert!(matches!(Label::acquire(&root), Err(Error::Failed)));
            assert_eq!(read_label(&root).unwrap(), Some(untrusted));
        }

        #[test]
        fn env_block_overrides_temp_case_insensitively() {
            let block = env_block(&[("TEMP", "C:\\t")]);
            let entries: Vec<String> = String::from_utf16_lossy(&block)
                .split('\0')
                .map(str::to_owned)
                .collect();
            assert_eq!(
                entries
                    .iter()
                    .filter(|e| e.eq_ignore_ascii_case("TEMP=C:\\t"))
                    .count(),
                1
            );
            for entry in &entries {
                let name = entry.split('=').next().unwrap_or("");
                assert!(
                    !name.eq_ignore_ascii_case("TEMP") || entry == "TEMP=C:\\t",
                    "stale temp entry {entry}"
                );
            }
            assert_eq!(&block[block.len() - 2..], &[0, 0], "double NUL terminator");
        }

        #[test]
        fn plain_strips_the_verbatim_prefix_cmd_refuses() {
            assert_eq!(plain(Path::new(r"C:\work")), PathBuf::from(r"C:\work"));
            assert_eq!(plain(Path::new(r"\\?\C:\work")), PathBuf::from(r"C:\work"));
            assert_eq!(
                plain(Path::new(r"\\?\UNC\server\share")),
                PathBuf::from(r"\\?\UNC\server\share")
            );
            let long = format!(r"\\?\C:\{}", "x".repeat(300));
            assert_eq!(plain(Path::new(&long)), PathBuf::from(&long));
        }

        #[test]
        fn integrity_sid_is_the_standard_form() {
            for (rid, expected) in [(4096, "S-1-16-4096"), (8192, "S-1-16-8192")] {
                let sid = integrity_sid(rid).unwrap();
                let mut text: Handle = null_mut();
                let string = if unsafe { ConvertSidToStringSidW(sid, &mut text) } != 0 {
                    let mut units = Vec::new();
                    let mut i = 0;
                    while unsafe { *text.cast::<u16>().add(i) } != 0 {
                        units.push(unsafe { *text.cast::<u16>().add(i) });
                        i += 1;
                    }
                    unsafe {
                        LocalFree(text);
                    }
                    String::from_utf16(&units).ok()
                } else {
                    None
                };
                unsafe {
                    FreeSid(sid);
                }
                assert_eq!(string.as_deref(), Some(expected), "{rid}");
            }
        }

        #[test]
        fn low_launch_runs_at_low_integrity_and_confines_writes() {
            let temp = tempfile::tempdir().unwrap();
            std::fs::create_dir(temp.path().join("root")).unwrap();
            // The authorized root is canonicalized upstream, i.e. verbatim.
            let root = temp.path().join("root").canonicalize().unwrap();
            assert!(root.to_str().unwrap().starts_with(r"\\?\"));
            let outside = temp.path().join("outside.txt");
            let guard = Guard::acquire(&root).unwrap();
            let temp_dir = guard.temp_dir().to_str().unwrap().to_string();
            let temp_path = guard.temp_dir().to_path_buf();
            let sandbox = Sandbox::prepare(&root).unwrap();
            let run = |command: &str| {
                // Same shape as shell::build_command: cmd /S strips the outer quotes only.
                let line = format!("cmd /D /S /C \"{command}\"");
                let Spawned {
                    mut child,
                    stdout: mut reader,
                    stderr: mut err,
                } = sandbox
                    .spawn(
                        &line,
                        &root,
                        &[("TEMP", temp_dir.as_str()), ("TMP", temp_dir.as_str())],
                    )
                    .unwrap();
                let mut stdout = String::new();
                // cmd's own messages arrive in the OEM code page; only their presence matters.
                let mut stderr = Vec::new();
                reader.read_to_string(&mut stdout).unwrap();
                err.read_to_end(&mut stderr).unwrap();
                (child.wait().unwrap().code(), stdout, stderr.is_empty())
            };

            // Inside the root, and in %TEMP% which lives there: everything works.
            let (code, stdout, _) = run(
                "echo in > inside.txt & echo t > \"%TEMP%\\t.txt\" & cd > pwd.txt & echo %TEMP%",
            );
            assert_eq!(code, Some(0), "{stdout}");
            assert_eq!(stdout.trim(), temp_dir);
            assert!(
                temp_dir.starts_with(r"C:\"),
                "TEMP handed over plain: {temp_dir}"
            );
            assert_eq!(
                std::fs::read_to_string(root.join("pwd.txt"))
                    .unwrap()
                    .trim(),
                plain(&root).to_str().unwrap(),
                "working directory is the root, not the Windows directory cmd retreats to"
            );
            assert!(guard.temp_dir().join("t.txt").is_file());

            // Outside the root: no-write-up denies the file, and cmd aborts the rest of
            // the line on a failed redirection, so the exit code carries the verdict.
            std::fs::write(&outside, "control").unwrap();
            std::fs::remove_file(&outside).unwrap();
            let (code, _, stderr_empty) = run(&format!("echo out > \"{}\"", outside.display()));
            assert_ne!(code, Some(0), "write outside the root must be denied");
            assert!(!stderr_empty);
            assert!(!outside.exists(), "write outside the root must be denied");
            // Files the session left behind carried Low; clearing the root reaches them too.
            assert_eq!(
                read_label(&root.join("inside.txt")).unwrap(),
                Some(LabelAce {
                    inherit: false,
                    ..low_ace()
                })
            );
            // Dropping the guard removes the temp directory (it held a file written at
            // Low; Medium takes it down) and clears the label on the root and its files.
            drop(guard);
            assert_eq!(read_label(&root.join("inside.txt")).unwrap(), None);
            assert_eq!(read_label(&root).unwrap(), None);
            assert!(!temp_path.exists(), "temp removed");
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

/// Per-question sandbox state, acquired before the first sandboxed command and released
/// when the question ends: the temporary directory every sandboxed command uses, plus on
/// Windows the lowered root label.
///
/// Both sandboxes deny writes to the system temp directory (Low integrity on Windows,
/// Landlock on Linux), and the usual tools expect one: `mktemp`, compilers and build
/// tools stashing intermediate files, Python's `tempfile`. The directory lives inside
/// the root and is rcc's own scratch space: a leftover from a killed session is reused,
/// then removed with the guard.
pub struct Guard {
    /// Declared first so it is removed before `label` puts the root back.
    temp: PathBuf,
    /// Never read: it is the lowered root label itself, and its `Drop` restores it.
    #[cfg(windows)]
    #[allow(dead_code)]
    label: platform::Label,
}

impl Guard {
    pub fn acquire(root: &Path) -> Result<Self, Error> {
        // The label goes first: on Windows the temp directory then inherits Low.
        #[cfg(windows)]
        let label = platform::Label::acquire(root)?;
        let temp = root.join(TEMP_DIR_NAME);
        // cmd.exe and most tools want the plain form of a verbatim root.
        #[cfg(windows)]
        let temp = platform::plain(&temp);
        match std::fs::create_dir(&temp) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                if !temp.is_dir() {
                    return Err(Error::Failed);
                }
            }
            Err(_) => return Err(Error::Failed),
        }
        Ok(Self {
            temp,
            #[cfg(windows)]
            label,
        })
    }

    /// Where the sandboxed command finds its writable temp directory.
    pub fn temp_dir(&self) -> &Path {
        &self.temp
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.temp);
    }
}

#[cfg(all(test, any(windows, target_os = "linux")))]
mod guard_tests {
    use super::{Error, Guard, TEMP_DIR_NAME};

    #[test]
    fn guard_lends_a_temp_dir_inside_the_root_and_removes_it() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("root");
        std::fs::create_dir(&root).unwrap();
        {
            let guard = Guard::acquire(&root).unwrap();
            assert_eq!(guard.temp_dir(), root.join(TEMP_DIR_NAME));
            assert!(guard.temp_dir().is_dir());
        }
        assert!(!root.join(TEMP_DIR_NAME).exists(), "temp removed");

        // A leftover from a killed session is reused, then removed as well.
        let leftover = root.join(TEMP_DIR_NAME).join("stale");
        std::fs::create_dir_all(&leftover).unwrap();
        {
            let _guard = Guard::acquire(&root).unwrap();
            assert!(leftover.is_dir());
        }
        assert!(!root.join(TEMP_DIR_NAME).exists(), "leftover removed");

        // A file squatting on the name is refused.
        std::fs::write(root.join(TEMP_DIR_NAME), "x").unwrap();
        assert!(matches!(Guard::acquire(&root), Err(Error::Failed)));
        assert!(root.join(TEMP_DIR_NAME).is_file(), "not ours, left alone");
    }
}
