use batuss::Battery;
use std::collections::BTreeMap;
pub struct Text(BTreeMap<String, String>);
impl Text {
    pub fn new(lang: usize) -> Self {
        let french = lang == 1
            || (lang == 0
                && unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() } & 1023
                    == 12);
        Self(
            serde_json::from_str(if french {
                include_str!("../locales/fr.json")
            } else {
                include_str!("../locales/en.json")
            })
            .unwrap(),
        )
    }
    pub fn t(&self, k: &str) -> &str {
        &self.0[k]
    }
    pub fn level(&self, b: Option<Battery>) -> String {
        match b {
            Some(Battery::Percent(n)) => self.t("percent").replace("{n}", &n.to_string()),
            Some(Battery::Level(l)) => self.t(&format!("{l:?}")).into(),
            Some(Battery::Scale { step, maximum }) => format!("{step}/{maximum}"),
            Some(Battery::NoBattery) => self.t("wired").into(),
            None => self.t("offline").into(),
            _ => self.t("unknown").into(),
        }
    }
}
#[test]
fn catalogs_match() {
    let a = Text::new(1);
    let b = Text::new(2);
    assert!(a.0.keys().eq(b.0.keys()));
    assert_eq!(a.level(Some(Battery::Percent(0))), "0 %");
}
