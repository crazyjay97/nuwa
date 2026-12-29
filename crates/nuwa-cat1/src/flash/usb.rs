//! USB transport corresponding to Open's webusb.mjs. Never detach a kernel
//! driver. Follow one physical port across AT -> ROM -> agent -> AT.
use super::{Packet, Transport};
use crate::Result;
use nusb::{
    descriptors::TransferType,
    transfer::{Bulk, In, Out, TransferError},
    DeviceInfo, Endpoint, MaybeFuture,
};
use std::time::{Duration, Instant};

pub const AT: (u16, u16) = (0x3505, 0x0003);
pub const BOOT: (u16, u16) = (0x17d1, 0x0001);

#[derive(Debug, PartialEq, Eq)]
pub struct Location(String, Vec<u8>);

fn location(d: &DeviceInfo) -> Result<Location> {
    if d.port_chain().is_empty() || d.bus_id().is_empty() {
        return Err(
            "USB host did not report a physical port. Cannot follow this device safely.".into(),
        );
    }
    Ok(Location(d.bus_id().to_owned(), d.port_chain().to_owned()))
}

fn ids(d: &DeviceInfo) -> (u16, u16) {
    (d.vendor_id(), d.product_id())
}

fn find() -> Result<Option<DeviceInfo>> {
    let mut list = nusb::list_devices()
        .wait()
        .map_err(|e| format!("USB enumeration failed: {e}"))?
        .filter(|d| matches!(ids(d), AT | BOOT));
    let device = list.next();
    if list.next().is_some() {
        return Err("Multiple AT/Boot devices found. Connect just one badge.".into());
    }
    Ok(device)
}

pub fn at() -> Result<(Location, Usb)> {
    let d = find()?
        .ok_or("No 3505:0003 AT device. Connect one powered badge with a USB data cable.")?;
    if ids(&d) != AT {
        return Err("Already in Boot mode. Restart in AT mode, or use 'nuwa cat1 flash --recover' for an interrupted APP0 update.".into());
    }
    let port = location(&d)?;
    println!("USB      3505:0003 bus {} port {:?}", port.0, port.1);
    Ok((port, open(d)?))
}

pub fn boot() -> Result<(Location, Usb)> {
    let d = find()?.ok_or("No 17d1:0001 Boot device. Connect one badge in Boot mode.")?;
    if ids(&d) != BOOT {
        return Err("Device is in AT mode. Use 'nuwa cat1 flash' without --recover.".into());
    }
    let port = location(&d)?;
    println!("USB      17d1:0001 bus {} port {:?}", port.0, port.1);
    Ok((port, open(d)?))
}

