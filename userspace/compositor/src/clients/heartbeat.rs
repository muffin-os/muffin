use std::time::{Duration, Instant};

/// A client gets the next `Ping` this long after its last answer.
const PING_INTERVAL: Duration = Duration::from_secs(1);
/// A client that does not answer a `Ping` for this time gets the flag `no
/// answer`.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(2);

pub enum Beat {
    SendPing { serial: u32 },
    BecameUnresponsive,
}

enum State {
    Idle { ping_at: Instant },
    AwaitingPong { deadline: Instant },
    Unresponsive,
}

pub struct Heartbeat {
    last_ping_serial: u32,
    state: State,
}

impl Heartbeat {
    pub fn new(first_ping_at: Instant) -> Self {
        Self {
            last_ping_serial: 0,
            state: State::Idle {
                ping_at: first_ping_at,
            },
        }
    }

    pub fn next_beat(&self) -> Option<Instant> {
        match self.state {
            State::Idle { ping_at } => Some(ping_at),
            State::AwaitingPong { deadline } => Some(deadline),
            State::Unresponsive => None,
        }
    }

    pub fn beat(&mut self, now: Instant) -> Option<Beat> {
        match self.state {
            State::Idle { ping_at } if ping_at <= now => {
                self.last_ping_serial = self.last_ping_serial.wrapping_add(1);
                self.state = State::AwaitingPong {
                    deadline: now + ANSWER_TIMEOUT,
                };
                Some(Beat::SendPing {
                    serial: self.last_ping_serial,
                })
            }
            State::AwaitingPong { deadline } if deadline <= now => {
                self.state = State::Unresponsive;
                Some(Beat::BecameUnresponsive)
            }
            State::Idle { .. } | State::AwaitingPong { .. } | State::Unresponsive => None,
        }
    }

    pub fn receive_pong(&mut self, serial: u32, now: Instant) {
        if serial != self.last_ping_serial || matches!(self.state, State::Idle { .. }) {
            return;
        }
        let had_no_answer = matches!(self.state, State::NoAnswer);
        self.state = State::Idle {
            ping_at: now + PONG_TO_PING_DELAY,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // We copy the timeout from `docs/design/components/window.md`. If the test
    // used `ANSWER_TIMEOUT`, a wrong value in the code would also pass the test.
    const DESIGN_ANSWER_TIMEOUT: Duration = Duration::from_secs(2);

    #[test]
    fn a_silent_client_becomes_unresponsive_at_the_deadline_of_the_design() {
        let start = Instant::now();
        let deadline = start + DESIGN_ANSWER_TIMEOUT;
        let mut heartbeat = Heartbeat::new(start);
        assert!(matches!(heartbeat.beat(start), Some(Beat::SendPing { .. })));

        assert_eq!(heartbeat.next_beat(), Some(deadline));
        let before_deadline = deadline - Duration::from_millis(1);
        assert!(heartbeat.beat(before_deadline).is_none());
        assert!(matches!(
            heartbeat.beat(deadline),
            Some(Beat::BecameUnresponsive)
        ));
    }
}
