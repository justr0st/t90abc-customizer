//! hidapi transport for the flash protocol.
use hidapi::{HidApi, HidDevice};
use std::time::Duration;
use t90_core::flash::{flash_atk, FlashIo, FlashResult, USB_PID, USB_VID};
use t90_core::Error;

pub struct HidIo {
    dev: HidDevice,
}

impl FlashIo for HidIo {
    fn send(&mut self, frame: &[u8; 64]) -> Result<(), Error> {
        let mut buf = [0u8; 65]; // report ID 0, then the 64-byte report
        buf[1..].copy_from_slice(frame);
        self.dev
            .write(&buf)
            .map_err(|e| Error(format!("USB write failed: {e}")))?;
        Ok(())
    }
    fn recv(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, Error> {
        let mut buf = [0u8; 65];
        let ms = timeout.as_millis().clamp(1, i32::MAX as u128) as i32;
        match self.dev.read_timeout(&mut buf, ms) {
            Ok(0) => Ok(None),
            Ok(n) => Ok(Some(buf[..n].to_vec())),
            Err(e) => Err(Error(format!("USB read failed: {e}"))),
        }
    }
    fn drain(&mut self) {
        let mut buf = [0u8; 65];
        while matches!(self.dev.read_timeout(&mut buf, 0), Ok(n) if n > 0) {}
    }
}

/// Opens the first T90 found in update mode.
pub fn open_iron() -> Result<HidIo, Error> {
    let api = HidApi::new().map_err(|e| Error(format!("Cannot access USB devices: {e}")))?;
    let info = api
        .device_list()
        .find(|d| d.vendor_id() == USB_VID && d.product_id() == USB_PID)
        .ok_or_else(|| {
            Error::new(
                "No T90 in update mode found. Unplug the iron, hold B (the button nearest the screen), plug in USB with a data cable and keep holding B about 4 s until the screen shows update mode, then try again.",
            )
        })?;
    let dev = info
        .open_device(&api)
        .map_err(|e| Error(format!("Could not open the iron: {e}")))?;
    Ok(HidIo { dev })
}

pub fn flash(
    atk: &[u8],
    progress: &mut dyn FnMut(f64),
    log: &mut dyn FnMut(&str),
) -> Result<FlashResult, Error> {
    t90_core::flash::check_image(atk)?;
    let mut io = open_iron()?;
    flash_atk(&mut io, atk, progress, log)
}
