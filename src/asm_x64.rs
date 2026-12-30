//! x86-64 instruction encoder, writing to a fixed executable buffer.
//!
//! Opcodes are numbers as in the Intel manual, mandatory prefix included: `0xF2_0F58` is addsd.
//! Every write is bounds checked, so running out of space can never corrupt memory.

pub use crate::regalloc::Reg;
pub const RAX: Reg = 0;
pub const RCX: Reg = 1;
pub const RDX: Reg = 2;
pub const RBX: Reg = 3;
pub const RSP: Reg = 4;
pub const RBP: Reg = 5;
pub const RSI: Reg = 6;
pub const RDI: Reg = 7;
pub const R14: Reg = 14;
pub const R15: Reg = 15;

/// Operand size: 32 or 64 bits.
pub const D: bool = false;
pub const Q: bool = true;

// Read as `op reg, reg/mem` unless noted.
pub const ADD: u32 = 0x03;
pub const OR: u32 = 0x0B;
pub const AND: u32 = 0x23;
pub const SUB: u32 = 0x2B;
pub const XOR: u32 = 0x33;
pub const CMP: u32 = 0x3B;
pub const MOVSXD: u32 = 0x63;
pub const IMUL_IMM: u32 = 0x69; // imm32 follows
pub const TEST: u32 = 0x85;
pub const STORE8: u32 = 0x88; // op reg/mem, reg
pub const STORE: u32 = 0x89; // op reg/mem, reg
pub const LOAD: u32 = 0x8B;
pub const LEA: u32 = 0x8D;
pub const MOV_IMM: u32 = 0xC7; // group 0, imm32 follows
pub const SHIFT_IMM: u32 = 0xC1; // group below, imm8 follows
pub const SHIFT_CL: u32 = 0xD3;
pub const UNARY: u32 = 0xF7; // group: 3 = neg, 7 = idiv
pub const BRANCH: u32 = 0xFF; // group: 0 = inc, 2 = call, 4 = jmp
pub const IMUL: u32 = 0x0FAF;
pub const MOVZX8: u32 = 0x0FB6;
pub const MOVZX16: u32 = 0x0FB7;
pub const MOVSX8: u32 = 0x0FBE;
pub const MOVSX16: u32 = 0x0FBF;
pub const SETCC: u32 = 0x0F90; // + condition
pub const STORE16: u32 = 0x66_0089;
pub const MOVAPS: u32 = 0x0F28;
pub const UCOMISS: u32 = 0x0F2E;
pub const XORPS: u32 = 0x0F57;
pub const MOVQ_TO_XMM: u32 = 0x66_0F6E; // op xmm, reg
pub const MOVQ_FROM_XMM: u32 = 0x66_0F7E; // op reg, xmm: operands reversed
// Scalar operations, combined with a precision.
pub const SINGLE: u32 = 0xF3_0000;
pub const DOUBLE: u32 = 0xF2_0000;
pub const FLOAD: u32 = 0x0F10;
pub const FSTORE: u32 = 0x0F11;
pub const FROM_INT: u32 = 0x0F2A;
pub const TO_INT: u32 = 0x0F2C;
pub const SQRT: u32 = 0x0F51;
pub const FADD: u32 = 0x0F58;
pub const FMUL: u32 = 0x0F59;
pub const FCONVERT: u32 = 0x0F5A; // to the other precision
pub const FSUB: u32 = 0x0F5C;
pub const FDIV: u32 = 0x0F5E;

/// Operations of the immediate arithmetic group.
pub mod group {
    pub const ADD: u8 = 0;
    pub const OR: u8 = 1;
    pub const AND: u8 = 4;
    pub const SUB: u8 = 5;
    pub const XOR: u8 = 6;
    pub const CMP: u8 = 7;
    pub const SHL: u8 = 4;
    pub const SHR: u8 = 5;
    pub const SAR: u8 = 7;
}

/// Condition codes.
pub mod cond {
    pub const BELOW: u8 = 2;
    pub const ABOVE_EQ: u8 = 3;
    pub const EQ: u8 = 4;
    pub const NE: u8 = 5;
    pub const BELOW_EQ: u8 = 6;
    pub const ABOVE: u8 = 7;
    pub const SIGN: u8 = 8;
    pub const PARITY: u8 = 10; // unordered, after ucomis
    pub const LT: u8 = 12;
    pub const GE: u8 = 13;
    pub const LE: u8 = 14;
    pub const GT: u8 = 15;
}

/// Jump whose target is not known yet: position just after its displacement.
#[derive(Clone, Copy)]
#[must_use]
pub struct Short(usize);
#[derive(Clone, Copy)]
#[must_use]
pub struct Near(pub usize);

pub struct Asm {
    buf: &'static mut [u8],
    pub pos: usize,
}

