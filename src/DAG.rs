use rspirv::spirv::Word;
use rspirv::{
    binary::Assemble,
    dr::Operand,
    spirv::{self, GlslStd450Op},
};
use std::collections::{BTreeMap, btree_map::Entry};

pub type NodeId = u32;
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Op {
    Square,
    Sqrt,
    Abs,
    Neg,
    Sin,
    Cos,
    Tan,
    ASin,
    ACos,
    ATan,
    Log,
    Exp,
    Add,
    Mul,
    Min,
    Max,
    Sub,
    Div,
    ATan2,
    Mod,
    NANFILL,
    Const,
    Pow,
    X,
    Y,
    Z,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Ord, PartialOrd)]
pub struct Node {
    pub op: Op,
    pub args: [NodeId; 2],
}

pub struct Parser<'a> {
    pub pos: usize,
    pub data: &'a [u8],
    pub dag: DAG,
}

impl<'a> Parser<'a> {
    pub fn new(src: &'a str) -> Self {
        Self {
            pos: 0,
            data: src.as_bytes(),
            dag: DAG::new(),
        }
    }

    fn peek(&self) -> u8 {
        if self.pos < self.data.len() {
            self.data[self.pos]
        } else {
            0
        }
    }

    fn skip_ws(&mut self) {
        while self.peek() == b' ' || self.peek() == b'\t' {
            self.pos += 1;
        }
    }

    fn parse_float(&mut self) -> Result<f32, ParseError> {
        let start = self.pos;
        let mut seen_dot = false;
        let mut seen_e = false;
        let mut seen_esign = false;

        while self.pos < self.data.len() {
            let b = self.data[self.pos];
            if b.is_ascii_digit() {
                self.pos += 1;
            } else if b == b'.' && !seen_dot && !seen_e {
                seen_dot = true;
                self.pos += 1;
            } else if (b == b'e' || b == b'E') && !seen_e {
                seen_e = true;
                self.pos += 1;
            } else if (b == b'+' || b == b'-') && seen_e && !seen_esign {
                seen_esign = true;
                self.pos += 1;
            } else if b == b'.' && seen_dot {
                return Err(ParseError::MultipleDecimalPoints);
            } else if (b == b'e' || b == b'E') && seen_e {
                return Err(ParseError::MultipleExponents);
            } else if (b == b'+' || b == b'-') && (!seen_e || seen_esign) {
                return Err(ParseError::InvalidExponent);
            } else {
                break;
            }
        }

        let s = std::str::from_utf8(&self.data[start..self.pos])
            .map_err(|_| ParseError::InvalidFloat)?;
        s.parse::<f32>().map_err(|_| ParseError::InvalidFloat)
    }

    fn parse_ident(&mut self) -> Result<NodeId, ParseError> {
        let start = self.pos;
        while self.pos < self.data.len() && (self.data[self.pos].is_ascii_alphanumeric()) {
            self.pos += 1;
        }
        let st = std::str::from_utf8(&self.data[start..self.pos])
            .map_err(|_| ParseError::InvalidIdent)?;

        let op = if st.eq_ignore_ascii_case("sin") {
            Op::Sin
        } else if st.eq_ignore_ascii_case("cos") {
            Op::Cos
        } else if st.eq_ignore_ascii_case("tan") {
            Op::Tan
        } else if st.eq_ignore_ascii_case("asin") {
            Op::ASin
        } else if st.eq_ignore_ascii_case("acos") {
            Op::ACos
        } else if st.eq_ignore_ascii_case("atan2") {
            Op::ATan2
        } else if st.eq_ignore_ascii_case("atan") {
            Op::ATan
        } else if st.eq_ignore_ascii_case("log") {
            Op::Log
        } else if st.eq_ignore_ascii_case("exp") {
            Op::Exp
        } else if st.eq_ignore_ascii_case("sqrt") {
            Op::Sqrt
        } else if st.eq_ignore_ascii_case("abs") {
            Op::Abs
        } else if st.eq_ignore_ascii_case("min") {
            Op::Min
        } else if st.eq_ignore_ascii_case("max") {
            Op::Max
        } else if st.eq_ignore_ascii_case("pow") {
            Op::Pow
        } else if st.eq_ignore_ascii_case("square") {
            Op::Square
        } else if st.eq_ignore_ascii_case("nanfill") {
            Op::NANFILL
        } else if st.eq_ignore_ascii_case("x") {
            Op::X
        } else if st.eq_ignore_ascii_case("y") {
            Op::Y
        } else if st.eq_ignore_ascii_case("z") {
            Op::Z
        } else {
            return Err(ParseError::InvalidIdent);
        };

        // variables and zero-arg ops
        match op {
            Op::X | Op::Y | Op::Z => {
                return Ok(self.dag.intern(Node { op, args: [0, 0] }));
            }
            _ => {}
        }

        // function call — expect '('
        self.skip_ws();
        if self.peek() != b'(' {
            eprintln!(
                "expected paren at pos={} byte={:?} ident was {:?}",
                self.pos,
                self.data.get(self.pos),
                st
            );
            return Err(ParseError::ExpectedParen);
        }
        self.pos += 1; // consume '('

        let arg0 = self.expr_bp(0)?;
        self.skip_ws();

        // two-arg functions
        let node = match op {
            Op::Min | Op::Max | Op::ATan2 | Op::Pow | Op::NANFILL => {
                if self.peek() != b',' {
                    return Err(ParseError::ExpectedComma);
                }
                self.pos += 1;
                let arg1 = self.expr_bp(0)?;
                self.skip_ws();
                Node {
                    op,
                    args: [arg0, arg1],
                }
            }
            _ => Node {
                op,
                args: [arg0, 0],
            },
        };

        if self.peek() != b')' {
            return Err(ParseError::UnclosedParen);
        }
        self.pos += 1; // consume ')'

        Ok(self.dag.intern(node))
    }

