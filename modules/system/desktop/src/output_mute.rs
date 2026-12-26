use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, Once, OnceLock, Weak};
use std::task::{Context, Poll, Waker};
use std::thread::JoinHandle;

use rn_gpui_output_mute::{AudioOutputBackend, OutputMuteController, SystemAudioOutput};

extern "C" {
    fn atexit(cb: extern "C" fn()) -> std::ffi::c_int;
}

type RegisteredEntry = (
    Weak<Mutex<OutputMuteController<SystemAudioOutput>>>,
    Weak<AtomicBool>,
);

static EXIT_REGISTRY: OnceLock<Mutex<Vec<RegisteredEntry>>> = OnceLock::new();
static ATEXIT_ONCE: Once = Once::new();

fn exit_registry() -> &'static Mutex<Vec<RegisteredEntry>> {
    EXIT_REGISTRY.get_or_init(|| Mutex::new(Vec::new()))
}

fn register_for_exit(
    controller: &Arc<Mutex<OutputMuteController<SystemAudioOutput>>>,
    shutting_down: &Arc<AtomicBool>,
) {
    let mut entries = exit_registry()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    entries.retain(|(ctrl, _)| ctrl.strong_count() > 0);
    entries.push((Arc::downgrade(controller), Arc::downgrade(shutting_down)));
    drop(entries);

    ATEXIT_ONCE.call_once(|| {
        // SAFETY: `restore_all_on_exit` is an `extern "C" fn()` that never unwinds.
        unsafe {
            atexit(restore_all_on_exit);
        }
    });
}

extern "C" fn restore_all_on_exit() {
    let _ = std::panic::catch_unwind(restore_all_registered);
}

/// Restores any active system output mutes owned by live `System` instances.
pub fn restore_all_registered() {
    let Some(registry) = EXIT_REGISTRY.get() else {
        return;
    };
    let entries = registry
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    for (controller, shutting_down) in entries {
        if let Some(flag) = shutting_down.upgrade() {
            flag.store(true, Ordering::SeqCst);
        }
        if let Some(controller) = controller.upgrade() {
            let mut guard = controller
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.restore_all();
        }
    }
}

struct CompletionState {
    done: bool,
    waker: Option<Waker>,
}

struct Completion(Arc<Mutex<CompletionState>>);

impl Completion {
    fn pair() -> (Self, CompletionFuture) {
        let state = Arc::new(Mutex::new(CompletionState {
            done: false,
            waker: None,
        }));
        (Self(Arc::clone(&state)), CompletionFuture(state))
    }

