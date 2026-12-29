//! Register-code instruction set.
//!
//! Each format string says what the operands `a`, `b`, `c` are: `d` written, `u` read, `-` not a register.

use std::ffi::c_char;

macro_rules! ops {
    ($($name:ident $format:literal,)*) => {
        #[repr(u16)]
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
        // Many are only reached through `plus`, or used by the JIT.
        #[allow(non_camel_case_types, clippy::upper_case_acronyms, dead_code)]
        pub enum Op { $($name),* }
        const COUNT: usize = [$($format),*].len();
        /// NUL-terminated tables for the C parts.
        #[no_mangle]
        #[allow(non_upper_case_globals)]
        pub static opfmt: [CText; COUNT] = [$(CText(concat!($format, "\0").as_ptr().cast())),*];
        #[no_mangle]
        #[allow(non_upper_case_globals)]
        pub static opname: [CText; COUNT] = [$(CText(concat!(stringify!($name), "\0").as_ptr().cast())),*];
    };
}
#[repr(transparent)]
pub struct CText(#[allow(dead_code)] *const c_char);
unsafe impl Sync for CText {}

// Kept in this order: families are addressed as "first op + index", and everything from
// RGETF on is unresolved, meaning it rewrites itself the first time it runs.
ops! {
    NOP "---", MOV "du-", LDC "d--", IADD "duu", ISUB "duu", IMUL "duu", IDIV "duu", IREM "duu", ISHL "duu", ISHR "duu", IUSHR "duu", IAND "duu",
    IOR "duu", IXOR "duu", LADD "duu", LSUB "duu", LMUL "duu", LDIV "duu", LREM "duu", LSHL "duu", LSHR "duu", LUSHR "duu", LAND "duu", LOR "duu",
    LXOR "duu", IADDI "du-", ISUBI "du-", IMULI "du-", IDIVI "du-", IREMI "du-", ISHLI "du-", ISHRI "du-", IUSHRI "du-", IANDI "du-", IORI "du-",
    IXORI "du-", LADDI "du-", LSUBI "du-", LMULI "du-", LDIVI "du-", LREMI "du-", LSHLI "du-", LSHRI "du-", LUSHRI "du-", LANDI "du-", LORI "du-",
    LXORI "du-", FADD "duu", FSUB "duu", FMUL "duu", FDIV "duu", FREM "duu", DADD "duu", DSUB "duu", DMUL "duu", DDIV "duu", DREM "duu", INEG "du-",
    LNEG "du-", FNEG "du-", DNEG "du-", DSQRT "du-", I2L "du-", I2F "du-", I2D "du-", L2I "du-", L2F "du-", L2D "du-", F2I "du-", F2L "du-",
    F2D "du-", D2I "du-", D2L "du-", D2F "du-", I2B "du-", I2C "du-", I2S "du-", LCMP "duu", FCMPL "duu", FCMPG "duu", DCMPL "duu", DCMPG "duu",
    IJEQ "uu-", IJNE "uu-", IJLT "uu-", IJGE "uu-", IJGT "uu-", IJLE "uu-", IJEQI "u--", IJNEI "u--", IJLTI "u--", IJGEI "u--", IJGTI "u--",
    IJLEI "u--", LJEQ "uu-", LJNE "uu-", LJLT "uu-", LJGE "uu-", LJGT "uu-", LJLE "uu-", LJEQI "u--", LJNEI "u--", LJLTI "u--", LJGEI "u--",
    LJGTI "u--", LJLEI "u--", FJLT "uu-", FJNLT "uu-", FJLE "uu-", FJNLE "uu-", FJEQ "uu-", FJNE "uu-", DJLT "uu-", DJNLT "uu-", DJLE "uu-",
    DJNLE "uu-", DJEQ "uu-", DJNE "uu-", AJEQ "uu-", AJNE "uu-", AJNULL "u--", AJNNULL "u--", JMP "---", TSWITCH "u--", LSWITCH "u--", ARRLEN "du-",
    ALD_B "duu", ALD_C "duu", ALD_S "duu", ALD_I "duu", ALD_J "duu", ALD_F "duu", ALD_D "duu", ALD_A "duu", AST_B "uuu", AST_C "uuu", AST_S "uuu",
    AST_I "uuu", AST_J "uuu", AST_F "uuu", AST_D "uuu", AST_A "uuu", GETF_B "du-", GETF_C "du-", GETF_S "du-", GETF_I "du-", GETF_J "du-",
    GETF_F "du-", GETF_D "du-", GETF_A "du-", PUTF_B "uu-", PUTF_C "uu-", PUTF_S "uu-", PUTF_I "uu-", PUTF_J "uu-", PUTF_F "uu-", PUTF_D "uu-",
    PUTF_A "uu-", GETS "d--", PUTS "u--", NEW "d--", NEWARR "du-", CAST "u--", INST "du-", INVS "d--", INVSP "d--", INVV "d--", INVI "d--",
    MKLAM "d--", CONCAT "d--", MULTI "d--", TYPESW "duu", RET "---", RETV "u--", THROW "u--", MONIN "u--", MONOUT "u--", SYNCIN "---", SYNCOUT "---",
    CLDONE "---", THEND "---", GCHK "u--", GUARD "u--", GUARDV "u--", RGETF "du-", RPUTF "uu-", RGETS "d--", RPUTS "u--", RNEW "d--", RNEWARR "du-",
    RCAST "u--", RINST "du-", RINV "d--", INVSC "d--", RINDY "d--", RMULTI "d--", RCLS "d--",
}

impl Op {
    /// The op `n` places after this one, within the same family.
    pub fn plus(self, n: usize) -> Op {
        assert!(self as usize + n < COUNT);
        // SAFETY: in range, and discriminants are contiguous.
        unsafe { std::mem::transmute(self as u16 + n as u16) }
    }
    /// Argument registers follow in extra `Ins` slots, eight per slot.
    pub fn has_args(self) -> bool { (Op::INVS..=Op::MULTI).contains(&self) || (Op::RINV..=Op::RMULTI).contains(&self) }
}
