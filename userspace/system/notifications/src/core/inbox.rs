use std::io;

use compositor_protocol::{MAX_MESSAGE_BYTES, read_message};
use muffin_notify::Request;

/// An application can send a message in parts. The bytes of a message stay here until its last byte
/// arrives, so the client does not wait for a slow application.
#[derive(Debug, Default)]
pub struct Inbox {
    bytes: Vec<u8>,
}

impl Inbox {
    pub fn push(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    /// Returns `None` when the last byte of the next request did not arrive.
    pub fn next_request(&mut self) -> io::Result<Option<Request>> {
        let Some(&length_prefix) = self.bytes.first_chunk() else {
            return Ok(None);
        };
        let body_len_bytes = u32::from_le_bytes(length_prefix);
        let message_len_bytes = length_prefix.len() + body_len_bytes as usize;
        // `read_message` refuses the length of a message that is too long, so we do not collect its
        // bytes.
        let is_too_long = body_len_bytes > MAX_MESSAGE_BYTES;
        if !is_too_long && self.bytes.len() < message_len_bytes {
            return Ok(None);
        }
        let request = read_message(&mut self.bytes.as_slice())?;
        self.bytes.drain(..message_len_bytes);
        Ok(request)
    }
}

#[cfg(test)]
mod tests {
    use compositor_protocol::write_message;

    use super::*;
    use crate::center::tests::notification;

    fn message(title: &str) -> Vec<u8> {
        let mut bytes = Vec::new();
        write_message(&mut bytes, &Request::Show(notification(title))).unwrap();
        bytes
    }

    #[test]
    fn given_messages_in_parts_when_pushed_then_each_request_after_its_last_byte() {
        let bytes = [message("a"), message("b")].concat();
        let first_message_end = message("a").len();
        let mut inbox = Inbox::default();

        for (byte, pushed_count) in bytes.iter().zip(1..) {
            inbox.push(&[*byte]);
            let expected_title = if pushed_count == first_message_end {
                Some("a")
            } else if pushed_count == bytes.len() {
                Some("b")
            } else {
                None
            };
            let expected = expected_title.map(|title| Request::Show(notification(title)));
            assert_eq!(inbox.next_request().unwrap(), expected, "{pushed_count}");
        }
    }

    #[test]
    fn given_two_messages_in_one_part_when_read_then_the_two_in_sequence() {
        let mut inbox = Inbox::default();
        inbox.push(&[message("a"), message("b")].concat());

        for title in ["a", "b"] {
            let request = inbox.next_request().unwrap();
            assert_eq!(request, Some(Request::Show(notification(title))));
        }
        assert_eq!(inbox.next_request().unwrap(), None);
    }

    #[test]
    fn given_message_that_is_too_long_or_wrong_when_read_then_error() {
        let too_long = (MAX_MESSAGE_BYTES + 1).to_le_bytes().to_vec();
        let wrong = [&2_u32.to_le_bytes()[..], b"{}"].concat();
        for bytes in [too_long, wrong] {
            let mut inbox = Inbox::default();
            inbox.push(&bytes);

            assert!(inbox.next_request().is_err(), "{bytes:?}");
        }
    }
}
