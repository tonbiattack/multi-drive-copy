#![windows_subsystem = "windows"]

fn main() {
    if let Err(error) = multi_drive_copy::app::entry(false) {
        // No console: leave a breadcrumb next to the settings file instead.
        let dir = multi_drive_copy::config::app_dir();
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("mdcw-error.log"), format!("{error}"));
    }
}
