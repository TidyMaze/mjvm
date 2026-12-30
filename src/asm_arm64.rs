//! ARM64 instruction encoder, writing to a fixed executable buffer.
//!
//! Instructions are 32-bit words. Constants below are their fixed bits, as in the Arm manual,
//! for 32-bit registers: `X` selects the 64-bit form. Writes are bounds checked.

pub type Reg = u8;
/// Register 31 is the zero register or the stack pointer, depending on the instruction.
pub const ZR: Reg = 31;
pub const SP: Reg = 31;
/// Scratch registers of the encoder, for offsets and constants that do not fit in an instruction.
/// The compiler may use them between two calls to it.
pub const TMP: Reg = 17;
pub const LR: Reg = 30;

/// Operand size: 32 or 64 bits.
pub const W: bool = false;
pub const X: bool = true;

// d = n op m
pub const ADD: u32 = 0x0B00_0000;
pub const SUB: u32 = 0x4B00_0000;
pub const SUBS: u32 = 0x6B00_0000;
pub const AND: u32 = 0x0A00_0000;
pub const ORR: u32 = 0x2A00_0000;
pub const EOR: u32 = 0x4A00_0000;
pub const SDIV: u32 = 0x1AC0_0C00;
pub const LSLV: u32 = 0x1AC0_2000;
pub const LSRV: u32 = 0x1AC0_2400;
pub const ASRV: u32 = 0x1AC0_2800;
pub const MUL: u32 = 0x1B00_7C00;
// Bit fields: d = bits r to s of n, sign or zero extended.
pub const SBFM: u32 = 0x1300_0000;
pub const UBFM: u32 = 0x5300_0000;
// Scalar floating point, single precision: `DOUBLE` selects the other one.
pub const DOUBLE: u32 = 1 << 22;
pub const FMUL: u32 = 0x1E20_0800;
pub const FDIV: u32 = 0x1E20_1800;
pub const FADD: u32 = 0x1E20_2800;
pub const FSUB: u32 = 0x1E20_3800;
pub const FNEG: u32 = 0x1E21_4000;
pub const FSQRT: u32 = 0x1E21_C000;
pub const FMOV: u32 = 0x1E20_4000;
pub const FCVT_TO_DOUBLE: u32 = 0x1E22_C000;
pub const FCVT_TO_SINGLE: u32 = 0x1E62_4000;
// Between register files. `X` applies to the integer.
pub const SCVTF: u32 = 0x1E22_0000;
pub const FCVTZS: u32 = 0x1E38_0000;
pub const FMOV_TO_FP: u32 = 0x9E67_0000; // d = x
pub const FMOV_FROM_FP: u32 = 0x9E66_0000; // x = d

/// Memory access: fixed bits with a scaled unsigned offset, and log2 of the size.
#[derive(Clone, Copy)]
pub struct Access(pub u32, pub u8);
pub const LDRSB: Access = Access(0x39C0_0000, 0);
pub const LDRH: Access = Access(0x7940_0000, 1);
pub const LDRSH: Access = Access(0x79C0_0000, 1);
pub const LDR_W: Access = Access(0xB940_0000, 2);
pub const LDR: Access = Access(0xF940_0000, 3);
pub const LDR_S: Access = Access(0xBD40_0000, 2);
pub const LDR_D: Access = Access(0xFD40_0000, 3);
pub const STRB: Access = Access(0x3900_0000, 0);
pub const STRH: Access = Access(0x7900_0000, 1);
pub const STR_W: Access = Access(0xB900_0000, 2);
pub const STR: Access = Access(0xF900_0000, 3);
pub const STR_S: Access = Access(0xBD00_0000, 2);
pub const STR_D: Access = Access(0xFD00_0000, 3);

