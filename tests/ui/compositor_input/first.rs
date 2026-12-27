fn main() {
    let result = input_window::run(
        "first",
        |width, height| (width * 3 / 4, height / 4),
        || Command::new("/bin/input-second").spawn().map(drop),
    );
    if let Err(e) = result {
        println!("input-first: FAIL {e}");
        exit(1);
    }
}
