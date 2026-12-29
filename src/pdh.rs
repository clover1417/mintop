use windows::Win32::System::Performance::{
    PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT, PDH_FMT_COUNTERVALUE_ITEM_W,
    PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA, PdhAddEnglishCounterW, PdhCloseQuery,
    PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW, PdhRemoveCounter,
};
use windows::core::PCWSTR;

// pdh.h modifiers missing from the generated bindings. Preserve byte counters
// above 100 and leave presentation scaling to the UI.
const PDH_FMT_NOSCALE: u32 = 0x1000;
const PDH_FMT_NOCAP100: u32 = 0x8000;
const FORMAT: PDH_FMT = PDH_FMT(PDH_FMT_DOUBLE.0 | PDH_FMT_NOSCALE | PDH_FMT_NOCAP100);

pub struct Query(PDH_HQUERY);

impl Query {
    pub fn new() -> Option<Self> {
        let mut query = PDH_HQUERY::default();
        let status = unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) };
        (status == 0 && !query.is_invalid()).then(|| Self(query))
    }

    pub fn add(&self, path: &str) -> Option<PDH_HCOUNTER> {
        let mut counter = PDH_HCOUNTER::default();
        let name: Vec<_> = path.encode_utf16().chain([0]).collect();
        let status =
            unsafe { PdhAddEnglishCounterW(self.0, PCWSTR(name.as_ptr()), 0, &mut counter) };
        (status == 0 && !counter.is_invalid()).then_some(counter)
    }

    pub fn collect(&self) -> bool {
        unsafe { PdhCollectQueryData(self.0) == 0 }
    }

    pub fn replace(&self, counter: &mut Option<PDH_HCOUNTER>, path: &str) {
        if let Some(old) = counter.take() {
            unsafe { PdhRemoveCounter(old) };
        }
        *counter = self.add(path);
    }

    pub fn try_values(&self, counter: PDH_HCOUNTER) -> Option<Vec<(String, f64)>> {
        // Windows packs the aligned array and its UTF-16 instance names into one buffer.
        type Item = PDH_FMT_COUNTERVALUE_ITEM_W;
        let (mut bytes, mut count) = (0, 0);
        let status =
            unsafe { PdhGetFormattedCounterArrayW(counter, FORMAT, &mut bytes, &mut count, None) };
        if status == 0 && count == 0 {
            return Some(Vec::new());
        }
        if status != PDH_MORE_DATA || bytes == 0 {
            return None;
        }
        let mut buffer = vec![Item::default(); (bytes as usize).div_ceil(size_of::<Item>())];
        let status = unsafe {
            PdhGetFormattedCounterArrayW(
                counter,
                FORMAT,
                &mut bytes,
                &mut count,
                Some(buffer.as_mut_ptr()),
            )
        };
        if status != 0 || count as usize > buffer.len() {
            return None;
        }
        let values: Vec<_> = buffer[..count as usize]
            .iter()
            .filter_map(|item| {
                if item.szName.is_null()
                    || !matches!(
                        item.FmtValue.CStatus,
                        PDH_CSTATUS_VALID_DATA | PDH_CSTATUS_NEW_DATA
                    )
                {
                    return None;
                }
                // PDH_FMT_DOUBLE selects this union member. Copy the name before releasing buffer.
                let value = unsafe { item.FmtValue.Anonymous.doubleValue };
                let name = unsafe { item.szName.to_string() }.ok()?;
                value.is_finite().then_some((name, value))
            })
            .collect();
        // A rate counter's first sample may contain only invalid entries.
        (count == 0 || !values.is_empty()).then_some(values)
    }
}

impl Drop for Query {
    fn drop(&mut self) {
        // Closing the query also releases all counters it owns.
        unsafe {
            PdhCloseQuery(self.0);
        }
    }
}
