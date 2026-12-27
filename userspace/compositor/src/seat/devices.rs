use std::convert::Infallible;
use std::io;
use std::num::NonZeroUsize;
use std::sync::Arc;

use libinput::{DeviceEvent, InputBuffer, InputDevices};

const MAX_BUFFERED_EVENTS: NonZeroUsize = NonZeroUsize::new(1024).unwrap();

/// Returns `None` when there is no input device. [`InputReader::fill`] and
/// [`InputForwarder::forward`] block, so each of them needs its own thread.
pub fn open_input() -> io::Result<Option<(InputReader, InputForwarder)>> {
    let devices = match InputDevices::open_all() {
        Ok(devices) => devices,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let buffer = Arc::new(InputBuffer::new(MAX_BUFFERED_EVENTS));
    let forwarder = InputForwarder {
        buffer: Arc::clone(&buffer),
    };
    Ok(Some((InputReader { devices, buffer }, forwarder)))
}

pub struct InputReader {
    devices: InputDevices,
    buffer: Arc<InputBuffer>,
}

impl InputReader {
    pub fn devices(&self) -> &InputDevices {
        &self.devices
    }

    pub fn fill(mut self) -> io::Result<Infallible> {
        self.devices.fill(&self.buffer)
    }
}

pub struct InputForwarder {
    buffer: Arc<InputBuffer>,
}

impl InputForwarder {
    pub fn forward(
        self,
        send_batch: impl Fn(Vec<DeviceEvent>) -> io::Result<()>,
    ) -> io::Result<Infallible> {
        loop {
            let mut batch = vec![self.buffer.pop()];
            self.buffer.drain(&mut batch);
            send_batch(batch)?;
        }
    }
}
