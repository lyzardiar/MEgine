use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
struct Meter;
thread_local! { static TRACK: Cell<Option<isize>> = const { Cell::new(None) }; }
fn bump(delta:isize) { let _=TRACK.try_with(|c| { if let Some(v)=c.get() { c.set(Some(v+delta)); } }); }
// SAFETY: all allocation operations delegate to System with the original layout.
unsafe impl GlobalAlloc for Meter {
    unsafe fn alloc(&self, l:Layout)->*mut u8 { let p=unsafe { System.alloc(l) }; if !p.is_null() { bump(l.size() as isize); } p }
    unsafe fn dealloc(&self, p:*mut u8,l:Layout) { bump(-(l.size() as isize)); unsafe { System.dealloc(p,l) }; }
}
#[global_allocator] static ALLOC:Meter=Meter;
pub fn start() { TRACK.with(|c|c.set(Some(0))); }
pub fn stop()->isize { TRACK.with(|c| c.replace(None).unwrap()) }
