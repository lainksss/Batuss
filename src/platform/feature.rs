use windows::{
    Win32::{
        Devices::HumanInterfaceDevice::*,
        Foundation::{CloseHandle, HANDLE},
        Storage::FileSystem::{
            CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
        },
    },
    core::HSTRING,
};

pub(crate) struct FeaturePort(HANDLE);

impl Drop for FeaturePort {
    fn drop(&mut self) {
        // SAFETY: this wrapper owns the handle returned by CreateFileW.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

impl FeaturePort {
    pub fn open(path: &str) -> Option<Self> {
        // SAFETY: path lives through the call. Request shared metadata access only.
        let handle = unsafe {
            CreateFileW(
                &HSTRING::from(path),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                None,
            )
        }
        .ok()?;
        Some(Self(handle))
    }

    pub fn length(&self) -> Option<usize> {
        self.caps().map(|c| c.FeatureReportByteLength as usize)
    }

    pub fn caps(&self) -> Option<HIDP_CAPS> {
        let mut data = PHIDP_PREPARSED_DATA::default();
        let mut caps = HIDP_CAPS::default();
        // SAFETY: the handle stays open. Free the allocated descriptor once after reading caps.
        unsafe {
            if !HidD_GetPreparsedData(self.0, &mut data) {
                return None;
            }
            let status = HidP_GetCaps(data, &mut caps);
            HidD_FreePreparsedData(data);
            (status == HIDP_STATUS_SUCCESS).then_some(caps)
        }
    }

    pub fn send(&self, bytes: &[u8]) -> bool {
        // SAFETY: synchronous call with a live handle and a complete input slice.
        unsafe { HidD_SetFeature(self.0, bytes.as_ptr().cast(), bytes.len() as u32) }
    }

    pub fn input(&self, bytes: &mut [u8]) -> bool {
        // SAFETY: this synchronous call borrows the entire writable report buffer.
        unsafe { HidD_GetInputReport(self.0, bytes.as_mut_ptr().cast(), bytes.len() as u32) }
    }

    pub fn receive(&self, bytes: &mut [u8]) -> bool {
        // SAFETY: the mutable report buffer remains valid for the synchronous call.
        unsafe { HidD_GetFeature(self.0, bytes.as_mut_ptr().cast(), bytes.len() as u32) }
    }
}
