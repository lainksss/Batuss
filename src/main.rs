mod alerts;
mod app;
mod config;
mod devices;
mod i18n;
mod inventory;
mod platform;
mod ui;

use batuss::Battery;
use inventory::Collection;
use std::time::Instant;

fn best(group: &[Collection]) -> &Collection {
    group
        .iter()
        .max_by_key(|item| match item.battery {
            Ok(Battery::Percent(_)) => 5,
            Ok(Battery::Level(_) | Battery::Scale { .. } | Battery::NoBattery) => 4,
            _ if matches!(item.source, "USB" | "Bluetooth") => 0,
            _ if item.source != "Windows" => 3,
            Err(_) | Ok(Battery::Invalid(_)) => 2,
            _ => 1,
        })
        .expect("inventory groups are nonempty")
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (verbose, dump) = match std::env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [arg] if arg == "--watch" => return app::run(),
        [arg] if arg == "--tray" => return ui::run(),
        [arg] if arg == "--quit" => return ui::quit(),
        [] => (false, false),
        [arg] if arg == "--list" => (false, false),
        [arg] if arg == "--verbose" => (true, false),
        [arg] if arg == "--dump" => (true, true),
        _ => {
            return Err(
                "Usage: Batuss-Dev [--list | --verbose | --dump | --watch | --tray | --quit]"
                    .into(),
            );
        }
    };
    let start = Instant::now();
    let inventory = if cfg!(feature = "simulator") {
        inventory::simulated()
    } else {
        platform::scan(dump)?
    };
    display(&inventory, verbose, dump, start);
    Ok(())
}
fn display(inventory: &inventory::Inventory, verbose: bool, dump: bool, start: Instant) {
    println!(
        "Batuss DEV | {}",
        if cfg!(feature = "simulator") {
            "SIMULATED"
        } else if dump {
            "Device inventory (no vendor queries)"
        } else {
            "Battery check"
        }
    );
    let mut shown = 0;
    for group in &inventory.groups {
        let item = best(group);
        if !verbose && item.source == "Windows" && !matches!(item.battery, Ok(Battery::Percent(_)))
        {
            continue;
        }
        shown += 1;
        let status = match &item.battery {
            Ok(Battery::Percent(n)) => format!("{n}%"),
            Ok(Battery::Level(level)) => format!("{level:?}"),
            Ok(Battery::Scale { step, maximum }) => format!("{step}/{maximum}"),
            Ok(Battery::NoBattery) => "no battery".into(),
            Ok(Battery::Invalid(n)) => format!("invalid ({n})"),
            Ok(Battery::Unavailable) if dump => "not queried".into(),
            Ok(Battery::Unavailable) => "unavailable".into(),
            Err(error) => format!("unavailable ({error})"),
        };
        println!("{} | {} | {}", item.product.trim(), status, item.source);
        if verbose {
            for c in group {
                if c.source == "USB" {
                    println!("  USB {:04X}:{:04X} {}", c.vid, c.pid, c.product.trim());
                    continue;
                }
                if let Some([input, output, feature]) = c.reports {
                    println!("  HID reports (bytes) in={input} out={output} feature={feature}");
                }
                if c.interface == -1 && c.vid == 0 {
                    println!("  {} {:?}", c.source, c.battery);
                    continue;
                }
                println!(
                    "  {:04X}:{:04X} rev={:04X} interface={} usage={:04X}:{:04X} {} {:?}",
                    c.vid, c.pid, c.revision, c.interface, c.page, c.usage, c.source, c.battery
                );
            }
        }
    }
    println!(
        "{shown} shown / {} groups scanned | {:.2?}",
        inventory.groups.len(),
        start.elapsed()
    );
}

#[test]
fn valid_reading_beats_missing_sibling() {
    let inventory = inventory::simulated();
    assert_eq!(best(&inventory.groups[0]).battery, Ok(Battery::Percent(41)));
}
