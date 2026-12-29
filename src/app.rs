use crate::{
    inventory::Inventory,
    platform::{Targets, events},
};
use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};

pub enum Event {
    Change,
    Sleep,
    Resume,
    Done(u64, Instant, Result<Inventory, String>),
}
#[derive(Default)]
struct State {
    generation: u64,
    sleeping: bool,
    failures: u32,
}
impl State {
    fn invalidate(&mut self, sleep: Option<bool>) {
        self.generation += 1;
        self.failures = 0;
        if let Some(value) = sleep {
            self.sleeping = value;
        }
    }
    fn accepts(&self, id: u64) -> bool {
        !self.sleeping && self.generation == id
    }
    fn interval(&mut self, failed: bool) -> Duration {
        self.failures = if failed {
            (self.failures + 1).min(3)
        } else {
            0
        };
        Duration::from_secs(300 << self.failures)
    }
}
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    monitor(None)
}
pub fn monitor(gui: Option<crate::ui::Bridge>) -> Result<(), Box<dyn std::error::Error>> {
    if cfg!(feature = "simulator") {
        return Err("Watch requires a hardware build".into());
    }
    // SAFETY: both threads own their WinRT apartment for the session.
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let result = session(gui);
    unsafe { RoUninitialize() };
    result
}
fn session(gui: Option<crate::ui::Bridge>) -> Result<(), Box<dyn std::error::Error>> {
    let (tx, rx) = gui
        .as_ref()
        .map(|g| g.channel.take().unwrap())
        .unwrap_or_else(mpsc::channel);
    let _listeners = events::listen(tx.clone())?;
    let (jobs, worker) = mpsc::channel::<(u64, bool)>();
    thread::spawn(move || {
        // SAFETY: all cached WinRT objects drop before apartment shutdown.
        if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
            return;
        }
        let mut targets = None;
        for (id, rebuild) in worker {
            let start = Instant::now();
            let result = (|| {
                if rebuild || targets.is_none() {
                    targets = Some(Targets::discover(false)?);
                }
                targets.as_mut().unwrap().read(false)
            })()
            .map_err(|e| e.to_string());
            if result.is_err() {
                targets = None;
            }
            if tx.send(Event::Done(id, start, result)).is_err() {
                break;
            }
        }
        drop(targets);
        unsafe { RoUninitialize() };
    });
    println!("Watching batteries. Press Ctrl+C to stop.");
    let mut state = State::default();
    let mut busy = false;
    let mut rebuild = true;
    let settle = Duration::from_millis(650);
    let mut next = Instant::now() + settle;
    loop {
        let event = if busy && !state.sleeping && !rebuild {
            match rx.recv_timeout(Duration::from_secs(15)) {
                Ok(e) => e,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(_) => {
                    eprintln!("Read timed out. Discarding late results.");
                    Event::Change
                }
            }
        } else if busy || state.sleeping {
            rx.recv()?
        } else {
            match rx.recv_timeout(next.saturating_duration_since(Instant::now())) {
                Ok(e) => e,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(_) => {
                    jobs.send((state.generation, rebuild))?;
                    busy = true;
                    rebuild = false;
                    continue;
                }
            }
        };
        match event {
            Event::Done(id, start, result) => {
                busy = false;
                if !state.accepts(id) {
                    continue;
                }
                let failed = match result {
                    Ok(inv) => {
                        if let Some(g) = &gui {
                            g.push(Some(inv));
                        } else {
                            crate::display(&inv, false, false, start);
                        }
                        false
                    }
                    Err(e) => {
                        if let Some(g) = &gui {
                            g.push(Some(Inventory::default()));
                        }
                        eprintln!("Readings unavailable: {e}");
                        true
                    }
                };
                next = Instant::now() + state.interval(failed);
            }
            e => {
                if let Some(g) = &gui {
                    g.push(None);
                }
                if !rebuild {
                    println!("Readings invalidated. Waiting for fresh data.");
                }
                state.invalidate(match e {
                    Event::Sleep => Some(true),
                    Event::Resume => Some(false),
                    _ => None,
                });
                rebuild = true;
                next = Instant::now() + settle;
            }
        }
    }
    Ok(())
}
#[test]
fn old_replies_never_survive_reconnection() {
    let mut s = State::default();
    s.invalidate(None);
    assert!(!s.accepts(0));
    assert!(s.accepts(1));
}
#[test]
fn device_event_cannot_resume_sleep() {
    let mut s = State::default();
    s.invalidate(Some(true));
    s.invalidate(None);
    assert!(!s.accepts(2));
    s.invalidate(Some(false));
    assert!(!s.accepts(2));
    assert!(s.accepts(3));
}
#[test]
fn bounded_retry_resets_on_success() {
    let mut s = State::default();
    assert_eq!(
        [true, true, true, true, false].map(|fail| s.interval(fail).as_secs()),
        [600, 1200, 2400, 2400, 300]
    );
}
