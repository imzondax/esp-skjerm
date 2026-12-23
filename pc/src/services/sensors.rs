//! Graphics card load and temperature from Windows, and the processor temperature from HWiNFO.

use std::{collections::HashMap, ffi::c_void, time::SystemTime};

use windows::{
    Wdk::Graphics::Direct3D::{
        D3DKMT_ADAPTER_PERFDATA, D3DKMT_CLOSEADAPTER, D3DKMT_OPENADAPTERFROMLUID, D3DKMT_QUERYADAPTERINFO, D3DKMTCloseAdapter,
        D3DKMTOpenAdapterFromLuid, D3DKMTQueryAdapterInfo, KMTQAITYPE_ADAPTERPERFDATA,
    },
    Win32::{
        Foundation::{CloseHandle, LUID},
        Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1},
        System::{
            Memory::{FILE_MAP_READ, MEMORY_BASIC_INFORMATION, MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, VirtualQuery},
            Performance::{
                PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PdhAddEnglishCounterW, PdhCollectQueryData,
                PdhGetFormattedCounterArrayW, PdhOpenQueryW,
            },
        },
    },
    core::{HSTRING, w},
};

pub struct Gpu {
    /// Most memory of their own first, so the one built into the processor is last.
    cards: Vec<LUID>,
    query: PDH_HQUERY,
    engines: PDH_HCOUNTER,
}

// The handles are only used by the thread of the service.
unsafe impl Send for Gpu {}

impl Gpu {
    pub fn new() -> Self {
        let mut gpu = Self { cards: vec![], query: PDH_HQUERY::default(), engines: PDH_HCOUNTER::default() };
        unsafe {
            PdhOpenQueryW(None, 0, &mut gpu.query);
            PdhAddEnglishCounterW(gpu.query, w!("\\GPU Engine(*)\\Utilization Percentage"), 0, &mut gpu.engines);
        }
        gpu
    }

    /// Percent and degrees Celsius.
    pub fn read(&mut self) -> (Option<f64>, Option<f64>) {
        let parts = self.engines();
        // A virtual screen (Parsec) looks like a copy of the real card, but no program uses its engines.
        let found = self.cards.iter().find_map(|card| {
            let id = format!("luid_0x{:08X}_0x{:08X}_", card.HighPart, card.LowPart);
            Some((busiest(&parts, &id)?, *card))
        });
        let Some((load, card)) = found else {
            self.cards = cards(); // the first time, and when a new driver has given the card a new id
            return (None, None);
        };
        (Some(load), temperature(card))
    }

    fn engines(&self) -> Vec<(String, f64)> {
        let (mut bytes, mut count) = (0, 0);
        unsafe {
            PdhCollectQueryData(self.query);
            PdhGetFormattedCounterArrayW(self.engines, PDH_FMT_DOUBLE, &mut bytes, &mut count, None);
            let mut items = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); (bytes as usize).div_ceil(size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>())];
            // Fails the first time: a load needs two measurements.
            if bytes == 0 || PdhGetFormattedCounterArrayW(self.engines, PDH_FMT_DOUBLE, &mut bytes, &mut count, Some(items.as_mut_ptr())) != 0 {
                return vec![];
            }
            items[..count as usize].iter().map(|i| (i.szName.to_string().unwrap_or_default().to_ascii_lowercase(), i.FmtValue.Anonymous.doubleValue)).collect()
        }
    }
}

/// Every program has its own number for each engine (3D, video, copy ...). Like the Task Manager: the load of the busiest engine.
fn busiest(parts: &[(String, f64)], card: &str) -> Option<f64> {
    let mut engines: HashMap<String, f64> = HashMap::new();
    for (name, percent) in parts {
        if let Some((_, engine)) = name.split_once(&card.to_ascii_lowercase()) {
            *engines.entry(engine.into()).or_default() += percent;
        }
    }
    engines.into_values().reduce(f64::max).map(|percent| percent.clamp(0.0, 100.0))
}

fn cards() -> Vec<LUID> {
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else { return vec![] };
        let mut cards: Vec<_> = (0..).map_while(|n| factory.EnumAdapters1(n).ok()).filter_map(|a| a.GetDesc1().ok()).collect();
        cards.sort_by_key(|d| std::cmp::Reverse(d.DedicatedVideoMemory));
        cards.iter().map(|d| d.AdapterLuid).collect()
    }
}

fn temperature(card: LUID) -> Option<f64> {
    unsafe {
        let mut open = D3DKMT_OPENADAPTERFROMLUID { AdapterLuid: card, ..Default::default() };
        D3DKMTOpenAdapterFromLuid(&mut open).ok().ok()?;
        let mut data = D3DKMT_ADAPTER_PERFDATA::default();
        let result = D3DKMTQueryAdapterInfo(&mut D3DKMT_QUERYADAPTERINFO {
            hAdapter: open.hAdapter,
            Type: KMTQAITYPE_ADAPTERPERFDATA,
            pPrivateDriverData: (&raw mut data).cast::<c_void>(),
            PrivateDriverDataSize: size_of_val(&data) as u32,
        });
        _ = D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: open.hAdapter });
        (result.is_ok() && data.Temperature > 0).then(|| f64::from(data.Temperature) / 10.0)
    }
}

