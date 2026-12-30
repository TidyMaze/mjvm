//! What compiled code calls in the VM. A non-zero result means: exit at this instruction.

use crate::class::icfind;
use crate::interp::slowop;
use crate::op::Op;
use crate::vm::*;
use std::ptr::null_mut;

/// Runs one instruction.
pub extern "C" fn run_slow(r: *mut Val, pc: *mut Ins) -> i32 {
    unsafe {
        let allocates = matches!(crate::translate::op_of(&*pc), Op::NEW | Op::NEWARR | Op::CONCAT | Op::MKLAM | Op::MULTI);
        if allocates && vm.gcbytes > vm.gclimit { return 1; } // the interpreter will collect
        set_frame_pc(r, pc);
        vm.r = r;
        // The interpreter runs the instruction again, and throws the exception itself.
        if slowop(r, pc) != 0 { vm.exc = null_mut(); return 1; }
        0
    }
}
/// Finds the target of an interface call, in `vm.ret`.
pub extern "C" fn cache_miss(r: *mut Val, pc: *mut Ins) -> i32 {
    unsafe {
        let receiver = (*r.add(*(pc.add(1) as *const u16) as usize)).a;
        let m = icfind((*pc).ptr(), (*receiver).cls);
        vm.ret.p = m.cast();
        m.is_null() as i32
    }
}
/// Runs the native method whose frame is `r`. Its result is in `vm.ret`.
pub extern "C" fn call_native(r: *mut Val) -> i32 {
    unsafe {
        let Some(native) = (*frame_method(r)).func else { unreachable!() };
        vm.r = frame_prev(r);
        vm.ret = native(r);
        (!vm.exc.is_null() || vm.resched != 0) as i32
    }
}
