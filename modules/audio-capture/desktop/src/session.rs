//! One run of capture, from opening the input to closing it.
//!
//! A platform audio stream is not `Send`: it has to be created and dropped on
//! one thread. The session owns that thread. The input is opened on it, its
//! callback hands samples back through a channel, and the same thread runs the
//! pipeline and reports frames. Stopping, or dropping the session, ends the
//! thread and with it the stream, and returns only once both are gone.

use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread::{self, JoinHandle};

use futures::channel::oneshot;

use crate::error::CaptureError;
use crate::pipeline::{Frame, Pipeline};

/// What an opened input delivers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Format {
    pub sample_rate: u32,
    pub channels: u16,
}

pub enum Event {
    Frame(Frame),
    /// The input failed. Capture has ended.
    Failed(CaptureError),
}

enum Message {
    Samples(Vec<f32>),
    Failed(CaptureError),
    Stop,
}

/// Where an input's audio callback sends what it captured.
#[derive(Clone)]
pub struct Deliver(Sender<Message>);

impl Deliver {
    /// Interleaved samples at the input's format.
    pub fn samples(&self, interleaved: Vec<f32>) {
        let _ = self.0.send(Message::Samples(interleaved));
    }

    /// The input cannot continue.
    pub fn failed(&self, error: CaptureError) {
        let _ = self.0.send(Message::Failed(error));
    }
}

pub trait Input: Send + 'static {
    /// What keeps the input running. The capture thread holds it until capture
    /// ends, and dropping it closes the input.
    type Stream;

    /// Opens the input and starts it, so that `deliver` receives what it
    /// captures.
    fn open(self, deliver: Deliver) -> Result<(Format, Self::Stream), CaptureError>;
}

pub struct Session {
    control: Sender<Message>,
    thread: Option<JoinHandle<()>>,
}

impl Session {
    /// Opens `input` and resolves once it is running, or with the reason it
    /// could not be opened. Frames, and the failure that ends capture, go to
    /// `emit` from the capture thread.
    pub async fn start<I: Input>(
        input: I,
        emit: impl FnMut(Event) + Send + 'static,
    ) -> Result<Session, CaptureError> {
        let (control, messages) = channel();
        let (ready, opened) = oneshot::channel();
        let deliver = Deliver(control.clone());
        let thread = thread::Builder::new()
            .name("audio-capture".to_string())
            .spawn(move || run(input, deliver, messages, ready, emit))
            .map_err(CaptureError::failed)?;
        let session = Session {
            control,
            thread: Some(thread),
        };
        match opened.await {
            Ok(Ok(())) => Ok(session),
            Ok(Err(error)) => Err(error),
            Err(_) => Err(CaptureError::failed("the capture thread stopped")),
        }
    }

