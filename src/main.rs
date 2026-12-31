#![cfg_attr(not(test), windows_subsystem = "windows")]
mod desktop;
mod engine;
mod gguf;
mod gpu;
mod hub;
mod knowledge;
mod media;
mod speech;
mod sys;
mod tools;
mod train;
mod vision;
mod voice;
fn main() {
    if let Err(error) = desktop::run() {
        rfd::MessageDialog::new()
            .set_title("Mote could not start")
            .set_description(error.to_string())
            .set_level(rfd::MessageLevel::Error)
            .show();
    }
}
