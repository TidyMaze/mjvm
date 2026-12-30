//! Register-code instruction set.
//!
//! Each format string says what the operands `a`, `b`, `c` are: `d` written, `u` read, `-` not a register.

macro_rules! ops {
    ($($name:ident $format:literal,)*) => {
        #[repr(u16)]
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
        // Many are only reached through `plus`, or unused on some targets.
        #[allow(non_camel_case_types, clippy::upper_case_acronyms, dead_code)]
        pub enum Op { $($name),* }
        const COUNT: usize = [$($format),*].len();
        const FORMATS: [&[u8; 3]; COUNT] = [$($format),*];
    };
}

// Kept in this order: families are addressed as "first op + index", and everything from
// RGETF on is unresolved, meaning it rewrites itself the first time it runs.
ops! {
    NOP b"---", MOV b"du-", LDC b"d--", IADD b"duu", ISUB b"duu", IMUL b"duu", IDIV b"duu", IREM b"duu", ISHL b"duu", ISHR b"duu", IUSHR b"duu", IAND b"duu",
    IOR b"duu", IXOR b"duu", LADD b"duu", LSUB b"duu", LMUL b"duu", LDIV b"duu", LREM b"duu", LSHL b"duu", LSHR b"duu", LUSHR b"duu", LAND b"duu", LOR b"duu",
    LXOR b"duu", IADDI b"du-", ISUBI b"du-", IMULI b"du-", IDIVI b"du-", IREMI b"du-", ISHLI b"du-", ISHRI b"du-", IUSHRI b"du-", IANDI b"du-", IORI b"du-",
    IXORI b"du-", LADDI b"du-", LSUBI b"du-", LMULI b"du-", LDIVI b"du-", LREMI b"du-", LSHLI b"du-", LSHRI b"du-", LUSHRI b"du-", LANDI b"du-", LORI b"du-",
    LXORI b"du-", FADD b"duu", FSUB b"duu", FMUL b"duu", FDIV b"duu", FREM b"duu", DADD b"duu", DSUB b"duu", DMUL b"duu", DDIV b"duu", DREM b"duu", INEG b"du-",
    LNEG b"du-", FNEG b"du-", DNEG b"du-", DSQRT b"du-", I2L b"du-", I2F b"du-", I2D b"du-", L2I b"du-", L2F b"du-", L2D b"du-", F2I b"du-", F2L b"du-",
    F2D b"du-", D2I b"du-", D2L b"du-", D2F b"du-", I2B b"du-", I2C b"du-", I2S b"du-", LCMP b"duu", FCMPL b"duu", FCMPG b"duu", DCMPL b"duu", DCMPG b"duu",
    IJEQ b"uu-", IJNE b"uu-", IJLT b"uu-", IJGE b"uu-", IJGT b"uu-", IJLE b"uu-", IJEQI b"u--", IJNEI b"u--", IJLTI b"u--", IJGEI b"u--", IJGTI b"u--",
    IJLEI b"u--", LJEQ b"uu-", LJNE b"uu-", LJLT b"uu-", LJGE b"uu-", LJGT b"uu-", LJLE b"uu-", LJEQI b"u--", LJNEI b"u--", LJLTI b"u--", LJGEI b"u--",
    LJGTI b"u--", LJLEI b"u--", FJLT b"uu-", FJNLT b"uu-", FJLE b"uu-", FJNLE b"uu-", FJEQ b"uu-", FJNE b"uu-", DJLT b"uu-", DJNLT b"uu-", DJLE b"uu-",
    DJNLE b"uu-", DJEQ b"uu-", DJNE b"uu-", AJEQ b"uu-", AJNE b"uu-", AJNULL b"u--", AJNNULL b"u--", JMP b"---", TSWITCH b"u--", LSWITCH b"u--", ARRLEN b"du-",
    ALD_B b"duu", ALD_C b"duu", ALD_S b"duu", ALD_I b"duu", ALD_J b"duu", ALD_F b"duu", ALD_D b"duu", ALD_A b"duu", AST_B b"uuu", AST_C b"uuu", AST_S b"uuu",
    AST_I b"uuu", AST_J b"uuu", AST_F b"uuu", AST_D b"uuu", AST_A b"uuu", GETF_B b"du-", GETF_C b"du-", GETF_S b"du-", GETF_I b"du-", GETF_J b"du-",
    GETF_F b"du-", GETF_D b"du-", GETF_A b"du-", PUTF_B b"uu-", PUTF_C b"uu-", PUTF_S b"uu-", PUTF_I b"uu-", PUTF_J b"uu-", PUTF_F b"uu-", PUTF_D b"uu-",
    PUTF_A b"uu-", GETS b"d--", PUTS b"u--", NEW b"d--", NEWARR b"du-", CAST b"u--", INST b"du-", INVS b"d--", INVSP b"d--", INVV b"d--", INVI b"d--",
    MKLAM b"d--", CONCAT b"d--", MULTI b"d--", TYPESW b"duu", RET b"---", RETV b"u--", THROW b"u--", MONIN b"u--", MONOUT b"u--", SYNCIN b"---", SYNCOUT b"---",
    CLDONE b"---", THEND b"---", GCHK b"u--", GUARD b"u--", GUARDV b"u--", GETCLS b"du-", RGETF b"du-", RPUTF b"uu-", RGETS b"d--", RPUTS b"u--", RNEW b"d--", RNEWARR b"du-",
    RCAST b"u--", RINST b"du-", RINV b"d--", INVSC b"d--", RINDY b"d--", RMULTI b"d--", RCLS b"d--",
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
    pub fn format(self) -> &'static [u8; 3] { FORMATS[self as usize] }
    /// Position between two ops, if it is there.
    pub fn within(self, first: Op, last: Op) -> Option<usize> { (first..=last).contains(&self).then(|| self as usize - first as usize) }
    /// Its payload holds a displacement. Switches have a table instead.
    pub fn is_jump(self) -> bool { self.within(Op::IJEQ, Op::JMP).is_some() }
    pub fn is_switch(self) -> bool { matches!(self, Op::TSWITCH | Op::LSWITCH) }
    pub fn falls_through(self) -> bool { !(self.is_switch() || matches!(self, Op::JMP | Op::RET | Op::RETV | Op::THROW)) }
}
