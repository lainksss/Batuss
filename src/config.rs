use batuss::Battery;
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};
#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct Device {
    pub id: String,
    pub product: String,
    pub alias: String,
    pub kind: usize,
    pub mode: usize,
    pub hidden: bool,
    pub pin: bool,
    pub icon: u64,
    pub alerts: Option<crate::alerts::Rules>,
    pub alert_state: crate::alerts::State,
    #[serde(skip)]
    pub source: String,
    #[serde(skip)]
    pub reading: Option<Battery>,
    #[serde(skip)]
    pub temporary: bool,
}
impl Device {
    fn pause_reads(&self, notifications: bool, defaults: crate::alerts::Rules) -> bool {
        self.hidden
            && !self.pin
            && !self.temporary
            && !(notifications && self.alerts.unwrap_or(defaults).active())
    }
    pub fn name(&self) -> &str {
        if self.alias.is_empty() {
            &self.product
        } else {
            &self.alias
        }
    }
    pub fn glyph(&self) -> &str {
        let p = self.product.to_lowercase();
        let k = if self.kind != 0 {
            self.kind
        } else if p.contains("mouse") || p.contains("orochi") {
            1
        } else if p.contains("keyboard") {
            2
        } else if [
            "blackshark",
            "headset",
            "quantum",
            "arctis",
            "cloud",
            "headphone",
        ]
        .iter()
        .any(|x| p.contains(x))
        {
            3
        } else if p.contains("controller") {
            4
        } else {
            5
        };
        [
            "", "\u{e962}", "\u{e765}", "\u{e7f6}", "\u{e7fc}", "\u{e7f4}",
        ]
        .get(k)
        .unwrap_or(&"\u{e7f4}")
    }
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub version: u32,
    pub updates: crate::updates::Preferences,
    pub notifications: bool,
    pub defaults: crate::alerts::Rules,
    pub language: usize,
    pub theme: usize,
    pub hide_main: bool,
    pub window_position: Option<[i32; 2]>,
    pub devices: Vec<Device>,
    #[serde(skip)]
    pub locked: bool,
}
pub fn dir() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").expect("APPDATA")).join(if !crate::DEV {
        "Batuss"
    } else if cfg!(feature = "simulator") {
        "Batuss-Simulator"
    } else {
        "Batuss-Dev"
    })
}
static HIDDEN: std::sync::Mutex<Vec<u128>> = std::sync::Mutex::new(Vec::new());
pub fn paused(id: Option<u128>) -> bool {
    id.is_some_and(|x| HIDDEN.lock().unwrap().contains(&x))
}
impl Config {
    pub fn filters(&self) -> bool {
        let ids: Vec<_> = self
            .devices
            .iter()
            .filter(|d| d.pause_reads(self.notifications, self.defaults))
            .filter_map(|d| u128::from_str_radix(&d.id, 16).ok())
            .collect();
        let mut old = HIDDEN.lock().unwrap();
        let changed = *old != ids;
        *old = ids;
        changed
    }
    pub fn load() -> Self {
        let mut c = Self {
            version: 1,
            ..Default::default()
        };
        match fs::read(dir().join("config.json")) {
            Ok(bytes) => match serde_json::from_slice::<Self>(&bytes) {
                Ok(v)
                    if v.version == 1
                        && v.defaults.valid()
                        && v.theme < 3
                        && v.language < 3
                        && v.devices.iter().all(|d| {
                            d.kind <= 5
                                && d.mode <= 4
                                && d.alerts.is_none_or(crate::alerts::Rules::valid)
                        }) =>
                {
                    return v;
                }
                _ => c.locked = true,
            },
            Err(e) => c.locked = e.kind() != std::io::ErrorKind::NotFound,
        }
        c
    }
    pub fn save(&self) -> std::io::Result<()> {
        if self.locked {
            return Err(std::io::Error::other("Invalid configuration"));
        }
        let root = dir();
        fs::create_dir_all(&root)?;
        let mut json = serde_json::to_value(self)?;
        json["devices"] = serde_json::to_value(
            self.devices
                .iter()
                .filter(|d| !d.temporary)
                .collect::<Vec<_>>(),
        )?;
        fs::write(root.join("config.tmp"), serde_json::to_vec_pretty(&json)?)?;
        fs::rename(root.join("config.tmp"), root.join("config.json"))
    }
    pub fn update(&mut self, inv: crate::inventory::Inventory) -> bool {
        for d in &mut self.devices {
            d.reading = None;
        }
        let mut added = false;
        for (i, g) in inv.groups.iter().enumerate() {
            let c = crate::best(g);
            if c.source == "Windows" && !matches!(c.battery, Ok(Battery::Percent(_))) {
                continue;
            }
            let id = c
                .container
                .map(|x| format!("{x:032x}"))
                .unwrap_or_else(|| format!("{}-{}-{i}", c.source, c.product));
            let level = Some(c.battery.clone().unwrap_or(Battery::Unavailable));
            if let Some(d) = self.devices.iter_mut().find(|d| d.id == id) {
                d.reading = level;
                d.source = c.source.into();
            } else {
                self.devices.push(Device {
                    id,
                    product: c.product.clone(),
                    source: c.source.into(),
                    reading: level,
                    temporary: c.container.is_none(),
                    ..Default::default()
                });
                added |= c.container.is_some();
            }
        }
        added
    }
}
#[test]
fn readings_are_ephemeral() {
    let mut c = Config::default();
    c.update(crate::inventory::simulated());
    assert!(c.devices[0].reading.is_some());
    assert!(!serde_json::to_string(&c).unwrap().contains("reading"));
    c.update(Default::default());
    assert!(c.devices[0].reading.is_none());
}
#[test]
fn window_position_supports_existing_configs_and_left_monitors() {
    let mut config: Config = serde_json::from_str(r#"{"version":1}"#).unwrap();
    assert_eq!(config.window_position, None);
    config.window_position = Some([-1350, 120]);
    let restored: Config = serde_json::from_slice(&serde_json::to_vec(&config).unwrap()).unwrap();
    assert_eq!(restored.window_position, config.window_position);
}
#[test]
fn old_configs_opt_out_and_hidden_devices_follow_alerts() {
    let c: Config = serde_json::from_str(r#"{"version":1}"#).unwrap();
    assert!(!c.notifications);
    let mut d = Device {
        hidden: true,
        ..Device::default()
    };
    assert!(d.pause_reads(c.notifications, c.defaults));
    assert!(!d.pause_reads(true, c.defaults));
    d.alerts = Some(crate::alerts::Rules {
        enabled: false,
        ..c.defaults
    });
    assert!(d.pause_reads(true, c.defaults));
    d.pin = true;
    assert!(!d.pause_reads(true, c.defaults));
}
