fn main() {
    if let Err(error) = multi_drive_copy::app::entry(true) {
        eprintln!("mdc: {error}");
        std::process::exit(1);
    }
}
