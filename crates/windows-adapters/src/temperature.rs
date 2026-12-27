//! Temperatures any user can read, without admin rights or vendor libraries.
//!
//! - GPU: the graphics kernel, fed by the WDDM driver of any vendor.
//! - CPU: the firmware's ACPI thermal zones. They measure an area of the board
//!   and not the CPU die, whose own sensor needs a kernel driver to be read.
//!
//! Drivers and firmware may leave either one out; the reading is then `None`.

use std::time::{Duration, Instant};

use topbar_core::metrics::{Temperature, ThermalZones};
use windows::Wdk::Graphics::Direct3D::{
    D3DKMT_ADAPTER_PERFDATA, D3DKMT_CLOSEADAPTER, D3DKMT_OPENADAPTERFROMLUID, D3DKMT_QUERYADAPTERINFO,
    D3DKMTCloseAdapter, D3DKMTOpenAdapterFromLuid, D3DKMTQueryAdapterInfo, KMTQAITYPE_ADAPTERPERFDATA,
};
use windows::Win32::Foundation::LUID;
use windows::Win32::System::Performance::PDH_HCOUNTER;
use windows::core::{PCWSTR, w};

use crate::pdh::Query;

/// In tenths of a kelvin.
const ZONE_COUNTER: PCWSTR = w!(r"\Thermal Zone Information(*)\High Precision Temperature");

/// Every other 1 s tick; the slack absorbs timer jitter.
const REFRESH: Duration = Duration::from_millis(1900);

pub struct CpuThermometer {
    query: Query,
    counter: PDH_HCOUNTER,
    zones: ThermalZones,
    last: Option<(Instant, Option<Temperature>)>,
}

impl CpuThermometer {
    /// `None` when the firmware declares no thermal zones, so they are never polled.
    pub fn open() -> Option<Self> {
        let query = Query::open()?;
        let counter = query.add(ZONE_COUNTER)?;
        let mut thermometer = Self {
            query,
            counter,
            zones: ThermalZones::default(),
            last: None,
        };
        thermometer.query.collect()?;
        let has_zones = !thermometer.query.read(counter)?.is_empty();
        has_zones.then_some(thermometer)
    }

    pub fn sample(&mut self) -> Option<Temperature> {
        if let Some((taken, temperature)) = self.last
            && taken.elapsed() < REFRESH
        {
            return temperature;
        }
        let temperature = self.read();
        self.last = Some((Instant::now(), temperature));
        temperature
    }

    fn read(&mut self) -> Option<Temperature> {
        self.query.collect()?;
        let readings = self.query.read(self.counter)?;
        self.zones.hottest(
            readings
                .iter()
                .map(|(zone, decikelvin)| (zone.as_str(), from_decikelvin(*decikelvin))),
        )
    }
}

/// The graphics kernel's handle to one adapter.
pub struct GpuThermometer {
    adapter: u32,
}

impl GpuThermometer {
    pub fn open(luid: LUID) -> Option<Self> {
        let mut request = D3DKMT_OPENADAPTERFROMLUID {
            AdapterLuid: luid,
            ..Default::default()
        };
        // SAFETY: `request` is valid for the call, which fills in the handle.
        unsafe { D3DKMTOpenAdapterFromLuid(&mut request) }.ok().ok()?;
        Some(Self {
            adapter: request.hAdapter,
        })
    }

    pub fn read(&self) -> Option<Temperature> {
        let mut data = D3DKMT_ADAPTER_PERFDATA::default();
        let mut request = D3DKMT_QUERYADAPTERINFO {
            hAdapter: self.adapter,
            Type: KMTQAITYPE_ADAPTERPERFDATA,
            pPrivateDriverData: (&raw mut data).cast(),
            PrivateDriverDataSize: size_of::<D3DKMT_ADAPTER_PERFDATA>() as u32,
        };
        // SAFETY: the handle is open, and `data` outlives the call and has the declared size.
        unsafe { D3DKMTQueryAdapterInfo(&mut request) }.ok().ok()?;
        // Drivers without a sensor leave the field at zero, which is not a valid `Temperature`.
        Temperature::from_celsius(data.Temperature as f32 / 10.0)
    }
}

impl Drop for GpuThermometer {
    fn drop(&mut self) {
        let request = D3DKMT_CLOSEADAPTER { hAdapter: self.adapter };
        // SAFETY: the handle came from `open` and is closed only once.
        let _ = unsafe { D3DKMTCloseAdapter(&request) };
    }
}

fn from_decikelvin(value: f64) -> Option<Temperature> {
    Temperature::from_celsius((value / 10.0 - 273.15) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zone_readings_convert_to_celsius() {
        let celsius = from_decikelvin(3282.0).map(Temperature::celsius);

        assert!(celsius.is_some_and(|value| (value - 55.05).abs() < 0.01));
    }

    #[test]
    fn empty_zone_readings_are_rejected() {
        assert_eq!(from_decikelvin(0.0), None);
    }
}