    fn parse_prefix(&mut self) -> Result<NodeId, ParseError> {
        self.skip_ws();
        match self.peek() {
            b'(' => {
                self.pos += 1;
                let node = self.expr_bp(0)?;
                self.skip_ws();
                if self.peek() != b')' {
                    return Err(ParseError::UnclosedParen);
                }
                self.pos += 1;
                Ok(node)
            }
            b'-' => {
                self.pos += 1;
                let operand = self.expr_bp(7)?;
                Ok(self.dag.intern(Node {
                    op: Op::Neg,
                    args: [operand, 0],
                }))
            }
            b'0'..=b'9' | b'.' => {
                let val = self.parse_float()?;
                let bits = val.to_bits();
                Ok(self.dag.intern(Node {
                    op: Op::Const,
                    args: [bits, 0],
                }))
            }
            b'a'..=b'z' | b'A'..=b'Z' => self.parse_ident(),
            _ => {
                eprintln!(
                    "unexpected byte at pos={} byte={:?}",
                    self.pos,
                    self.data.get(self.pos)
                );
                Err(ParseError::UnexpectedByte)
            }
        }
    }

    fn infix_bp(op: u8) -> Option<(u8, u8)> {
        match op {
            b'+' | b'-' => Some((1, 2)),
            b'*' | b'/' => Some((3, 4)),
            b'%' => Some((3, 4)),
            b'^' => Some((6, 5)), // right associative
            _ => None,
        }
    }

    fn infix_op(op: u8) -> Op {
        match op {
            b'+' => Op::Add,
            b'-' => Op::Sub,
            b'*' => Op::Mul,
            b'/' => Op::Div,
            b'%' => Op::Mod,
            b'^' => Op::Pow,
            _ => unreachable!(),
        }
    }

    fn expr_bp(&mut self, min_bp: u8) -> Result<NodeId, ParseError> {
        let mut lhs = self.parse_prefix()?;

        loop {
            self.skip_ws();
            let op_byte = self.peek();
            let (l_bp, r_bp) = match Self::infix_bp(op_byte) {
                Some(bp) => bp,
                None => break,
            };
            if l_bp < min_bp {
                break;
            }
            self.pos += 1;
            let rhs = self.expr_bp(r_bp)?;
            lhs = self.dag.intern(Node {
                op: Self::infix_op(op_byte),
                args: [lhs, rhs],
            });
        }

        Ok(lhs)
    }

    pub fn parse(&mut self) -> Result<NodeId, ParseError> {
        let id = self.expr_bp(0)?;
        self.skip_ws();
        if self.pos != self.data.len() {
            eprintln!(
                "trailing at pos={} byte={:?}",
                self.pos,
                self.data.get(self.pos)
            );

            return Err(ParseError::TrailingInput);
        }
        Ok(id)
    }
}

