//! The NVS library is the only user of the firmware's heap, and running out of
//! it would stop the machine from booting. Alone in this file because the
//! allocator below counts everything the process allocates.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use esp_nvs::{Key, Nvs, Set, mem_flash::MemFlash};
use smart_atm_core::nvs_store::HEAP_SIZE;

static USED: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

struct Counter;

unsafe impl GlobalAlloc for Counter {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let used = USED.fetch_add(layout.size(), Relaxed) + layout.size();
        PEAK.fetch_max(used, Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        USED.fetch_sub(layout.size(), Relaxed);
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counter = Counter;

const PAGES: usize = 5;
const FLASH_SIZE: usize = PAGES * 4096;

fn set<T>(nvs: &mut Nvs<MemFlash>, namespace: &str, key: String, value: T) -> bool
where
    Nvs<MemFlash>: Set<T>,
{
    nvs.set(&Key::from_str(namespace), &Key::from_str(&key), value).is_ok()
}

/// The most heap used while loading a partition filled by `add` (called until it
/// returns false) and then saving a balance many times.
fn peak_heap(mut add: impl FnMut(&mut Nvs<MemFlash>, i32) -> bool) -> usize {
    let mut nvs = Nvs::new(0, FLASH_SIZE, MemFlash::new(PAGES)).unwrap();
    let _ = (0..1000).find(|&i| !add(&mut nvs, i));
    let flash = nvs.into_inner();

    let before = USED.load(Relaxed);
    PEAK.store(before, Relaxed);
    let mut nvs = Nvs::new(0, FLASH_SIZE, flash).unwrap();
    for cents in 0..1000 {
        set(&mut nvs, "bank", "AED".into(), cents); // fails if it's full
    }
    PEAK.load(Relaxed) - before
}

/// Pointers are twice as big here as on the ESP32, so this errs on the safe side.
#[test]
fn heap_is_big_enough_for_any_partition() {
    let peaks = [
        ("empty", peak_heap(|_, _| false)),
        ("numbers", peak_heap(|nvs, i| set(nvs, "a", format!("k{i}"), i))),
        ("namespaces", peak_heap(|nvs, i| i < 250 && set(nvs, &format!("n{i}"), "k".into(), i))),
        ("small blobs", peak_heap(|nvs, i| set(nvs, "a", format!("k{i}"), &[0u8][..]))),
        ("large blobs", peak_heap(|nvs, i| set(nvs, "a", format!("k{i}"), &[0u8; 3900][..]))),
    ];
    for (contents, peak) in peaks {
        println!("{contents}: {peak} bytes");
        assert!(peak > 0 && peak < HEAP_SIZE, "{contents}: {peak} bytes");
    }
}
