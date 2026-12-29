use crate::platform::feature::FeaturePort;
use batuss::Battery;
use hidapi::{DeviceInfo, HidApi};
mod catalog;
mod packets;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Query {
    ByKeyboard(bool),
    NuPhy(bool),
    Pelta,
    Blk(bool),
    MchoseAudio,
    Barracuda,
    G325,
    Compx,
    CoolerMaster,
    Msi,
    Kone,
    Syn,
    Maono,
    Glw,
    Cherry,
    Evision(u8),
    Aerox(u8),
    AeroxGen2(u8),
    Arctis,
    Nova5,
    Nova7(bool),
    RogKeyboard(usize),
    RogMouse(bool),
}

pub(super) fn check(
    api: &HidApi,
    info: &DeviceInfo,
) -> Option<(&'static str, Result<Battery, String>)> {
    let id = (info.vendor_id(), info.product_id());
    let channel = (info.usage_page(), info.usage(), info.interface_number());
    let (label, query) = catalog::lookup(id, channel, info.product_string().unwrap_or(""))?;
    let caps = FeaturePort::open(&info.path().to_string_lossy())?.caps()?;
    let size = caps.OutputReportByteLength;
    if !query.accepts(caps.InputReportByteLength, size) {
        return None;
    }
    let result = api
        .open_path(info.path())
        .map_err(|e| e.to_string())
        .and_then(|device| {
            if query == Query::Compx {
                let link = super::exchange(&device, &packets::compx(3), |r| {
                    packets::checked_compx(r, 3)
                })
                .map_err(|e| e.to_string())?;
                if link != 1 {
                    return Ok(Battery::Unavailable);
                }
            }
            let mut request = query.request();
            if request.len() > usize::from(size) {
                return Err("HID report too small".into());
            }
            request.resize(usize::from(size), 0);
            super::exchange(&device, &request, |r| query.decode(&request, r))
                .map_err(|e| e.to_string())
        });
    Some((label, result))
}