/// Windows only tells programs that run as administrator how hot the processor is. HWiNFO does, and shares it when
/// "Shared Memory Support" is on in its settings.
pub fn cpu_temperature() -> Option<f64> {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs() as i64;
    hottest_core(&shared_memory("Global\\HWiNFO_SENS_SM2")?, now)
}

pub fn shared_memory(name: &str) -> Option<Vec<u8>> {
    unsafe {
        let file = OpenFileMappingW(FILE_MAP_READ.0, false, &HSTRING::from(name)).ok()?;
        let view = MapViewOfFile(file, FILE_MAP_READ, 0, 0, 0);
        _ = CloseHandle(file);
        if view.Value.is_null() {
            return None;
        }
        let mut info = MEMORY_BASIC_INFORMATION::default();
        VirtualQuery(Some(view.Value), &mut info, size_of_val(&info));
        let copy = std::slice::from_raw_parts(view.Value.cast::<u8>(), info.RegionSize).to_vec();
        _ = UnmapViewOfFile(view);
        Some(copy)
    }
}

/// The layout is in HWiNFO's hwisenssm2.h. `now` is in Unix seconds.
fn hottest_core(memory: &[u8], now: i64) -> Option<f64> {
    let number = |at: usize| Some(u32::from_le_bytes(memory.get(at..at + 4)?.try_into().ok()?) as usize);
    let polled = i64::from_le_bytes(memory.get(12..20)?.try_into().ok()?);
    // "DEAD" when it is turned off. The free version stops sharing after 12 hours.
    if !matches!(&memory[..4], b"HWiS" | b"SiWH") || now - polled > 60 {
        return None;
    }
    let (start, size, count) = (number(32)?, number(36)?, number(40)?);
    let temperatures = || {
        (0..count).map_while(|n| memory.get(start + n * size..start + (n + 1) * size)).filter_map(|r| {
            let text = |at: usize, len: usize| r.get(at..at + len).map(|t| String::from_utf8_lossy(t.split(|b| *b == 0).next().unwrap_or_default()).into_owned());
            let celsius = r.first() == Some(&1) && text(268, 16)?.ends_with('C');
            celsius.then_some((text(12, 128)?, f64::from_le_bytes(r.get(284..292)?.try_into().ok()?)))
        })
    };
    // AMD, then Intel.
    ["CPU (Tctl/Tdie)", "CPU (Tctl)", "CPU Package"].iter().find_map(|name| temperatures().find(|(label, _)| label == name)).map(|(_, value)| value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_busiest_engine_of_the_right_card_counts() {
        let part = |pid: u32, card: &str, engine: &str, percent| (format!("pid_{pid}_luid_0x00000000_0x{card}_phys_0_{engine}"), percent);
        let parts = [
            part(1, "0001d444", "eng_0_engtype_3D", 30.0),
            part(2, "0001d444", "eng_0_engtype_3D", 25.0),
            part(1, "0001d444", "eng_4_engtype_Copy", 40.0),
            part(1, "0001fa45", "eng_0_engtype_3D", 90.0),
        ];
        assert_eq!(busiest(&parts, "luid_0x00000000_0x0001D444_"), Some(55.0));
        assert_eq!(busiest(&parts, "luid_0x00000000_0x00000001_"), None);
    }

    #[test]
    fn only_a_fresh_processor_temperature_is_used() {
        let reading = |kind: u8, label: &str, unit: &[u8], value: f64| {
            let mut r = vec![0; 460];
            r[0] = kind;
            r[12..12 + label.len()].copy_from_slice(label.as_bytes());
            r[268..268 + unit.len()].copy_from_slice(unit);
            r[284..292].copy_from_slice(&value.to_le_bytes());
            r
        };
        let memory = |readings: &[Vec<u8>]| {
            let mut m = vec![0; 48];
            m[..4].copy_from_slice(b"HWiS");
            m[12..20].copy_from_slice(&1000i64.to_le_bytes());
            for (at, n) in [(32, 48), (36, 460), (40, readings.len() as u32)] {
                m[at..at + 4].copy_from_slice(&n.to_le_bytes());
            }
            m.extend(readings.concat());
            m
        };
        let degrees = b"\xB0C"; // ANSI, not UTF-8
        let all = memory(&[
            reading(1, "GPU Temperature", degrees, 70.0),
            reading(7, "CPU (Tctl/Tdie)", b"%", 9.0),
            reading(1, "CPU Package", degrees, 50.0),
            reading(1, "CPU (Tctl/Tdie)", degrees, 61.5),
        ]);
        assert_eq!(hottest_core(&all, 1002), Some(61.5));
        assert_eq!(hottest_core(&all, 2000), None); // HWiNFO has stopped
        assert_eq!(hottest_core(&all[..all.len() - 1], 1002), Some(50.0)); // cut short
        assert_eq!(hottest_core(&memory(&[reading(1, "CPU Package", b"\xB0F", 122.0)]), 1002), None);
        assert_eq!(hottest_core(b"DEAD", 1002), None);
        assert_eq!(hottest_core(&[b"DEAD", &all[4..]].concat(), 1002), None);
    }

    /// cargo test sensors -- --ignored --nocapture   (shows what this PC answers)
    #[test]
    #[ignore]
    fn this_pc() {
        let mut gpu = Gpu::new();
        for _ in 0..3 {
            println!("GPU {:?}, CPU {:?}", gpu.read(), cpu_temperature());
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    }
}
