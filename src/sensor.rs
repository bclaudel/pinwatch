use crate::model::{Channel, DeviceInfo, I2cAdapter};
use anyhow::{Result, bail, ensure};
use i2cdev::{core::I2CDevice, linux::LinuxI2CDevice};
use std::path::Path;

pub fn decode(payload: &[u8]) -> Result<[Channel; 6]> {
    ensure!(
        payload.len() == 24,
        "expected exactly 24 sensor bytes, got {}",
        payload.len()
    );
    let channels = std::array::from_fn(|i| {
        let p = &payload[i * 4..i * 4 + 4];
        let voltage_v = f64::from(u16::from_be_bytes([p[0], p[1]])) / 1000.0;
        let current_a = f64::from(u16::from_be_bytes([p[2], p[3]])) / 1000.0;
        Channel {
            channel_id: i as u8 + 1,
            voltage_v,
            current_a,
            power_w: voltage_v * current_a,
        }
    });
    // A zero current can be real; a zero supply voltage is not usable for protection.
    ensure!(
        channels.iter().all(|c| c.voltage_v > 0.0),
        "zero supply voltage; sample invalid"
    );
    Ok(channels)
}
/// Reads the sensor on a PCI-local adapter. The adapter's sysfs name is checked again
/// after opening, so a bus number reassigned since selection is never read.
pub fn read(pci_dir: &Path, adapter: &I2cAdapter) -> Result<[Channel; 6]> {
    ensure!(
        adapter.pci_local,
        "i2c-{} is not under this GPU",
        adapter.bus
    );
    let mut device = LinuxI2CDevice::new(format!("/dev/i2c-{}", adapter.bus), 0x2b)?;
    ensure!(
        name(pci_dir, adapter.bus).is_ok_and(|n| n == adapter.name),
        "i2c-{} is no longer {:?} under this GPU; not read",
        adapter.bus,
        adapter.name
    );
    // A fixed-length I2C block read, NOT SMBus block-data (device-supplied count).
    decode(&device.smbus_read_i2c_block_data(0x80, 24)?)
}
pub fn model(device: u32, subsystem: u32) -> Option<&'static str> {
    if device != 0x2b8510de {
        return None;
    }
    match subsystem {
        0x89e31043 => Some("ROG-ASTRAL-RTX5090-O32G"),
        0x8a2e1043 => Some("ROG-ASTRAL-RTX5090-O32G-WHITE"),
        0x8a5a1043 => Some("ROG- STRIX-RTX5090-032G-BTF"),
        _ => None,
    }
}
pub const PCI_ROOT: &str = "/sys/bus/pci/devices";
pub const I2C_ROOT: &str = "/sys/bus/i2c/devices";

fn buses(dir: &Path) -> Result<Vec<u32>> {
    let mut buses = vec![];
    for entry in std::fs::read_dir(dir)? {
        let name = entry?.file_name();
        if let Some(number) = name.to_str().and_then(|n| n.strip_prefix("i2c-"))
            && let Ok(number) = number.parse()
        {
            buses.push(number);
        }
    }
    buses.sort_unstable();
    buses.dedup();
    Ok(buses)
}
fn name(dir: &Path, bus: u32) -> Result<String> {
    let name = std::fs::read_to_string(dir.join(format!("i2c-{bus}/name")))?;
    Ok(name.trim_end().into())
}
/// Lists every host adapter from sysfs, marking those directly under `pci_dir`.
/// Only sysfs files are read; no adapter is opened.
pub fn adapters(i2c_root: &Path, pci_dir: &Path) -> Result<Vec<I2cAdapter>> {
    let local = buses(pci_dir)?;
    // Other adapters are informational; failing to list them never blocks the sensor.
    let mut all = buses(i2c_root).unwrap_or_default();
    all.extend(&local);
    all.sort_unstable();
    all.dedup();
    all.into_iter()
        .map(|bus| {
            let pci_local = local.contains(&bus);
            Ok(I2cAdapter {
                bus,
                name: if pci_local {
                    name(pci_dir, bus)?
                } else {
                    name(i2c_root, bus).unwrap_or_default()
                },
                pci_local,
            })
        })
        .collect()
}
/// Selects among PCI-local adapters only: by exact sysfs name, or automatically when
/// the GPU has exactly one. Anything else is an error, never a guess.
pub fn select_adapter<'a>(
    adapters: &'a [I2cAdapter],
    name: Option<&str>,
) -> Result<&'a I2cAdapter> {
    let found: Vec<_> = adapters
        .iter()
        .filter(|a| a.pci_local && name.is_none_or(|n| a.name == n))
        .collect();
    match (found.as_slice(), name) {
        ([adapter], _) => Ok(adapter),
        ([], None) => {
            bail!("no I2C adapter under this GPU's PCI device; is the NVIDIA driver loaded?")
        }
        ([], Some(n)) => {
            bail!("no I2C adapter named {n:?} under this GPU's PCI device; see `pinwatch devices`")
        }
        (_, None) => bail!(
            "several I2C adapters under this GPU; set its [adapters] entry to one of their names (see `pinwatch devices`)"
        ),
        (_, Some(n)) => {
            bail!("several I2C adapters under this GPU are named {n:?}; refusing to choose")
        }
    }
}
/// Updates the adapter fields of `device` from a fresh adapter listing.
pub fn assign(device: &mut DeviceInfo, adapters: Result<Vec<I2cAdapter>>) {
    let (adapters, selection) = match adapters {
        Ok(all) => {
            let selection =
                select_adapter(&all, device.configured_adapter.as_deref()).map(|a| a.bus);
            (all, selection)
        }
        Err(e) => (vec![], Err(e)),
    };
    device.i2c_adapters = adapters
        .iter()
        .filter(|a| a.pci_local)
        .map(|a| a.bus)
        .collect();
    device.host_i2c_adapters = adapters;
    (device.selected_adapter, device.sensor_error) = match selection {
        _ if !device.sensor_supported => (
            None,
            Some("unsupported PCI device/subsystem; no sensor access".into()),
        ),
        Ok(bus) => (Some(bus), None),
        Err(e) => (None, Some(e.to_string())),
    };
}
