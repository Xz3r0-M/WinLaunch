//! A thread-owned Windows hotkey. No keyboard hook and no idle polling.
use std::sync::mpsc::{self, Receiver};
use std::thread::{self, JoinHandle};

use cpui::Waker;
use windows::Win32::{
    Foundation::{LPARAM, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::{
        Input::KeyboardAndMouse::{
            MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_SPACE,
        },
        WindowsAndMessaging::{
            GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, WM_HOTKEY, WM_QUIT,
        },
    },
};

const ID: i32 = 1;

pub struct Hotkey {
    id: u32,
    events: Receiver<()>,
    worker: Option<JoinHandle<()>>,
}

impl Hotkey {
    pub fn register(waker: Waker) -> Option<Self> {
        let (ready, startup) = mpsc::channel();
        let (send, events) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("hotkey".into())
            .spawn(move || {
                let mut msg = MSG::default();
                // SAFETY: Create our own message queue before publishing the thread ID.
                // The registration belongs to this thread, not to a borrowed HWND.
                unsafe {
                    let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                    if RegisterHotKey(
                        None,
                        ID,
                        MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                        VK_SPACE.0.into(),
                    )
                    .is_err()
                    {
                        return;
                    }
                    if ready.send(GetCurrentThreadId()).is_ok() {
                        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                            if msg.message == WM_HOTKEY && msg.wParam.0 == ID as usize {
                                if send.send(()).is_err() {
                                    break;
                                }
                                waker.wake();
                            }
                        }
                    }
                    let _ = UnregisterHotKey(None, ID);
                }
                drop(send);
                waker.wake();
            })
            .ok()?;
        let id = startup.recv().ok()?;
        Some(Self {
            id,
            events,
            worker: Some(worker),
        })
    }

    pub fn pressed(&self) -> Result<bool, mpsc::TryRecvError> {
        let mut pressed = false;
        loop {
            match self.events.try_recv() {
                Ok(()) => pressed = true,
                Err(mpsc::TryRecvError::Empty) => return Ok(pressed),
                Err(e) => return Err(e),
            }
        }
    }
}

impl Drop for Hotkey {
    fn drop(&mut self) {
        // SAFETY: Our listener created its queue before returning this ID. WM_QUIT
        // carries no pointers; the listener releases its registration on exit.
        let Some(worker) = self.worker.take() else {
            return;
        };
        if !worker.is_finished()
            && unsafe { PostThreadMessageW(self.id, WM_QUIT, WPARAM(0), LPARAM(0)) }.is_ok()
        {
            let _ = worker.join();
        }
    }
}
