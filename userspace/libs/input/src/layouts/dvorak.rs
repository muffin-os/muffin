use super::{Layout, Row};

pub static DVORAK: Layout = Layout {
    name: "Dvorak",
    grave: Row {
        unshifted: *b"`",
        shifted: *b"~",
    },
    digit_row: Row {
        unshifted: *b"1234567890[]",
        shifted: *b"!@#$%^&*(){}",
    },
    upper_row: Row {
        unshifted: *b"',.pyfgcrl/=",
        shifted: *b"\"<>PYFGCRL?+",
    },
    home_row: Row {
        unshifted: *b"aoeuidhtns-",
        shifted: *b"AOEUIDHTNS_",
    },
    backslash: Row {
        unshifted: *b"\\",
        shifted: *b"|",
    },
    lower_row: Row {
        unshifted: *b";qjkxbmwvz",
        shifted: *b":QJKXBMWVZ",
    },
};