pub fn wait(port: &Location, target: (u16, u16), seconds: u64) -> Result<Usb> {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    loop {
        if let Some(d) = find()? {
            if &location(&d)? != port {
                return Err("USB location changed. Stopped without switching devices.".into());
            }
            if ids(&d) == target {
                return open(d);
            }
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "Timed out waiting for {:04x}:{:04x} on the same USB port",
                target.0, target.1
            ));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub struct Usb {
    input: Endpoint<Bulk, In>,
    output: Endpoint<Bulk, Out>,
}

struct Route {
    number: u8,
    class: u8,
    subclass: u8,
    protocol: u8,
    bulk: Vec<u8>,
}

fn select(mut routes: Vec<Route>, at: bool, revision: u16) -> Result<(u8, u8, u8)> {
    routes.retain(|r| {
        if at {
            (r.class, r.subclass, r.protocol) == (255, 0, 3)
        } else {
            !r.bulk.is_empty()
        }
    });
    let [route] = routes.as_slice() else {
        return Err("Expected exactly one USB data interface".into());
    };
    let mut eps = route.bulk.clone();
    eps.sort_unstable();
    let [out, input] = eps.as_slice() else {
        return Err("Expected one bulk IN and one bulk OUT".into());
    };
    if !(1..=15).contains(out)
        || !(0x81..=0x8f).contains(input)
        || (at && (route.number, *input, *out) != (3, 0x85, 0x0b))
        || (!at && (revision != 0x0200 || !matches!(route.class, 255 | 2 | 10)))
    {
        return Err("Unrecognized AT or Boot USB descriptor".into());
    }
    Ok((route.number, *input, *out))
}

fn open(info: DeviceInfo) -> Result<Usb> {
    let at = ids(&info) == AT;
    let d = info.open().wait().map_err(|e| {
        format!("USB open failed: {e}. Close other flash tools and check USB access.")
    })?;
    let descr = d.device_descriptor();
    if (descr.vendor_id(), descr.product_id()) != ids(&info) {
        return Err("USB device changed".into());
    }
    let cfg = d
        .active_configuration()
        .map_err(|e| format!("Missing active USB configuration: {e:?}"))?;
    let routes = cfg
        .interface_alt_settings()
        .filter(|a| a.alternate_setting() == 0)
        .map(|a| Route {
            number: a.interface_number(),
            class: a.class(),
            subclass: a.subclass(),
            protocol: a.protocol(),
            bulk: a
                .endpoints()
                .filter(|ep| ep.transfer_type() == TransferType::Bulk)
                .map(|ep| ep.address())
                .collect(),
        })
        .collect();
    let (number, rx, tx) = select(routes, at, descr.device_version())?;
    let intf=d.claim_interface(number).wait().map_err(|e|format!("Cannot claim USB interface {number}: {e}. Close serial terminals, Studio and web flash pages."))?;
    if intf.get_alt_setting() != 0 {
        return Err("Unexpected alternate USB setting".into());
    }
    let input = intf.endpoint::<Bulk, In>(rx).map_err(|e| e.to_string())?;
    let output = intf.endpoint::<Bulk, Out>(tx).map_err(|e| e.to_string())?;
    if !(1..=1024).contains(&input.max_packet_size()) {
        return Err("Invalid USB packet size".into());
    }
    Ok(Usb { input, output })
}

impl Transport for Usb {
    fn send(&mut self, bytes: &[u8]) -> Result<()> {
        // Keep a read pending during writes, including the two ROM sync words.
        if self.input.pending() == 0 {
            let buf = self.input.allocate(self.input.max_packet_size());
            self.input.submit(buf);
        }
        let result = self
            .output
            .transfer_blocking(bytes.to_vec().into(), Duration::from_millis(4500));
        result
            .status
            .map_err(|e| format!("USB write failed: {e}. No retry."))?;
        if result.actual_len != bytes.len() {
            return Err("Short USB write. No retry.".into());
        }
        Ok(())
    }
    fn receive(&mut self, timeout: Duration) -> Result<Packet> {
        if self.input.pending() == 0 {
            let buf = self.input.allocate(self.input.max_packet_size());
            self.input.submit(buf);
        }
        let Some(c) = self.input.wait_next_complete(timeout) else {
            return Ok(Packet::Timeout);
        };
        match c.status {
            Err(TransferError::Disconnected) => Ok(Packet::Disconnected),
            Err(e) => Err(format!("USB read failed: {e}")),
            Ok(()) => Ok(Packet::Bytes(c.buffer.to_vec())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn route(ep: &[u8]) -> Route {
        Route {
            number: 3,
            class: 255,
            subclass: 0,
            protocol: 3,
            bulk: ep.to_vec(),
        }
    }
    #[test]
    fn accepts_only_unique_known_interfaces() {
        let at = || route(&[0x85, 11]);
        assert_eq!(select(vec![at()], true, 0).unwrap(), (3, 0x85, 11));
        assert!(select(vec![at(), at()], true, 0).is_err());
        assert!(select(vec![route(&[0x84, 11])], true, 0).is_err());
        assert!(select(vec![at()], false, 0x100).is_err());
        assert!(select(vec![route(&[1, 2, 0x81])], false, 0x200).is_err());
        assert!(select(vec![route(&[1, 0x81])], false, 0x200).is_ok());
    }
}
