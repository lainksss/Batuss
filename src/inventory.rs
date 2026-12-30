use batuss::Battery;

#[derive(Debug, Clone)]
#[allow(dead_code)] // Diagnostic fields are printed by the DEV binary only.
pub struct Collection {
    pub container: Option<u128>,
    pub product: String,
    pub reports: Option<[u16; 3]>,
    pub vid: u16,
    pub pid: u16,
    pub revision: u16,
    pub interface: i32,
    pub page: u16,
    pub usage: u16,
    pub source: &'static str,
    pub battery: Result<Battery, String>,
}

impl Collection {
    pub fn endpoint(
        product: String,
        container: Option<u128>,
        source: &'static str,
        battery: Result<Battery, String>,
    ) -> Self {
        Self {
            product,
            reports: None,
            container,
            source,
            battery,
            vid: 0,
            pid: 0,
            revision: 0,
            interface: -1,
            page: 0,
            usage: 0,
        }
    }
}

#[derive(Default, Clone)]
pub struct Inventory {
    pub groups: Vec<Vec<Collection>>,
}

impl Inventory {
    pub fn has_reading(&self, container: Option<u128>) -> bool {
        container.is_some()
            && self.groups.iter().flatten().any(|c| {
                c.container == container
                    && matches!(
                        c.battery,
                        Ok(Battery::Percent(_) | Battery::Scale { .. } | Battery::Level(_))
                    )
            })
    }

    pub fn add(&mut self, item: Collection) {
        // A container groups receiver interfaces, not necessarily paired peripherals.
        if let Some(id) = item.container.filter(|id| *id != 0)
            && let Some(group) = self.groups.iter_mut().find(|g| g[0].container == Some(id))
        {
            group.push(item);
        } else {
            self.groups.push(vec![item]);
        }
    }
}

#[cfg(any(feature = "dev", test))]
#[allow(dead_code)] // Both binaries compile under --all-features.
pub fn simulated() -> Inventory {
    let mut inventory = Inventory::default();
    for (container, interface, raw) in [
        (Some(1), 0, None),
        (Some(1), 1, Some(41)),
        (Some(2), 0, Some(0)),
        (None, 0, Some(255)),
        (None, 0, None),
    ] {
        inventory.add(Collection {
            container,
            reports: None,
            product: "Simulated receiver".into(),
            vid: 0xffff,
            pid: 1,
            revision: 1,
            interface,
            page: 1,
            usage: 2,
            source: "Simulator",
            battery: Ok(raw.into()),
        });
    }
    inventory
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_product_and_unknown_ids_do_not_merge() {
        let inventory = simulated();
        assert_eq!(
            inventory.groups.iter().map(Vec::len).collect::<Vec<_>>(),
            [2, 1, 1, 1]
        );
    }
}

#[test]
fn fallback_is_scoped_to_the_current_container() {
    let mut inventory = Inventory::default();
    inventory.add(Collection::endpoint(
        "Unknown brand".into(),
        Some(42),
        "Windows",
        Ok(Battery::Unavailable),
    ));
    assert!(!inventory.has_reading(Some(42)));
    inventory.add(Collection::endpoint(
        "Unknown brand".into(),
        Some(42),
        "Bluetooth GATT",
        Ok(Battery::Percent(0)),
    ));
    assert!(inventory.has_reading(Some(42)));
    assert!(!inventory.has_reading(Some(43)));
    assert!(!inventory.has_reading(None));
    assert_eq!(inventory.groups.len(), 1);
}
pub(crate) fn best(group: &[Collection]) -> &Collection {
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