    fn signal(&self) {
        let waker = {
            let mut state = self
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if state.done {
                return;
            }
            state.done = true;
            state.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

impl Drop for Completion {
    fn drop(&mut self) {
        self.signal();
    }
}

struct CompletionFuture(Arc<Mutex<CompletionState>>);

impl Future for CompletionFuture {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let mut state = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if state.done {
            Poll::Ready(())
        } else {
            state.waker = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}

enum Command {
    Mute(Completion),
    Restore(Completion),
}

struct Worker {
    sender: Option<mpsc::Sender<Command>>,
    thread: Option<JoinHandle<()>>,
}

/// Runs output-mute operations serially on a dedicated background thread so
/// OS audio calls never block GPUI's main UI thread and always preserve FIFO
/// ordering between fire-and-forget `muteOutput()` and `restoreOutput()` calls.
pub struct OutputMuteHandle<B: AudioOutputBackend + 'static = SystemAudioOutput> {
    controller: Arc<Mutex<OutputMuteController<B>>>,
    shutting_down: Arc<AtomicBool>,
    worker: Mutex<Option<Worker>>,
    register_exit: bool,
}

impl OutputMuteHandle<SystemAudioOutput> {
    pub fn system() -> Self {
        Self::with_backend(SystemAudioOutput, true)
    }
}

impl<B: AudioOutputBackend + 'static> OutputMuteHandle<B> {
    #[cfg(test)]
    fn new_for_test(backend: B) -> Self {
        Self::with_backend(backend, false)
    }

    fn with_backend(backend: B, register_exit: bool) -> Self {
        Self {
            controller: Arc::new(Mutex::new(OutputMuteController::new(backend))),
            shutting_down: Arc::new(AtomicBool::new(false)),
            worker: Mutex::new(None),
            register_exit,
        }
    }

    fn enqueue(
        &self,
        make_command: impl FnOnce(Completion) -> Command,
        spawn_if_missing: bool,
    ) -> Option<CompletionFuture> {
        if self.shutting_down.load(Ordering::SeqCst) {
            return None;
        }
        let mut slot = self
            .worker
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if self.shutting_down.load(Ordering::SeqCst) {
            return None;
        }
        if slot.is_none() {
            if !spawn_if_missing {
                return None;
            }
            let (sender, receiver) = mpsc::channel::<Command>();
            let controller = Arc::clone(&self.controller);
            let shutting_down = Arc::clone(&self.shutting_down);
            let thread = std::thread::Builder::new()
                .name("rn.system.output_mute".to_string())
                .spawn(move || {
                    while let Ok(command) = receiver.recv() {
                        match command {
                            Command::Mute(done) => {
                                if !shutting_down.load(Ordering::SeqCst) {
                                    controller
                                        .lock()
                                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                                        .mute();
                                }
                                done.signal();
                            }
                            Command::Restore(done) => {
                                controller
                                    .lock()
                                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                                    .restore();
                                done.signal();
                            }
                        }
                    }
                })
                .ok()?;
            *slot = Some(Worker {
                sender: Some(sender),
                thread: Some(thread),
            });
        }
        let (done, future) = Completion::pair();
        let sent = slot
            .as_ref()
            .and_then(|worker| worker.sender.as_ref())
            .is_some_and(|sender| sender.send(make_command(done)).is_ok());
        sent.then_some(future)
    }

    pub async fn mute(&self) {
        let future = self.enqueue(Command::Mute, true);
        if let Some(future) = future {
            future.await;
        }
    }

    pub async fn restore(&self) {
        let future = self.enqueue(Command::Restore, false);
        if let Some(future) = future {
            future.await;
        }
    }
}

impl OutputMuteHandle<SystemAudioOutput> {
    pub async fn mute_system(&self) {
        if self.register_exit {
            register_for_exit(&self.controller, &self.shutting_down);
        }
        self.mute().await;
    }
}

impl<B: AudioOutputBackend + 'static> Drop for OutputMuteHandle<B> {
    fn drop(&mut self) {
        self.shutting_down.store(true, Ordering::SeqCst);
        let worker = self
            .worker
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        if let Some(mut worker) = worker {
            drop(worker.sender.take());
            if let Some(thread) = worker.thread.take() {
                if thread.thread().id() != std::thread::current().id() {
                    let _ = thread.join();
                }
            }
        }
        self.controller
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .restore_all();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::task::{Context, Poll, Wake, Waker};

    use rn_gpui_output_mute::{AudioOutputBackend, OutputDeviceState};

    use super::OutputMuteHandle;

    struct ThreadWake(std::thread::Thread);

    impl Wake for ThreadWake {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        let mut future = std::pin::pin!(future);
        let waker = Waker::from(Arc::new(ThreadWake(std::thread::current())));
        let mut cx = Context::from_waker(&waker);
        loop {
            match future.as_mut().poll(&mut cx) {
                Poll::Ready(output) => return output,
                Poll::Pending => std::thread::park(),
            }
        }
    }

    #[derive(Clone)]
    struct FakeBackend {
        muted: Arc<Mutex<bool>>,
        calls: Arc<Mutex<Vec<(String, bool)>>>,
    }

    impl FakeBackend {
        fn new(initial_muted: bool) -> Self {
            Self {
                muted: Arc::new(Mutex::new(initial_muted)),
                calls: Arc::new(Mutex::new(Vec::new())),
            }
        }

        fn calls(&self) -> Vec<(String, bool)> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl AudioOutputBackend for FakeBackend {
        fn read_default_output(&self) -> Option<OutputDeviceState> {
            Some(OutputDeviceState {
                device_id: "default".to_string(),
                is_muted: *self.muted.lock().unwrap(),
            })
        }

        fn set_mute(&self, device_id: &str, muted: bool) -> bool {
            self.calls
                .lock()
                .unwrap()
                .push((device_id.to_string(), muted));
            *self.muted.lock().unwrap() = muted;
            true
        }
    }

    #[test]
    fn serial_handle_preserves_fifo_order_and_restores_on_drop() {
        let backend = FakeBackend::new(false);
        {
            let handle = OutputMuteHandle::new_for_test(backend.clone());
            // Stray restore before any mute is a no-op and spawns no worker.
            block_on(handle.restore());
            assert!(backend.calls().is_empty());

            block_on(handle.mute());
            block_on(handle.mute());
            block_on(handle.restore());
            assert_eq!(backend.calls(), vec![("default".to_string(), true)]);
            // Drop with one remaining active claim restores output.
        }
        assert_eq!(
            backend.calls(),
            vec![
                ("default".to_string(), true),
                ("default".to_string(), false)
            ]
        );
    }
}
