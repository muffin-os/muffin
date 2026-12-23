//! This module reads the input devices on two threads, so that the main thread can wait
//! for input with a timeout. `InputDevices::fill` and `InputBuffer::pop`
//! block without a timeout, but a channel receive has a timeout.

use std::num::NonZeroUsize;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;
use std::{io, thread};

use libinput::{DeviceEvent, InputBuffer, InputDevices};

const BUFFER_CAPACITY: NonZeroUsize = NonZeroUsize::new(256).unwrap();

/// A `Batch` is one message from the input threads.
type Batch = io::Result<Vec<DeviceEvent>>;

/// `InputSource` gives the events of all `/dev/input/eventN` devices.
pub struct InputSource {
    batches: Receiver<Batch>,
}

impl InputSource {
    /// `InputSource::open` opens the devices and starts the threads
    /// `input-fill` and `input-forward`. Only the events after the call to `open` arrive. The drop of
    /// the `InputSource` does not stop the threads. `input-fill` runs until
    /// a device read fails or the process ends. `input-forward` stops at the
    /// first batch after the drop.
    pub fn open() -> io::Result<Self> {
        let mut devices = InputDevices::open_all()?;
        let buffer = Arc::new(InputBuffer::new(BUFFER_CAPACITY));
        let (sender, batches) = mpsc::channel();
        let failures: Sender<Batch> = sender.clone();
        let filled = Arc::clone(&buffer);
        thread::Builder::new()
            .name("input-fill".to_owned())
            .spawn(move || {
                let Err(e) = devices.fill(&filled);
                let _ = failures.send(Err(e));
            })?;
        thread::Builder::new()
            .name("input-forward".to_owned())
            .spawn(move || {
                loop {
                    let mut batch = vec![buffer.pop()];
                    buffer.drain(&mut batch);
                    if sender.send(Ok(batch)).is_err() {
                        return;
                    }
                }
            })?;
        Ok(Self { batches })
    }

    /// This function waits for events until `timeout` ends, or without a
    /// limit for `None`. It adds the events to `out`. It also adds the events
    /// that arrive during the wait for the first batch. It returns `false` when the
    /// timeout ends before an event arrives.
    pub fn wait(&self, timeout: Option<Duration>, out: &mut Vec<DeviceEvent>) -> io::Result<bool> {
        let first = match timeout {
            None => self.batches.recv().map_err(|_| disconnected())?,
            Some(timeout) => match self.batches.recv_timeout(timeout) {
                Ok(batch) => batch,
                Err(RecvTimeoutError::Timeout) => return Ok(false),
                Err(RecvTimeoutError::Disconnected) => return Err(disconnected()),
            },
        };
        out.extend(first?);
        for batch in self.batches.try_iter() {
            out.extend(batch?);
        }
        Ok(true)
    }
}

fn disconnected() -> io::Error {
    io::Error::other("the input threads stopped")
}
