// WinterIsComing: snow on your Mac desktop.
// Snow falls behind your windows on every display, piles up on top of them, on the Dock and at the
// bottom of the screen, rides along when you move a window and comes off as powder when you shake it.
// Run:   cargo run --release   (a ❄︎ appears in the menu bar)

mod model;
mod icon;
mod snapshot;

#[cfg(target_os = "macos")]
mod mac;

#[cfg(target_os = "macos")]
fn main() {
    std::process::exit(mac::main(std::env::args().collect()));
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("WinterIsComing runs on macOS only. The simulation crates build and test anywhere.");
    std::process::exit(1);
}
