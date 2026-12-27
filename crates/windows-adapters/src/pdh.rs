//! Thin wrapper over PDH, the API behind Windows performance counters.

use windows::Win32::System::Performance::{
    PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER,
    PDH_HQUERY, PDH_MORE_DATA, PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData,
    PdhGetFormattedCounterArrayW, PdhOpenQueryW,
};
use windows::core::PCWSTR;

/// An open query. Closing it, on drop, also frees its counters.
pub struct Query {
    handle: PDH_HQUERY,
    /// Reused between reads: some counters have a few hundred instances.
    buffer: Vec<u64>,
}

impl Query {
    pub fn open() -> Option<Self> {
        let mut handle = PDH_HQUERY::default();
        // SAFETY: `handle` is a valid out-parameter.
        check(unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut handle) })?;
        Some(Self {
            handle,
            buffer: Vec::new(),
        })
    }

    pub fn add(&self, path: PCWSTR) -> Option<PDH_HCOUNTER> {
        let mut counter = PDH_HCOUNTER::default();
        // SAFETY: the query is open, `path` is NUL-terminated and `counter` is a valid out-parameter.
        check(unsafe { PdhAddEnglishCounterW(self.handle, path, 0, &mut counter) })?;
        Some(counter)
    }

    /// Takes a new sample of every counter in the query.
    pub fn collect(&self) -> Option<()> {
        // SAFETY: the query stays open for the lifetime of `self`.
        check(unsafe { PdhCollectQueryData(self.handle) })
    }

    /// Every instance of a wildcard counter with its value, from the last collection.
    pub fn read(&mut self, counter: PDH_HCOUNTER) -> Option<Vec<(String, f64)>> {
        let (mut size, mut count) = (0u32, 0u32);
        // SAFETY: asking for the needed size only; no buffer is written.
        let status = unsafe { PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, None) };
        match status {
            PDH_MORE_DATA => {}
            0 => return Some(Vec::new()),
            _ => return None,
        }

        // Names are stored after the items, so the buffer is sized in bytes;
        // u64 words keep it aligned for the f64 and pointer fields.
        self.buffer.resize((size as usize).div_ceil(8), 0);
        let items = self.buffer.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        // SAFETY: `buffer` holds at least `size` bytes, as PDH asked for.
        check(unsafe { PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, Some(items)) })?;

        // SAFETY: PDH wrote `count` items, whose names point inside `buffer`.
        let items = unsafe { std::slice::from_raw_parts(items, count as usize) };
        let readings = items
            .iter()
            .filter(|item| matches!(item.FmtValue.CStatus, PDH_CSTATUS_VALID_DATA | PDH_CSTATUS_NEW_DATA))
            // SAFETY: valid items carry a double and a NUL-terminated name.
            .filter_map(|item| unsafe { Some((item.szName.to_string().ok()?, item.FmtValue.Anonymous.doubleValue)) })
            .collect();
        Some(readings)
    }
}

impl Drop for Query {
    fn drop(&mut self) {
        // SAFETY: closing the query also frees its counters; nothing uses them afterwards.
        unsafe { PdhCloseQuery(self.handle) };
    }
}

fn check(status: u32) -> Option<()> {
    (status == 0).then_some(())
}
