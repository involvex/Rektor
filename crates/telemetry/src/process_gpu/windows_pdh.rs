//! Windows PDH `\GPU Engine(*)\Utilization Percentage` sampler.

#![allow(unsafe_code)]

use std::mem::size_of;

use windows::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA, PdhAddEnglishCounterW, PdhCloseQuery,
    PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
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
        // SAFETY: out-param query is a local; null path means no log file.
        let opened = unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) };
        if opened != PDH_SUCCESS {
            return None;
        }

        let mut counter = PDH_HCOUNTER::default();
        // SAFETY: query is a valid open handle from PdhOpenQueryW above.
        let added = unsafe { PdhAddEnglishCounterW(query, w!("\\GPU Engine(*)\\Utilization Percentage"), 0, &mut counter) };
        if added != PDH_SUCCESS {
            // SAFETY: query is still open and owned by this function.
            unsafe {
                PdhCloseQuery(query);
            }
            return None;
        }

        // Baseline collection so the next sample has a delta.
        // SAFETY: query owns the counter added above.
        unsafe {
            PdhCollectQueryData(query);
        }

        Some(Self { query, counter, buffer: Vec::new() })
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        // SAFETY: query was opened in new() and not closed elsewhere.
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}

/// Parse a PDH GPU Engine instance.
///
/// Instance names look like `pid_4242_luid_0x0_0x1_phys_0_eng_0_engtype_3D`.
/// Returns `(pid, luid, engtype)` where `luid` is the raw token between
/// `_luid_` and `_phys_` and `engtype` is everything after `_engtype_`.
pub fn parse_engine_instance(instance: &str) -> Option<(u32, String, String)> {
    let rest = instance.strip_prefix("pid_")?;
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    let pid: u32 = digits.parse().ok()?;
    let after_pid = rest.get(digits.len()..)?;
    let after_luid = after_pid.strip_prefix("_luid_")?;
    let phys = after_luid.find("_phys_")?;
    let luid = after_luid[..phys].to_string();
    if luid.is_empty() {
        return None;
    }
    let engtype_at = instance.rfind("_engtype_")?;
    let engtype = instance[engtype_at + "_engtype_".len()..].to_string();
    if engtype.is_empty() {
        return None;
    }
    Some((pid, luid, engtype))
}

/// One formatted PDH engine instance.
#[derive(Clone, Debug, PartialEq)]
pub struct EngineSample {
    pub pid: u32,
    pub luid: String,
    pub engtype: String,
    pub value: f32,
}

impl Probe {
    /// Per-instance GPU engine utilization. `None` when the query fails.
    pub fn sample_engines(&mut self) -> Option<Vec<EngineSample>> {
        let items = self.collect_items()?;
        let mut out = Vec::new();
        for (name, value) in items {
            let Some((pid, luid, engtype)) = parse_engine_instance(&name) else {
                continue;
            };
            if !value.is_finite() || value <= 0.0 {
                continue;
            }
            out.push(EngineSample { pid, luid, engtype, value });
        }
        Some(out)
    }

    fn collect_items(&mut self) -> Option<Vec<(String, f32)>> {
        // SAFETY: self.query is a live PDH query owned by Probe.
        if unsafe { PdhCollectQueryData(self.query) } != PDH_SUCCESS {
            return None;
        }

        let mut buffer_size = 0u32;
        let mut item_count = 0u32;
        // SAFETY: null buffer is the documented size-query pattern for PDH arrays.
        let status = unsafe { PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut buffer_size, &mut item_count, None) };
        if status != PDH_MORE_DATA && status != PDH_SUCCESS {
            return None;
        }
        if buffer_size == 0 {
            return Some(Vec::new());
        }

        self.buffer.resize(buffer_size as usize, 0);
        // SAFETY: buffer is sized to buffer_size from the previous PDH call.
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

        let mut items = Vec::with_capacity(item_count as usize);
        let item_size = size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        for i in 0..item_count as usize {
            // SAFETY: buffer holds item_count formatted items written by PDH.
            let item = unsafe { &*(self.buffer.as_ptr().add(i * item_size) as *const PDH_FMT_COUNTERVALUE_ITEM_W) };
            // SAFETY: szName points into PDH-owned strings valid for this call.
            let name = unsafe { item.szName.to_string().unwrap_or_default() };
            // SAFETY: FmtValue was filled for PDH_FMT_DOUBLE.
            let value = unsafe { item.FmtValue.Anonymous.doubleValue } as f32;
            items.push((name, value));
        }
        Some(items)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn parse_engine_instance_reads_luid_and_engtype() {
        assert_eq!(
            parse_engine_instance("pid_4242_luid_0x0_0x1234_phys_0_eng_0_engtype_3D"),
            Some((4242, "0x0_0x1234".into(), "3D".into()))
        );
        assert_eq!(
            parse_engine_instance("pid_1_luid_0x0_0x1_phys_0_eng_2_engtype_VideoDecode"),
            Some((1, "0x0_0x1".into(), "VideoDecode".into()))
        );
        assert_eq!(parse_engine_instance("pid_1_luid_0x0_0x1_phys_0_eng_0_engtype_"), None);
        assert_eq!(parse_engine_instance("not_an_engine"), None);
        assert_eq!(parse_engine_instance("pid_abc_luid_0x0_phys_0_engtype_3D"), None);
    }
}
