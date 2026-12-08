//! Windows PDH `\GPU Engine(*)\Utilization Percentage` sampler.

#![allow(unsafe_code)]

use std::collections::HashMap;
use std::mem::size_of;

use windows::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhOpenQueryW,
};
use windows::core::{PCWSTR, w};

const PDH_SUCCESS: u32 = 0;

pub struct Probe {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
    buffer: Vec<u8>,
}

// SAFETY: query/counter are owned exclusively and only touched via &mut Self.
unsafe impl Send for Probe {}

impl Probe {
    pub fn new() -> Option<Self> {
        let mut query = PDH_HQUERY::default();
        let opened = unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) };
        if opened != PDH_SUCCESS {
            return None;
        }

        let mut counter = PDH_HCOUNTER::default();
        let added = unsafe {
            PdhAddEnglishCounterW(
                query,
                w!("\\GPU Engine(*)\\Utilization Percentage"),
                0,
                &mut counter,
            )
        };
        if added != PDH_SUCCESS {
            unsafe {
                PdhCloseQuery(query);
            }
            return None;
        }

        // Baseline collection so the next sample has a delta.
        unsafe {
            PdhCollectQueryData(query);
        }

        Some(Self {
            query,
            counter,
            buffer: Vec::new(),
        })
    }

    pub fn sample(&mut self) -> Option<HashMap<u32, f32>> {
        if unsafe { PdhCollectQueryData(self.query) } != PDH_SUCCESS {
            return None;
        }

        let mut buffer_size = 0u32;
        let mut item_count = 0u32;
        let status = unsafe {
            PdhGetFormattedCounterArrayW(
                self.counter,
                PDH_FMT_DOUBLE,
                &mut buffer_size,
                &mut item_count,
                None,
            )
        };
        if status != PDH_MORE_DATA && status != PDH_SUCCESS {
            return None;
        }
        if buffer_size == 0 {
            return Some(HashMap::new());
        }

        self.buffer.resize(buffer_size as usize, 0);
        let status = unsafe {
            PdhGetFormattedCounterArrayW(
                self.counter,
                PDH_FMT_DOUBLE,
                &mut buffer_size,
                &mut item_count,
                Some(self.buffer.as_mut_ptr().cast()),
            )
        };
        if status != PDH_SUCCESS {
            return None;
        }

        let mut by_pid: HashMap<u32, f32> = HashMap::new();
        let item_size = size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        for i in 0..item_count as usize {
            let item = unsafe {
                &*(self.buffer.as_ptr().add(i * item_size) as *const PDH_FMT_COUNTERVALUE_ITEM_W)
            };
            let name = unsafe { item.szName.to_string().unwrap_or_default() };
            let Some(pid) = parse_pid(&name) else {
                continue;
            };
            let value = unsafe { item.FmtValue.Anonymous.doubleValue } as f32;
            if !value.is_finite() || value <= 0.0 {
                continue;
            }
            let entry = by_pid.entry(pid).or_insert(0.0);
            // Task Manager style: busiest engine for the process, not the sum.
            *entry = entry.max(value);
        }
        Some(by_pid)
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}

fn parse_pid(instance: &str) -> Option<u32> {
    // `pid_4242_luid_0x..._engtype_3D`
    let rest = instance.strip_prefix("pid_")?;
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_pid_from_instance() {
        assert_eq!(
            parse_pid("pid_1234_luid_0x0_0x1_phys_0_eng_0_engtype_3D"),
            Some(1234)
        );
        assert_eq!(parse_pid("not_a_pid"), None);
    }
}
