#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Battery {
    Percent(u8),
    Scale { step: u32, maximum: u32 },
    Level(Level),
    NoBattery,
    Unavailable,
    Invalid(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Empty,
    Critical,
    Good,
    Low,
    Medium,
    High,
    Full,
}

impl From<Option<u8>> for Battery {
    fn from(raw: Option<u8>) -> Self {
        match raw {
            Some(n @ 0..=100) => Self::Percent(n),
            Some(n) => Self::Invalid(n),
            None => Self::Unavailable,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_is_not_empty() {
        assert_eq!(Battery::from(None), Battery::Unavailable);
        assert_eq!(Battery::from(Some(0)), Battery::Percent(0));
    }

    #[test]
    fn preserve_precision_and_reject_out_of_range_values() {
        for n in 0..=100 {
            assert_eq!(Battery::from(Some(n)), Battery::Percent(n));
        }
        for n in 101..=255 {
            assert_eq!(Battery::from(Some(n)), Battery::Invalid(n));
        }
    }
}
