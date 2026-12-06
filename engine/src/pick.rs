//! Asking the user for a folder or a file with the system's own window. It runs
//! on a thread of its own; the interface asks for the answer.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Folder,
    /// A settings backup.
    File,
}

#[derive(Default)]
struct State {
    open: bool,
    answer: Option<(What, PathBuf)>,
    problem: Option<String>,
}

static STATE: Mutex<State> = Mutex::new(State { open: false, answer: None, problem: None });

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether the window is up.
pub fn open() -> bool {
    state().open
}

/// What was chosen, and why there was no window; each is told once.
pub fn take() -> (Option<(What, PathBuf)>, Option<String>) {
    let mut s = state();
    (s.answer.take(), s.problem.take())
}

/// Puts the window up, starting in `start`. Must be called from the click that
/// asked for it, so that the window belongs to the program in front.
#[cfg(windows)]
pub fn ask(what: What, start: PathBuf) -> Result<(), String> {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    {
        let mut s = state();
        if s.open {
            return Ok(());
        }
        *s = State { open: true, answer: None, problem: None };
    }
    // SAFETY: takes nothing; a null answer means no window is in front.
    let owner = unsafe { GetForegroundWindow() }.0 as usize;
    std::thread::spawn(move || {
        let result = std::panic::catch_unwind(|| windows_dialog::show(what, &start, owner));
        let mut s = state();
        s.open = false;
        match result {
            Ok(Ok(chosen)) => s.answer = chosen.map(|path| (what, path)),
            Ok(Err(e)) => s.problem = Some(format!("cannot show the window: {e}")),
            Err(_) => s.problem = Some("cannot show the window".into()),
        }
    });
    Ok(())
}

#[cfg(not(windows))]
pub fn ask(_: What, _: PathBuf) -> Result<(), String> {
    Err("choosing in a window is only available on Windows so far".into())
}

#[cfg(windows)]
mod windows_dialog {
    use std::path::{Path, PathBuf};

    use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize};
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, IShellItem, SHCreateItemFromParsingName, SIGDN_FILESYSPATH};
    use windows::core::{HRESULT, HSTRING, Result, w};

    use super::What;

    /// This thread's use of COM, given up however the function ends.
    struct Com;

    impl Drop for Com {
        fn drop(&mut self) {
            // SAFETY: paired with the successful call that made this.
            unsafe { CoUninitialize() }
        }
    }

    /// Nothing if the user closed the window without choosing.
    pub fn show(what: What, start: &Path, owner: usize) -> Result<Option<PathBuf>> {
        // SAFETY: a new thread, initialised once and released when `_com` drops.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok()?;
        let _com = Com;
        // SAFETY: ordinary COM calls on objects made on this thread. The strings
        // passed in outlive each call, and the name handed back is freed once.
        unsafe {
            let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            let mut options = dialog.GetOptions()? | FOS_FORCEFILESYSTEM;
            match what {
                What::Folder => {
                    options |= FOS_PICKFOLDERS;
                    dialog.SetTitle(w!("Where to keep Shackline's backups"))?;
                }
                What::File => {
                    dialog.SetTitle(w!("Choose a Shackline backup"))?;
                    dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("Shackline backups"), pszSpec: w!("*.json") }])?;
                }
            }
            dialog.SetOptions(options)?;
            // Starting in the right place is a kindness; not being able to is no matter.
            if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(start.as_os_str()), None) {
                let _ = dialog.SetFolder(&item);
            }
            let owner = (owner != 0).then_some(HWND(owner as *mut _));
            if let Err(e) = dialog.Show(owner) {
                return if e.code() == HRESULT::from_win32(ERROR_CANCELLED.0) { Ok(None) } else { Err(e) };
            }
            let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = name.to_hstring();
            CoTaskMemFree(Some(name.0 as *const _));
            Ok(Some(PathBuf::from(path.to_os_string())))
        }
    }
}
