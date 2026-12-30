#![windows_subsystem = "windows"]
const DEV: bool = false;
mod alerts;
mod app;
mod config;
mod devices;
mod i18n;
mod inventory;
mod platform;
mod startup;
mod ui;
mod updates;

use inventory::best;
use std::time::Instant;
const NAME: &str = "Batuss";
fn main() -> Result<(), Box<dyn std::error::Error>> {
    match std::env::args().nth(1).as_deref() {
        Some("--quit") => ui::quit(),
        Some("--startup") => ui::run(true),
        _ => ui::run(false),
    }
}
// Only the DEV entry point runs a console monitor.
fn display(_: &inventory::Inventory, _: bool, _: bool, _: Instant) {}
