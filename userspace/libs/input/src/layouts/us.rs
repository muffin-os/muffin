use super::{Layout, Row};

pub static US: Layout = Layout {
    name: "US",
    grave: Row {
        unshifted: *b"`",
        shifted: *b"~",
    },
    digit_row: Row {
        unshifted: *b"1234567890-=",
        shifted: *b"!@#$%^&*()_+",
    },
    upper_row: Row {
        unshifted: *b"qwertyuiop[]",
        shifted: *b"QWERTYUIOP{}",
    },
    home_row: Row {
        unshifted: *b"asdfghjkl;'",
        shifted: *b"ASDFGHJKL:\"",
    },
    backslash: Row {
        unshifted: *b"\\",
        shifted: *b"|",
    },
    lower_row: Row {
        unshifted: *b"zxcvbnm,./",
        shifted: *b"ZXCVBNM<>?",
    },
};
