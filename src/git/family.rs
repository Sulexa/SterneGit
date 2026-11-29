use std::process::{Child, Command};

#[cfg(windows)]
pub(crate) use on_windows::Family;

#[cfg(not(windows))]
pub(crate) use elsewhere::Family;

#[cfg(windows)]
mod on_windows {
    use std::os::windows::io::AsRawHandle as _;

    use windows::{
        Win32::{
            Foundation::{CloseHandle, HANDLE},
            System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW, TerminateJobObject},
        },
        core::PCWSTR,
    };

    use super::{Child, Command};

    const STOPPED_EXIT_CODE: u32 = 1;

    pub(crate) struct Family {
        job: Option<HANDLE>,
    }

    unsafe impl Send for Family {}

    impl Family {
        pub(crate) fn heading(_: &mut Command) {}

        pub(crate) fn of(child: &Child) -> Self {
            let job = unsafe { CreateJobObjectW(None, PCWSTR::null()) }.ok();
            if let Some(job) = job {
                let _ = unsafe { AssignProcessToJobObject(job, HANDLE(child.as_raw_handle())) };
            }
            Self { job }
        }

        pub(crate) fn stop(&self) {
            if let Some(job) = self.job {
                let _ = unsafe { TerminateJobObject(job, STOPPED_EXIT_CODE) };
            }
        }
    }

    impl Drop for Family {
        fn drop(&mut self) {
            if let Some(job) = self.job {
                let _ = unsafe { CloseHandle(job) };
            }
        }
    }
}

#[cfg(not(windows))]
mod elsewhere {
    use std::os::unix::process::CommandExt as _;

    use super::{Child, Command};

    pub(crate) struct Family {
        group: Option<i32>,
    }

    impl Family {
        pub(crate) fn heading(command: &mut Command) {
            command.process_group(0);
        }

        pub(crate) fn of(child: &Child) -> Self {
            Self { group: i32::try_from(child.id()).ok() }
        }

        pub(crate) fn stop(&self) {
            if let Some(group) = self.group {
                unsafe { libc::kill(-group, libc::SIGTERM) };
            }
        }
    }
}