impl Asm {
    pub fn new(buf: &'static mut [u8]) -> Asm { Asm { buf, pos: 0 } }
    pub fn space(&self) -> usize { self.buf.len() - self.pos }
    /// Address the code at `pos` will run at.
    pub fn address(&self, pos: usize) -> u64 { self.buf.as_ptr() as u64 + pos as u64 }

    pub fn bytes(&mut self, b: &[u8]) {
        self.buf[self.pos..self.pos + b.len()].copy_from_slice(b);
        self.pos += b.len();
    }
    pub fn byte(&mut self, b: u8) { self.bytes(&[b]); }
    pub fn imm32(&mut self, v: i32) { self.bytes(&v.to_le_bytes()); }
    /// Makes earlier writes visible to other processors before later reads: `lock or [rsp], 0`.
    pub fn fence(&mut self) { self.bytes(&[0xF0, 0x83, 0x0C, 0x24, 0]); }
    /// `test r, v`, on 32 bits.
    pub fn test_imm(&mut self, r: Reg, v: u32) { self.rr(D, 0xF7, 0, r); self.imm32(v as i32); }
    /// `cmp byte [base + disp], 0`.
    pub fn test_byte(&mut self, base: Reg, disp: i32) { self.rm(D, 0x80, 7, base, disp); self.byte(0); }
    /// If 32 bits at `[base + disp]` still equal eax, replaces them with `r`: "equal" says if it was done.
    pub fn compare_exchange(&mut self, r: Reg, base: Reg, disp: i32) { self.byte(0xF0); self.rm(D, 0x0FB1, r, base, disp); }
    pub fn align(&mut self, n: usize, filler: u8) { while !self.pos.is_multiple_of(n) { self.byte(filler); } }

    /// Prefixes and opcode. `byte_reg`: without REX, registers 4 to 7 would mean ah to bh.
    fn opcode(&mut self, w: bool, op: u32, reg: Reg, index: Reg, base: Reg, byte_reg: bool) {
        if op >> 16 != 0 { self.byte((op >> 16) as u8); }
        let rex = (w as u8) << 3 | (reg >> 3) << 2 | (index >> 3) << 1 | base >> 3;
        if rex != 0 || byte_reg { self.byte(0x40 | rex); }
        if op & 0xFF00 != 0 { self.byte(0x0F); }
        self.byte(op as u8);
    }
    /// `op reg, rm`, both registers. `reg` is the group number for grouped opcodes.
    pub fn rr(&mut self, w: bool, op: u32, reg: Reg, rm: Reg) {
        let byte_reg = matches!(op, MOVSX8 | MOVZX8 | STORE8 | 0x0F90..=0x0F9F);
        self.opcode(w, op, reg, 0, rm, byte_reg);
        self.byte(0xC0 | (reg & 7) << 3 | rm & 7);
    }
    /// `op reg, [base + disp]`.
    pub fn rm(&mut self, w: bool, op: u32, reg: Reg, base: Reg, disp: i32) {
        self.opcode(w, op, reg, 0, base, op == STORE8 && reg > 3);
        let short = i8::try_from(disp);
        self.byte(if short.is_ok() { 0x40 } else { 0x80 } | (reg & 7) << 3 | base & 7);
        if base & 7 == RSP { self.byte(0x24); }
        match short { Ok(d) => self.byte(d as u8), Err(_) => self.imm32(disp) }
    }
    /// `op reg, [base + index << scale + disp]`.
    #[allow(clippy::too_many_arguments)]
    pub fn rx(&mut self, w: bool, op: u32, reg: Reg, base: Reg, index: Reg, scale: u8, disp: i8) {
        self.opcode(w, op, reg, index, base, op == STORE8 && reg > 3);
        self.byte(0x44 | (reg & 7) << 3);
        self.byte(scale << 6 | (index & 7) << 3 | base & 7);
        self.byte(disp as u8);
    }
    /// `op r, v` for an operation of the arithmetic group.
    pub fn ri(&mut self, w: bool, group: u8, r: Reg, v: i32) {
        match i8::try_from(v) {
            Ok(b) => { self.rr(w, 0x83, group, r); self.byte(b as u8); }
            Err(_) => { self.rr(w, 0x81, group, r); self.imm32(v); }
        }
    }
    /// Shift by a constant.
    pub fn shift(&mut self, w: bool, group: u8, r: Reg, by: u8) { self.rr(w, SHIFT_IMM, group, r); self.byte(by); }
    /// Loads a constant with the shortest encoding. Clobbers flags.
    pub fn mov_imm(&mut self, r: Reg, v: u64) {
        if v == 0 {
            self.rr(D, XOR, r, r);
        } else if let Ok(x) = u32::try_from(v) {
            if r > 7 { self.byte(0x41); }
            self.byte(0xB8 | r & 7);
            self.imm32(x as i32);
        } else if let Ok(x) = i32::try_from(v as i64) {
            self.rr(Q, MOV_IMM, 0, r);
            self.imm32(x);
        } else {
            self.mov_imm64(r, v);
        }
    }
    /// Same, always with a full 8-byte constant. Returns its position.
    pub fn mov_imm64(&mut self, r: Reg, v: u64) -> usize {
        self.bytes(&[0x48 | r >> 3, 0xB8 | r & 7]);
        self.bytes(&v.to_le_bytes());
        self.pos - 8
    }
    pub fn load(&mut self, r: Reg, base: Reg, disp: i32) { self.rm(Q, LOAD, r, base, disp); }
    pub fn store(&mut self, r: Reg, base: Reg, disp: i32) { self.rm(Q, STORE, r, base, disp); }
    /// Stores a 64-bit constant. May clobber rcx.
    pub fn store_imm(&mut self, base: Reg, disp: i32, v: u64) {
        match i32::try_from(v as i64) {
            Ok(x) => { self.rm(Q, MOV_IMM, 0, base, disp); self.imm32(x); }
            Err(_) => { self.mov_imm(RCX, v); self.store(RCX, base, disp); }
        }
    }
    pub fn ret(&mut self) { self.byte(0xC3); }

    // ---- Jumps
    pub fn jcc_short(&mut self, c: u8) -> Short { self.bytes(&[0x70 | c, 0]); Short(self.pos) }
    pub fn jmp_short(&mut self) -> Short { self.bytes(&[0xEB, 0]); Short(self.pos) }
    /// Makes a short jump land here.
    pub fn land_short(&mut self, j: Short) { self.buf[j.0 - 1] = i8::try_from(self.pos - j.0).expect("short jump too long") as u8; }
    pub fn jcc(&mut self, c: u8) -> Near { self.bytes(&[0x0F, 0x80 | c, 0, 0, 0, 0]); Near(self.pos) }
    pub fn jmp(&mut self) -> Near { self.bytes(&[0xE9, 0, 0, 0, 0]); Near(self.pos) }
    pub fn land(&mut self, j: Near) { self.patch(j, self.pos); }
    pub fn patch(&mut self, j: Near, target: usize) { self.buf[j.0 - 4..j.0].copy_from_slice(&(target.wrapping_sub(j.0) as i32).to_le_bytes()); }
    pub fn patch64(&mut self, at: usize, v: u64) { self.buf[at..at + 8].copy_from_slice(&v.to_le_bytes()); }
    pub fn jmp_to(&mut self, target: usize) { let j = self.jmp(); self.patch(j, target); }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Expected bytes come from GNU as.
    #[test]
    fn encodings() {
        let check = |f: &dyn Fn(&mut Asm), want: &[u8]| {
            let mut a = Asm::new(vec![0; 64].leak());
            f(&mut a);
            assert_eq!(&a.buf[..a.pos], want);
        };
        check(&|a| a.rr(Q, ADD, RAX, 9), &[0x49, 0x03, 0xC1]); // add rax, r9
        check(&|a| a.rm(Q, LOAD, 12, 12, 8), &[0x4D, 0x8B, 0x64, 0x24, 0x08]); // mov r12, [r12+8]
        check(&|a| a.rm(D, LOAD, RAX, RBX, 1024), &[0x8B, 0x83, 0x00, 0x04, 0, 0]); // mov eax, [rbx+1024]
        check(&|a| a.rx(D, STORE8, RSI, RDI, RCX, 0, 16), &[0x40, 0x88, 0x74, 0x0F, 0x10]); // mov [rdi+rcx+16], sil
        check(&|a| a.rr(D, DOUBLE | FADD, 9, 2), &[0xF2, 0x44, 0x0F, 0x58, 0xCA]); // addsd xmm9, xmm2
        check(&|a| a.rr(Q, MOVQ_TO_XMM, 3, RAX), &[0x66, 0x48, 0x0F, 0x6E, 0xD8]); // movq xmm3, rax
        check(&|a| a.rr(D, SETCC + cond::GT as u32, 0, RSI), &[0x40, 0x0F, 0x9F, 0xC6]); // setg sil
        check(&|a| a.ri(Q, group::CMP, 8, -1), &[0x49, 0x83, 0xF8, 0xFF]); // cmp r8, -1
        check(&|a| a.ri(D, group::ADD, RAX, 1000), &[0x81, 0xC0, 0xE8, 0x03, 0, 0]); // add eax, 1000
        check(&|a| a.mov_imm(10, 5), &[0x41, 0xBA, 5, 0, 0, 0]); // mov r10d, 5
        check(&|a| a.mov_imm(RAX, -2i64 as u64), &[0x48, 0xC7, 0xC0, 0xFE, 0xFF, 0xFF, 0xFF]); // mov rax, -2
        check(&|a| { let j = a.jcc_short(cond::EQ); a.ret(); a.land_short(j); }, &[0x74, 0x01, 0xC3]);
        check(&|a| { a.ret(); a.jmp_to(0); }, &[0xC3, 0xE9, 0xFA, 0xFF, 0xFF, 0xFF]);
    }
}
