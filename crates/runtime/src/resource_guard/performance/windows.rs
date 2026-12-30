//! Busiest physical GPU engine, summing all processes on each engine.
use ::windows::Win32::System::Performance::*;
use ::windows::core::{PCWSTR, w};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Query {
    handle: PDH_HQUERY,
    counter: PDH_HCOUNTER,
}

impl Query {
    pub(super) fn open() -> Option<Self> {
        let mut q = Self::default();
        let path = w!("\\GPU Engine(*)\\Utilization Percentage");
        // SAFETY: PDH writes to live handles owned by this worker until Drop.
        unsafe {
            if PdhOpenQueryW(PCWSTR::null(), 0, &mut q.handle) != 0
                || PdhAddEnglishCounterW(q.handle, path, 0, &mut q.counter) != 0
            {
                return None;
            }
        }
        Some(q)
    }

    pub(super) fn read(&self) -> Option<f32> {
        let mut bytes = 0;
        let mut count = 0;
        // SAFETY: the aligned buffer includes PDH's trailing UTF-16 names.
        // Only use them after a successful fill and before dropping the buffer.
        unsafe {
            if PdhCollectQueryData(self.handle) != 0
                || PdhGetFormattedCounterArrayW(
                    self.counter,
                    PDH_FMT_DOUBLE,
                    &mut bytes,
                    &mut count,
                    None,
                ) != PDH_MORE_DATA
            {
                return None;
            }
            let len = (bytes as usize).div_ceil(size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>());
            let mut items = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); len];
            if PdhGetFormattedCounterArrayW(
                self.counter,
                PDH_FMT_DOUBLE,
                &mut bytes,
                &mut count,
                Some(items.as_mut_ptr()),
            ) != 0
            {
                return None;
            }
            let mut engines = HashMap::<String, f32>::new();
            for item in items.iter().take(count as usize) {
                if item.FmtValue.CStatus > 1 || item.szName.is_null() {
                    continue;
                }
                let name = item.szName.to_string().ok()?;
                if let Some((_, engine)) = name.split_once("_luid_") {
                    *engines.entry(engine.to_owned()).or_default() +=
                        item.FmtValue.Anonymous.doubleValue as f32;
                }
            }
            engines.into_values().reduce(f32::max).map(|v| v.min(100.0))
        }
    }
}

impl Drop for Query {
    fn drop(&mut self) {
        if !self.handle.is_invalid() {
            unsafe {
                PdhCloseQuery(self.handle);
            }
        }
    }
}