    /// Whether capture has ended on its own, because the input failed.
    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().map_or(true, JoinHandle::is_finished)
    }

    /// Closes the input and waits for the capture thread to end.
    pub fn stop(self) {}
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.control.send(Message::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run<I: Input>(
    input: I,
    deliver: Deliver,
    messages: Receiver<Message>,
    ready: oneshot::Sender<Result<(), CaptureError>>,
    mut emit: impl FnMut(Event),
) {
    let (format, _stream) = match input.open(deliver) {
        Ok(opened) => opened,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    let mut pipeline = Pipeline::new(format.sample_rate, format.channels);
    let _ = ready.send(Ok(()));

    for message in messages {
        match message {
            Message::Samples(samples) => {
                for frame in pipeline.push(&samples) {
                    emit(Event::Frame(frame));
                }
            }
            Message::Failed(error) => {
                emit(Event::Failed(error));
                break;
            }
            Message::Stop => break,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::CaptureErrorKind;
    use crate::pipeline::FRAME_SAMPLES;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::RecvTimeoutError;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    const PATIENCE: Duration = Duration::from_secs(5);

    #[derive(Default)]
    struct Counts {
        opened: AtomicUsize,
        closed: AtomicUsize,
    }

    /// An input with no device behind it: the test plays the audio callback
    /// through the `Deliver` that `open` hands out.
    struct Scripted {
        format: Format,
        counts: Arc<Counts>,
        deliver: Sender<Deliver>,
        refusal: Option<CaptureError>,
    }

    struct ScriptedStream(Arc<Counts>);

    impl Drop for ScriptedStream {
        fn drop(&mut self) {
            self.0.closed.fetch_add(1, Ordering::SeqCst);
        }
    }

    impl Input for Scripted {
        type Stream = ScriptedStream;

        fn open(self, deliver: Deliver) -> Result<(Format, ScriptedStream), CaptureError> {
            if let Some(error) = self.refusal {
                return Err(error);
            }
            self.counts.opened.fetch_add(1, Ordering::SeqCst);
            let _ = self.deliver.send(deliver);
            Ok((self.format, ScriptedStream(self.counts)))
        }
    }

    struct Rig {
        counts: Arc<Counts>,
        events: Receiver<Event>,
        deliver: Receiver<Deliver>,
    }

    fn mono_16k() -> Format {
        Format {
            sample_rate: 16_000,
            channels: 1,
        }
    }

    fn start(
        counts: &Arc<Counts>,
        format: Format,
        refusal: Option<CaptureError>,
    ) -> (Result<Session, CaptureError>, Rig) {
        let (deliver_tx, deliver) = channel();
        let (events_tx, events) = channel();
        let input = Scripted {
            format,
            counts: counts.clone(),
            deliver: deliver_tx,
            refusal,
        };
        let session = futures::executor::block_on(Session::start(input, move |event| {
            let _ = events_tx.send(event);
        }));
        (
            session,
            Rig {
                counts: counts.clone(),
                events,
                deliver,
            },
        )
    }

    fn next_event(events: &Receiver<Event>) -> Event {
        events.recv_timeout(PATIENCE).expect("an event")
    }

    #[test]
    fn captured_audio_arrives_as_frames_in_the_target_format() {
        let counts = Arc::default();
        let format = Format {
            sample_rate: 48_000,
            channels: 2,
        };
        let (session, rig) = start(&counts, format, None);
        let session = session.expect("started");
        let deliver = rig.deliver.recv().expect("the input was opened");

        // 40 ms of stereo at 48 kHz is one frame at 16 kHz.
        deliver.samples([0.5, 0.5].repeat(1_920));

        let Event::Frame(frame) = next_event(&rig.events) else {
            panic!("expected a frame");
        };
        assert_eq!(frame.pcm.len(), FRAME_SAMPLES);
        assert!(frame.level > 0.0);
        session.stop();
    }

    #[test]
    fn stopping_closes_the_input_and_ends_the_thread() {
        let counts = Arc::default();
        let (session, rig) = start(&counts, mono_16k(), None);
        let session = session.expect("started");
        let deliver = rig.deliver.recv().expect("the input was opened");
        assert_eq!(rig.counts.closed.load(Ordering::SeqCst), 0);

        session.stop();

        assert_eq!(rig.counts.closed.load(Ordering::SeqCst), 1);
        assert!(
            matches!(
                rig.events.try_recv(),
                Err(std::sync::mpsc::TryRecvError::Disconnected)
            ),
            "the capture thread still holds the emitter"
        );
        // A callback that outlives the session has nowhere to send to.
        deliver.samples(vec![0.5; FRAME_SAMPLES]);
    }

    #[test]
    fn an_input_that_cannot_open_is_reported_and_leaves_nothing_running() {
        let counts = Arc::default();
        let refusal = CaptureError::new(CaptureErrorKind::NoInputDevice, "no microphone");
        let (session, rig) = start(&counts, mono_16k(), Some(refusal.clone()));

        assert_eq!(session.err(), Some(refusal));
        assert_eq!(rig.counts.opened.load(Ordering::SeqCst), 0);
        assert!(matches!(
            rig.events.recv_timeout(PATIENCE),
            Err(RecvTimeoutError::Disconnected)
        ));
    }

    #[test]
    fn a_failing_input_reports_why_and_ends_capture() {
        let counts = Arc::default();
        let (session, rig) = start(&counts, mono_16k(), None);
        let session = session.expect("started");
        let deliver = rig.deliver.recv().expect("the input was opened");

        deliver.failed(CaptureError::failed("device unplugged"));

        let Event::Failed(error) = next_event(&rig.events) else {
            panic!("expected a failure");
        };
        assert_eq!(error.message, "device unplugged");
        assert_eq!(error.kind, CaptureErrorKind::Failed);
        assert!(matches!(
            rig.events.recv_timeout(PATIENCE),
            Err(RecvTimeoutError::Disconnected)
        ));
        let deadline = Instant::now() + PATIENCE;
        while !session.is_finished() {
            assert!(Instant::now() < deadline, "the capture thread did not end");
            thread::yield_now();
        }
        assert_eq!(rig.counts.closed.load(Ordering::SeqCst), 1);
        session.stop();
    }

    #[test]
    fn capture_starts_again_after_it_stopped() {
        let counts = Arc::default();
        for round in 1..=3 {
            let (session, rig) = start(&counts, mono_16k(), None);
            let session = session.expect("started");
            let deliver = rig.deliver.recv().expect("the input was opened");
            deliver.samples(vec![0.25; FRAME_SAMPLES]);
            assert!(matches!(next_event(&rig.events), Event::Frame(_)));
            session.stop();
            assert_eq!(counts.opened.load(Ordering::SeqCst), round);
            assert_eq!(counts.closed.load(Ordering::SeqCst), round);
        }
    }
}
