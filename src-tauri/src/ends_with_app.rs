//! Starts programs that end together with the app, even if it crashes or is
//! killed. Otherwise a song would go on without a window to stop it.

use std::{
    io,
    process::{Child, Command},
};

/// The program ends as soon as the calling thread does, so that has to stay.
#[cfg(target_os = "linux")]
pub fn spawn(command: &mut Command) -> io::Result<Child> {
    use std::os::unix::process::CommandExt;

    // SAFETY: Only a single system call happens between fork and exec.
    unsafe {
        command.pre_exec(|| {
            match libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL as libc::c_ulong) {
                0 => Ok(()),
                _ => Err(io::Error::last_os_error()),
            }
        });
    }
    command.spawn()
}

#[cfg(windows)]
pub fn spawn(command: &mut Command) -> io::Result<Child> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;

    let child = command.spawn()?;
    // Without a job, the program still ends whenever the app closes normally.
    if let Some(job) = job() {
        // SAFETY: Both handles are valid. The job is never closed by the app.
        unsafe { AssignProcessToJobObject(job as _, child.as_raw_handle() as _) };
    }
    Ok(child)
}

/// Windows closes the job when the app is gone, and ends everything in it.
#[cfg(windows)]
fn job() -> Option<usize> {
    use std::{mem, ptr, sync::OnceLock};
    use windows_sys::Win32::System::JobObjects::{
        CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    static JOB: OnceLock<Option<usize>> = OnceLock::new();
    *JOB.get_or_init(|| {
        // SAFETY: The structure is plain data, and its size is passed along.
        unsafe {
            let job = CreateJobObjectW(ptr::null(), ptr::null());
            if job.is_null() {
                return None;
            }
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = mem::zeroed();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let set = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                ptr::from_ref(&limits).cast(),
                mem::size_of_val(&limits) as u32,
            );
            (set != 0).then_some(job as usize)
        }
    })
}