#[derive(Debug)]
pub enum ParseError {
    InvalidFloat,
    MultipleDecimalPoints,
    MultipleExponents,
    InvalidExponent,
    InvalidIdent,
    UnexpectedByte,
    UnclosedParen,
    ExpectedParen,
    ExpectedComma,
    TrailingInput,
}

pub struct DAG {
    pub nodes: Vec<Node>,
    pub interner: BTreeMap<Node, NodeId>,
}
impl DAG {
    pub fn new() -> Self {
        Self {
            nodes: vec![],
            interner: BTreeMap::new(),
        }
    }
    #[inline(always)]
    fn commutative(op: Op) -> bool {
        matches!(op, Op::Add | Op::Mul | Op::Min | Op::Max)
    }

    pub fn intern(&mut self, mut key: Node) -> NodeId {
        if Self::commutative(key.op) && key.args[0] > key.args[1] {
            key.args.swap(0, 1);
        }

        match self.interner.entry(key) {
            Entry::Occupied(e) => *e.get(),
            Entry::Vacant(e) => {
                let id = self.nodes.len() as NodeId;
                self.nodes.push(key);
                e.insert(id);
                id
            }
        }
    }
    pub fn generate_spirv(&self) -> Vec<u32> {
        let mut b = rspirv::dr::Builder::new();
        b.set_version(1, 6);
        let glsl = b.ext_inst_import("GLSL.std.450");
        b.capability(spirv::Capability::Shader);
        b.capability(spirv::Capability::VulkanMemoryModel);
        b.capability(spirv::Capability::Linkage);

        b.memory_model(spirv::AddressingModel::Logical, spirv::MemoryModel::Vulkan);
        let float = b.type_float(32, None);
        let bool = b.type_bool();
        let pointvec = b.type_vector(float, 3);
        let vf = b.type_function(float, vec![float, float, float]);
        let fn_begin = b
            .begin_function(float, None, spirv::FunctionControl::NONE, vf)
            .unwrap();
        b.decorate(
            fn_begin,
            spirv::Decoration::LinkageAttributes,
            [
                Operand::LiteralString("frep".into()),
                Operand::LinkageType(spirv::LinkageType::Export),
            ],
        );
        let x = b.function_parameter(float).unwrap();
        let y = b.function_parameter(float).unwrap();
        let z = b.function_parameter(float).unwrap();

        let mut values: Vec<Word> = vec![0; self.nodes.len()];
        let block = b.begin_block(None).unwrap();

        for (i, k) in self.nodes.iter().enumerate() {
            let id: u32 = match k.op {
                Op::Square => {
                    let cid = values[k.args[0] as usize];
                    b.f_mul(float, None, cid, cid).unwrap()
                }
                Op::Sqrt => {
                    let cid = values[k.args[0] as usize];
                    b.ext_inst(
                        float,
                        None,
                        glsl,
                        spirv::GlslStd450Op::Sqrt as u32,
                        vec![Operand::IdRef(cid as Word)],
                    )
                    .unwrap()
                }
                Op::Abs => {
                    let cid = values[k.args[0] as usize];
                    b.ext_inst(
                        float,
                        None,
                        glsl,
                        spirv::GlslStd450Op::FAbs as u32,
                        vec![Operand::IdRef(cid as Word)],
                    )
                    .unwrap()
                }
                Op::Neg => {
                    let cid = values[k.args[0] as usize];
                    b.f_negate(float, None, cid).unwrap()
                }
                Op::Sin => {
                    let cid = values[k.args[0] as usize];
                    b.ext_inst(
                        float,
                        None,
                        glsl,
                        GlslStd450Op::Sin as u32,
                        vec![Operand::IdRef(cid as Word)],
                    )
                    .unwrap()
                }
                Op::Cos => {
                    let cid = values[k.args[0] as usize];
                    b.ext_inst(
                        float,
                        None,
                        glsl,
                        GlslStd450Op::Cos as u32,
                        vec![Operand::IdRef(cid as Word)],
                    )
                    .unwrap()
                }
                Op::Tan => {
                    let cid = values[k.args[0] as usize];
                    b.ext_inst(
                        float,
                        None,
                        glsl,
                        GlslStd450Op::Tan as u32,
                        vec![Operand::IdRef(cid as Word)],
                    )
                    .unwrap()
                }
                Op::ASin => {
                    let cid = values[k.args[0] as usize];
                    b.ext_inst(
                        float,
                        None,
                        glsl,
                        GlslStd450Op::Asin as u32,
                        vec![Operand::IdRef(cid as Word)],
                    )
                    .unwrap()
                }
                Op::ACos => {
                    let cid = values[k.args[0] as usize];
                    b.ext_inst(
                        float,
                        None,
                        glsl,
                        GlslStd450Op::Acos as u32,
                        vec![Operand::IdRef(cid as Word)],
                    )
                    .unwrap()
                }
                Op::ATan => {
                    let cid = values[k.args[0] as usize];
                    b.ext_inst(
                        float,
                        None,
                        glsl,
                        GlslStd450Op::Atan as u32,
                        vec![Operand::IdRef(cid as Word)],
                    )
                    .unwrap()
                }
                Op::Log => {
                    let cid = values[k.args[0] as usize];
                    b.ext_inst(
                        float,
                        None,
                        glsl,
                        GlslStd450Op::Log as u32,
                        vec![Operand::IdRef(cid as Word)],
                    )
                    .unwrap()
                }
                Op::Exp => {
                    let cid = values[k.args[0] as usize];
                    b.ext_inst(
                        float,
                        None,
                        glsl,
                        GlslStd450Op::Exp as u32,
                        vec![Operand::IdRef(cid as Word)],
                    )
                    .unwrap()
                }
                Op::Add => {
                    let cid = values[k.args[0] as usize];
                    let cid2 = values[k.args[1] as usize];
                    b.f_add(float, None, cid, cid2).unwrap()
                }
                Op::Mul => {
                    let cid = values[k.args[0] as usize];
                    let cid2 = values[k.args[1] as usize];
                    b.f_mul(float, None, cid, cid2).unwrap()
                }
                Op::Min => {
                    let cid = values[k.args[0] as usize];
                    let cid2 = values[k.args[1] as usize];
                    b.ext_inst(
                        float,
                        None,
                        glsl,
                        GlslStd450Op::FMin as u32,
                        vec![Operand::IdRef(cid), Operand::IdRef(cid2)],
                    )
                    .unwrap()
                }
                Op::Max => {
                    let cid = values[k.args[0] as usize];
                    let cid2 = values[k.args[1] as usize];
                    b.ext_inst(
                        float,
                        None,
                        glsl,
                        GlslStd450Op::FMax as u32,
                        vec![Operand::IdRef(cid), Operand::IdRef(cid2)],
                    )
                    .unwrap()
                }
                Op::Sub => {
                    let cid = values[k.args[0] as usize];
                    let cid2 = values[k.args[1] as usize];
                    b.f_sub(float, None, cid, cid2).unwrap()
                }
                Op::Div => {
                    let cid = values[k.args[0] as usize];
                    let cid2 = values[k.args[1] as usize];
                    b.f_div(float, None, cid, cid2).unwrap()
                }
                Op::ATan2 => {
                    let cid = values[k.args[0] as usize];
                    let cid2 = values[k.args[1] as usize];
                    b.ext_inst(
                        float,
                        None,
                        glsl,
                        GlslStd450Op::Atan2 as u32,
                        vec![Operand::IdRef(cid), Operand::IdRef(cid2)],
                    )
                    .unwrap()
                }
                Op::Mod => {
                    let cid = values[k.args[0] as usize];
                    let cid2 = values[k.args[1] as usize];
                    b.f_mod(float, None, cid, cid2).unwrap()
                }
                Op::NANFILL => {
                    let cid = values[k.args[0] as usize];
                    let is_nan = b.is_nan(bool, None, cid).unwrap();

                    // result = isnan(x) ? fill : x
                    b.select(
                        float,
                        None,
                        is_nan,
                        values[k.args[1] as usize] as u32,
                        cid as u32,
                    )
                    .unwrap()
                }
                //Compare,
                //Recip,
                //Var, VAR WILL BE SIMULATED WITH CONST.
                Op::Const => b.constant_bit32(float, k.args[0] as u32),
                Op::Pow => {
                    let cid = values[k.args[0] as usize];
                    let cid2 = values[k.args[1] as usize];
                    b.ext_inst(
                        float,
                        None,
                        glsl,
                        GlslStd450Op::Pow as u32,
                        vec![Operand::IdRef(cid), Operand::IdRef(cid2)],
                    )
                    .unwrap()
                }
                Op::X => x,
                Op::Y => y,
                Op::Z => z,
            };
            values[i] = id;
        }
        b.ret_value(values[values.len() - 1]).unwrap();
        b.end_function().unwrap();
        let module = b.module();
        let code = module.assemble();
        return code;
    }
}
