//! The C++ must not allocate while audio runs. This counts `malloc` itself, which C++'s `new`
//! goes through (glibc only).
#![cfg(all(target_os = "linux", target_env = "gnu"))]

use prowave_amps::{unit_keys, Cabinet, NamModel, Unit};
use std::cell::Cell;
use std::ffi::c_void;
use std::path::PathBuf;

extern "C" {
    fn __libc_malloc(size: usize) -> *mut c_void;
    fn __libc_calloc(n: usize, size: usize) -> *mut c_void;
    fn __libc_realloc(p: *mut c_void, size: usize) -> *mut c_void;
}

thread_local!(static COUNT: Cell<usize> = const { Cell::new(0) });

fn count() {
    COUNT.with(|c| c.set(c.get() + 1));
}

#[no_mangle]
unsafe extern "C" fn malloc(size: usize) -> *mut c_void {
    count();
    // SAFETY: glibc's own allocator.
    unsafe { __libc_malloc(size) }
}

#[no_mangle]
unsafe extern "C" fn calloc(n: usize, size: usize) -> *mut c_void {
    count();
    // SAFETY: as above.
    unsafe { __libc_calloc(n, size) }
}

#[no_mangle]
unsafe extern "C" fn realloc(p: *mut c_void, size: usize) -> *mut c_void {
    count();
    // SAFETY: as above.
    unsafe { __libc_realloc(p, size) }
}

fn allocations(f: impl FnOnce()) -> usize {
    let before = COUNT.with(Cell::get);
    f();
    COUNT.with(Cell::get) - before
}

#[test]
fn nothing_allocates_while_playing() {
    assert!(allocations(|| drop(std::hint::black_box(vec![0u8; 64]))) > 0);
    let (mut l, mut r) = ([0.1f32; 128], [0.1f32; 128]);
    let mut bad = Vec::new();
    for key in unit_keys() {
        let mut unit = Unit::new(&key, 48_000).unwrap();
        let n = allocations(|| {
            for _ in 0..200 {
                unit.set(0, 0.3);
                unit.process(&mut l, &mut r);
            }
        });
        if n > 0 {
            bad.push(format!("{key}: {n}"));
        }
    }
    let mut cab = Cabinet::new(44_100).unwrap();
    let n = allocations(|| cab.process(0, &mut l, &mut r));
    assert_eq!(n, 0, "cabinet");
    for name in [
        "lstm.nam",
        "wavenet.nam",
        "wavenet_a1_standard.nam",
        "A2.nam",
    ] {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/models")
            .join(name);
        for rate in [44_100, 48_000] {
            let mut m = NamModel::load(&path, rate).unwrap();
            let n = allocations(|| {
                for _ in 0..200 {
                    m.process(&mut l);
                }
            });
            if n > 0 {
                bad.push(format!("{name} at {rate}: {n}"));
            }
        }
    }
    assert!(bad.is_empty(), "allocations while playing: {bad:#?}");
}