/// Condition codes. Flipping the lowest bit negates them.
pub mod cond {
    pub const EQ: u8 = 0;
    pub const NE: u8 = 1;
    pub const ABOVE_EQ: u8 = 2;
    pub const NEGATIVE: u8 = 4;
    pub const NOT_NEGATIVE: u8 = 5;
    pub const ABOVE: u8 = 8;
    pub const BELOW_EQ: u8 = 9;
    pub const GE: u8 = 10;
    pub const LT: u8 = 11;
    pub const GT: u8 = 12;
    pub const LE: u8 = 13;
}

/// Jump whose target is not known yet: position of the instruction.
#[derive(Clone, Copy)]
#[must_use]
pub struct Jump(usize);

pub struct Asm {
    buf: &'static mut [u8],
    pub pos: usize,
    /// A conditional jump did not reach its target: the code is unusable.
    pub too_far: bool,
}

impl Asm {
    pub fn new(buf: &'static mut [u8]) -> Asm { Asm { buf, pos: 0, too_far: false } }
    pub fn space(&self) -> usize { self.buf.len() - self.pos }
    /// Address the code at `pos` will run at.
    pub fn address(&self, pos: usize) -> u64 { self.buf.as_ptr() as u64 + pos as u64 }

    pub fn word(&mut self, v: u32) {
        self.buf[self.pos..self.pos + 4].copy_from_slice(&v.to_le_bytes());
        self.pos += 4;
    }
    /// Orders all memory accesses before with those after.
    pub fn fence(&mut self) { self.word(0xD503_3BBF); }
    /// Orders loads before with all accesses after.
    pub fn fence_loads(&mut self) { self.word(0xD503_39BF); }
    /// Stores 64 bits, visible after everything written before.
    pub fn store_release(&mut self, r: Reg, base: Reg) { self.word(0xC89F_FC00 | (base as u32) << 5 | r as u32); }
    /// Loads 32 bits, to be replaced by `store_exclusive`. With `acquire`, later accesses stay after.
    pub fn load_exclusive(&mut self, r: Reg, base: Reg, acquire: bool) { self.word(0x885F_7C00 | (acquire as u32) << 15 | (base as u32) << 5 | r as u32); }
    /// Sets `failed` to 0 if nobody wrote there since. With `release`, earlier accesses stay before.
    pub fn store_exclusive(&mut self, failed: Reg, r: Reg, base: Reg, release: bool) { self.word(0x8800_7C00 | (failed as u32) << 16 | (release as u32) << 15 | (base as u32) << 5 | r as u32); }
    pub fn long(&mut self, v: u64) { self.word(v as u32); self.word((v >> 32) as u32); }
    pub fn align(&mut self, n: usize) { while !self.pos.is_multiple_of(n) { self.word(0xD503_201F); } } // nop

    // ---- Arithmetic
    pub fn rrr(&mut self, w: bool, op: u32, d: Reg, n: Reg, m: Reg) {
        self.word(op | (w as u32) << 31 | (m as u32) << 16 | (n as u32) << 5 | d as u32);
    }
    pub fn mov(&mut self, w: bool, d: Reg, m: Reg) { self.rrr(w, ORR, d, ZR, m); }
    /// d = a - n * m
    pub fn msub(&mut self, w: bool, d: Reg, n: Reg, m: Reg, a: Reg) { self.rrr(w, 0x1B00_8000 | (a as u32) << 10, d, n, m); }
    /// d = n + (index << scale), the index being an unsigned 32-bit value.
    pub fn add_index(&mut self, d: Reg, n: Reg, index: Reg, scale: u8) { self.rrr(X, 0x0B20_4000 | (scale as u32) << 10, d, n, index); }
    /// d = n + v. Registers may be the stack pointer.
    pub fn add_imm(&mut self, w: bool, d: Reg, n: Reg, v: i64) { if !self.try_add_imm(w, false, d, n, v) { self.mov_imm(TMP, v as u64); self.rrr(w, ADD, d, n, TMP); } }
    /// Compares, with 32-bit values sign extended in `v`.
    pub fn cmp_imm(&mut self, w: bool, n: Reg, v: i64) {
        if !self.try_add_imm(w, true, ZR, n, -v) { self.mov_imm(TMP, v as u64); self.cmp(w, n, TMP); }
    }
    pub fn cmp(&mut self, w: bool, n: Reg, m: Reg) { self.rrr(w, SUBS, ZR, n, m); }
    fn try_add_imm(&mut self, w: bool, flags: bool, d: Reg, n: Reg, v: i64) -> bool {
        let size = v.unsigned_abs();
        let (imm, shifted) = if size < 1 << 12 { (size, 0) } else if size & 0xFFF == 0 && size < 1 << 24 { (size >> 12, 1) } else { return false };
        // Comparing with 0 must subtract: adding would give another carry.
        let subtract = v < 0 || (flags && v == 0);
        self.word(0x1100_0000 | (w as u32) << 31 | (subtract as u32) << 30 | (flags as u32) << 29 | shifted << 22 | (imm as u32) << 10 | (n as u32) << 5 | d as u32);
        true
    }
    /// d = d - v, setting flags.
    pub fn subs_imm(&mut self, w: bool, d: Reg, v: u32) { self.word(0x7100_0000 | (w as u32) << 31 | v << 10 | (d as u32) << 5 | d as u32); }
    /// `op` is AND, ORR or EOR.
    pub fn logic_imm(&mut self, w: bool, op: u32, d: Reg, n: Reg, v: i64) {
        match bit_pattern(w, v as u64) {
            Some(p) => self.word((op & 0x6000_0000) | 0x1200_0000 | (w as u32) << 31 | p << 10 | (n as u32) << 5 | d as u32),
            None => { self.mov_imm(TMP, v as u64); self.rrr(w, op, d, n, TMP); }
        }
    }
    /// `op` is SBFM or UBFM.
    pub fn bits(&mut self, w: bool, op: u32, d: Reg, n: Reg, r: u8, s: u8) {
        self.word(op | (w as u32) << 31 | (w as u32) << 22 | (r as u32) << 16 | (s as u32) << 10 | (n as u32) << 5 | d as u32);
    }
    pub fn shl_imm(&mut self, w: bool, d: Reg, n: Reg, by: u8) {
        let last = if w { 63 } else { 31 };
        self.bits(w, UBFM, d, n, by.wrapping_neg() & last, last - by);
    }
    /// Right shift: `op` is SBFM or UBFM.
    pub fn shr_imm(&mut self, w: bool, op: u32, d: Reg, n: Reg, by: u8) { self.bits(w, op, d, n, by, if w { 63 } else { 31 }); }
    /// d = 1 if the condition holds, else 0.
    pub fn cset(&mut self, d: Reg, c: u8) { self.word(0x1A9F_07E0 | (c as u32 ^ 1) << 12 | d as u32); }
    /// d = -d if the condition holds.
    pub fn neg_if(&mut self, d: Reg, c: u8) { self.word(0x5A80_0400 | (d as u32) << 16 | (c as u32 ^ 1) << 12 | (d as u32) << 5 | d as u32); }

    /// Loads a constant, 16 bits at a time from zeros or from ones.
    pub fn mov_imm(&mut self, r: Reg, v: u64) {
        let part = |i: u32| (v >> (16 * i)) as u16;
        let ones = (0..4).filter(|&i| part(i) == 0xFFFF).count() > (0..4).filter(|&i| part(i) == 0).count();
        let skipped = if ones { 0xFFFF } else { 0 };
        let mut first = true;
        for i in (0..4).filter(|&i| part(i) != skipped) {
            let op = if !first { 0xF280_0000 } else if ones { 0x9280_0000 } else { 0xD280_0000 }; // movk, movn, movz
            let bits = if first && ones { !part(i) } else { part(i) };
            self.word(op | i << 21 | (bits as u32) << 5 | r as u32);
            first = false;
        }
        if first { self.word(if ones { 0x9280_0000 } else { 0xD280_0000 } | r as u32); }
    }

    // ---- Floating point
    pub fn fp3(&mut self, op: u32, d: Reg, n: Reg, m: Reg) { self.word(op | (m as u32) << 16 | (n as u32) << 5 | d as u32); }
    pub fn fp2(&mut self, op: u32, d: Reg, n: Reg) { self.word(op | (n as u32) << 5 | d as u32); }
    /// Conversion between register files.
    pub fn convert(&mut self, w: bool, op: u32, d: Reg, n: Reg) { self.fp2(op | (w as u32) << 31, d, n); }
    pub fn fcmp(&mut self, precision: u32, n: Reg, m: Reg) { self.fp3(0x1E20_2000 | precision, 0, n, m); }

    // ---- Memory
    /// `op r, [base + disp]`.
    pub fn mem(&mut self, op: Access, r: Reg, base: Reg, disp: i32) {
        let regs = (base as u32) << 5 | r as u32;
        let scaled = disp >> op.1;
        if (0..4096).contains(&scaled) && scaled << op.1 == disp {
            self.word(op.0 | (scaled as u32) << 10 | regs);
        } else if (-256..256).contains(&disp) {
            self.word(op.0 & !(1 << 24) | (disp as u32 & 0x1FF) << 12 | regs);
        } else {
            self.add_imm(X, TMP, base, disp as i64);
            self.word(op.0 | (TMP as u32) << 5 | r as u32);
        }
    }
    pub fn load(&mut self, r: Reg, base: Reg, disp: i32) { self.mem(LDR, r, base, disp); }
    pub fn store(&mut self, r: Reg, base: Reg, disp: i32) { self.mem(STR, r, base, disp); }
    /// Two registers, 16 bytes per step. `load` and `store` at `[sp + 16 * slot]`.
    pub fn pair(&mut self, load: bool, fp: bool, a: Reg, b: Reg, slot: u32) {
        let op = if fp { 0x6D00_0000 } else { 0xA900_0000 };
        self.word(op | (load as u32) << 22 | (slot * 2) << 15 | (b as u32) << 10 | (SP as u32) << 5 | a as u32);
    }
    /// Pushes or pops the return address, in the 16 bytes the stack pointer moves by.
    pub fn push_lr(&mut self) { self.word(0xF81F_0FE0 | LR as u32); }
    pub fn pop_lr(&mut self) { self.word(0xF841_07E0 | LR as u32); }

    // ---- Jumps
    fn jump(&mut self, word: u32) -> Jump { self.word(word); Jump(self.pos - 4) }
    pub fn b(&mut self) -> Jump { self.jump(0x1400_0000) }
    pub fn b_if(&mut self, c: u8) -> Jump { self.jump(0x5400_0000 | c as u32) }
    pub fn b_zero(&mut self, w: bool, r: Reg) -> Jump { self.jump(0x3400_0000 | (w as u32) << 31 | r as u32) }
    pub fn b_not_zero(&mut self, w: bool, r: Reg) -> Jump { self.jump(0x3500_0000 | (w as u32) << 31 | r as u32) }
    pub fn land(&mut self, j: Jump) { self.patch(j, self.pos); }
    pub fn patch(&mut self, j: Jump, target: usize) {
        let at = &mut self.buf[j.0..j.0 + 4];
        let word = u32::from_le_bytes([at[0], at[1], at[2], at[3]]);
        let distance = (target as i64 - j.0 as i64) >> 2;
        // Unconditional jumps have 26 bits for the distance, the others 19.
        let (bits, shift) = if word & 0x7C00_0000 == 0x1400_0000 { (26, 0) } else { (19, 5) };
        if !(-1 << (bits - 1)..1 << (bits - 1)).contains(&distance) { self.too_far = true; return; }
        at.copy_from_slice(&(word | (distance as u32 & ((1 << bits) - 1)) << shift).to_le_bytes());
    }
    pub fn b_to(&mut self, target: usize) { let j = self.b(); self.patch(j, target); }
    pub fn br(&mut self, r: Reg) { self.word(0xD61F_0000 | (r as u32) << 5); }
    pub fn blr(&mut self, r: Reg) { self.word(0xD63F_0000 | (r as u32) << 5); }
    pub fn ret(&mut self) { self.word(0xD65F_03C0); }
    /// r = address of the code `distance` bytes after this instruction.
    pub fn adr(&mut self, r: Reg, distance: u32) { self.word(0x1000_0000 | (distance & 3) << 29 | (distance >> 2) << 5 | r as u32); }
    pub fn patch64(&mut self, at: usize, v: u64) { self.buf[at..at + 8].copy_from_slice(&v.to_le_bytes()); }
}

/// Encoding of a constant for logic instructions, if it has one: a run of ones, rotated, then repeated
/// every 2, 4, 8, 16, 32 or 64 bits.
fn bit_pattern(w: bool, v: u64) -> Option<u32> {
    let v = if w { v } else { (v & 0xFFFF_FFFF) | v << 32 };
    if v == 0 || v == u64::MAX { return None; }
    let mut size = 64;
    while size > 2 && v.rotate_right(size / 2) == v { size /= 2; }
    let mask = u64::MAX >> (64 - size);
    let ones = (v & mask).count_ones();
    // Rotation that brings the run of ones to the bottom.
    let rotation = (0..size).find(|&r| v.rotate_right(r) & mask == (1 << ones) - 1)?;
    let sizes = (!(size * 2 - 1) & 0x3F) | (ones - 1);
    Some(((size == 64) as u32) << 12 | ((size - rotation) % size) << 6 | sizes)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Expected words come from LLVM's assembler.
    #[test]
    fn encodings() {
        let check = |f: &dyn Fn(&mut Asm), want: &[u32]| {
            let mut a = Asm::new(vec![0; 64].leak());
            f(&mut a);
            let got: Vec<u32> = a.buf[..a.pos].chunks(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
            assert_eq!(got, want, "{got:08x?} {want:08x?}");
        };
        check(&|a| a.rrr(X, ADD, 1, 2, 3), &[0x8b030041]); // add x1,x2,x3
        check(&|a| a.rrr(W, SUBS, 4, 5, 6), &[0x6b0600a4]); // subs w4,w5,w6
        check(&|a| a.rrr(X, SDIV, 1, 2, 3), &[0x9ac30c41]); // sdiv x1,x2,x3
        check(&|a| a.rrr(W, ASRV, 1, 2, 3), &[0x1ac32841]); // asr w1,w2,w3
        check(&|a| a.rrr(X, MUL, 1, 2, 3), &[0x9b037c41]); // mul x1,x2,x3
        check(&|a| a.mov(X, 7, 20), &[0xaa1403e7]); // mov x7,x20
        check(&|a| a.msub(W, 1, 2, 3, 4), &[0x1b039041]); // msub w1,w2,w3,w4
        check(&|a| a.add_index(17, 3, 4, 2), &[0x8b244871]); // add x17,x3,w4,uxtw #2
        check(&|a| a.add_imm(X, 1, 2, 40), &[0x9100a041]); // add x1,x2,#40
        check(&|a| a.add_imm(W, 1, 2, -5), &[0x51001441]); // sub w1,w2,#5
        check(&|a| a.add_imm(X, 1, 19, 0x12000), &[0x91404a61]); // add x1,x19,#0x12,lsl #12
        check(&|a| a.add_imm(X, 1, 2, 0x12345), &[0xd28468b1, 0xf2a00031, 0x8b110041]); // mov x17,#0x2345; movk x17,#1,lsl #16; add x1,x2,x17
        check(&|a| a.cmp_imm(W, 3, 0), &[0x7100007f]); // cmp w3,#0
        check(&|a| a.cmp_imm(X, 3, 7), &[0xf1001c7f]); // cmp x3,#7
        check(&|a| a.cmp_imm(X, 3, -7), &[0xb1001c7f]); // cmn x3,#7
        check(&|a| a.subs_imm(W, 20, 1), &[0x71000694]); // subs w20,w20,#1
        check(&|a| a.logic_imm(W, AND, 1, 2, 255), &[0x12001c41]); // and w1,w2,#255
        check(&|a| a.logic_imm(W, AND, 1, 2, -16), &[0x121c6c41]); // and w1,w2,#0xfffffff0
        check(&|a| a.logic_imm(X, ORR, 1, 2, 1 << 40), &[0xb2580041]); // orr x1,x2,#0x10000000000
        check(&|a| a.logic_imm(X, EOR, 1, 2, 0x5555555555555555), &[0xd200f041]); // eor x1,x2,#0x5555555555555555
        check(&|a| a.logic_imm(W, AND, 1, 2, 0x8000_0001), &[0x12010441]); // and w1,w2,#0x80000001
        check(&|a| a.logic_imm(W, AND, 1, 2, 5), &[0xd28000b1, 0x0a110041]); // mov x17,#5; and w1,w2,w17
        check(&|a| a.logic_imm(X, AND, 1, 2, 0x00FF_00FF_00FF_00FF), &[0x92009c41]); // and x1,x2,#0x00ff00ff00ff00ff
        check(&|a| a.bits(X, SBFM, 1, 2, 0, 31), &[0x93407c41]); // sxtw x1,w2
        check(&|a| a.bits(W, UBFM, 1, 2, 0, 15), &[0x53003c41]); // uxth w1,w2
        check(&|a| a.shl_imm(W, 1, 2, 3), &[0x531d7041]); // lsl w1,w2,#3
        check(&|a| a.shl_imm(X, 1, 2, 0), &[0xd340fc41]); // lsl x1,x2,#0
        check(&|a| a.shr_imm(X, SBFM, 1, 2, 33), &[0x9361fc41]); // asr x1,x2,#33
        check(&|a| a.shr_imm(W, UBFM, 1, 2, 31), &[0x531f7c41]); // lsr w1,w2,#31
        check(&|a| a.cset(3, cond::GT), &[0x1a9fd7e3]); // cset w3,gt
        check(&|a| a.neg_if(3, cond::LT), &[0x5a83a463]); // cneg w3,w3,lt
        check(&|a| a.mov_imm(1, 0), &[0xd2800001]); // mov x1,#0
        check(&|a| a.mov_imm(1, 0x1234_0000_5678), &[0xd28acf01, 0xf2c24681]); // movz x1,#0x5678; movk x1,#0x1234,lsl #32
        check(&|a| a.mov_imm(1, -2i64 as u64), &[0x92800021]); // mov x1,#-2
        check(&|a| a.mov_imm(1, u64::MAX), &[0x92800001]); // mov x1,#-1
        check(&|a| a.mov_imm(1, 0xFFFF_FFFF_1234_FFFF), &[0x92bdb961]); // movn x1,#0xedcb,lsl #16
        check(&|a| a.fp3(FADD | DOUBLE, 1, 2, 3), &[0x1e632841]); // fadd d1,d2,d3
        check(&|a| a.fp3(FDIV, 1, 2, 3), &[0x1e231841]); // fdiv s1,s2,s3
        check(&|a| a.fp3(FSUB, 1, 2, 3), &[0x1e233841]); // fsub s1,s2,s3
        check(&|a| a.fp3(FMUL, 1, 2, 3), &[0x1e230841]); // fmul s1,s2,s3
        check(&|a| a.fp2(FNEG | DOUBLE, 1, 2), &[0x1e614041]); // fneg d1,d2
        check(&|a| a.fp2(FSQRT | DOUBLE, 1, 2), &[0x1e61c041]); // fsqrt d1,d2
        check(&|a| a.fp2(FMOV | DOUBLE, 1, 30), &[0x1e6043c1]); // fmov d1,d30
        check(&|a| a.fp2(FCVT_TO_DOUBLE, 1, 2), &[0x1e22c041]); // fcvt d1,s2
        check(&|a| a.fp2(FCVT_TO_SINGLE, 1, 2), &[0x1e624041]); // fcvt s1,d2
        check(&|a| a.convert(W, SCVTF | DOUBLE, 1, 2), &[0x1e620041]); // scvtf d1,w2
        check(&|a| a.convert(X, SCVTF, 1, 2), &[0x9e220041]); // scvtf s1,x2
        check(&|a| a.convert(X, FCVTZS | DOUBLE, 1, 2), &[0x9e780041]); // fcvtzs x1,d2
        check(&|a| a.convert(W, FCVTZS, 1, 2), &[0x1e380041]); // fcvtzs w1,s2
        check(&|a| a.fp2(FMOV_TO_FP, 1, 2), &[0x9e670041]); // fmov d1,x2
        check(&|a| a.fp2(FMOV_FROM_FP, 1, 2), &[0x9e660041]); // fmov x1,d2
        check(&|a| a.fcmp(DOUBLE, 1, 2), &[0x1e622020]); // fcmp d1,d2
        check(&|a| a.mem(LDR, 1, 2, 16), &[0xf9400841]); // ldr x1,[x2,#16]
        check(&|a| a.mem(LDR, 1, 2, -8), &[0xf85f8041]); // ldur x1,[x2,#-8]
        check(&|a| a.mem(STR, 1, 2, -24), &[0xf81e8041]); // stur x1,[x2,#-24]
        check(&|a| a.mem(LDRSB, 1, 2, 3), &[0x39c00c41]); // ldrsb w1,[x2,#3]
        check(&|a| a.mem(LDRSH, 1, 2, 4), &[0x79c00841]); // ldrsh w1,[x2,#4]
        check(&|a| a.mem(LDRH, 1, 2, 4), &[0x79400841]); // ldrh w1,[x2,#4]
        check(&|a| a.mem(STR_D, 1, 2, 8), &[0xfd000441]); // str d1,[x2,#8]
        check(&|a| a.mem(LDR_S, 1, 2, 8), &[0xbd400841]); // ldr s1,[x2,#8]
        check(&|a| a.mem(STRB, 1, 2, 8), &[0x39002041]); // strb w1,[x2,#8]
        check(&|a| a.mem(LDR_D, 1, 2, 40000), &[0xd2938811, 0x8b110051, 0xfd400221]); // mov x17,#40000; add x17,x2,x17; ldr d1,[x17]
        check(&|a| a.pair(true, false, 19, 20, 2), &[0xa94253f3]); // ldp x19,x20,[sp,#32]
        check(&|a| a.pair(false, true, 8, 9, 3), &[0x6d0327e8]); // stp d8,d9,[sp,#48]
        check(&|a| a.push_lr(), &[0xf81f0ffe]); // str x30,[sp,#-16]!
        check(&|a| a.pop_lr(), &[0xf84107fe]); // ldr x30,[sp],#16
        check(&|a| a.blr(16), &[0xd63f0200]); // blr x16
        check(&|a| a.br(17), &[0xd61f0220]); // br x17
        check(&|a| a.ret(), &[0xd65f03c0]); // ret
        check(&|a| a.adr(17, 12), &[0x10000071]); // adr x17,#12
        check(&|a| { let j = a.b_if(cond::LE); a.ret(); a.land(j); }, &[0x5400004d, 0xd65f03c0]); // b.le #8; ret
        check(&|a| { a.ret(); a.b_to(0); }, &[0xd65f03c0, 0x17ffffff]); // ret; b #-4
        check(&|a| { let j = a.b_not_zero(X, 3); a.ret(); a.land(j); }, &[0xb5000043, 0xd65f03c0]); // cbnz x3,#8; ret
        check(&|a| { let j = a.b_zero(W, 3); a.ret(); a.land(j); }, &[0x34000043, 0xd65f03c0]); // cbz w3,#8; ret
    }
}
