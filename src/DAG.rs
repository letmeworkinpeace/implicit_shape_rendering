use rspirv::binary::Disassemble;
use rspirv::dr::{Block, Function, Instruction, Module};
use rspirv::spirv::Word;
use rspirv::{
    binary::Assemble,
    dr::Operand,
    spirv::{self, GlslStd450Op},
};
use std::collections::{BTreeMap, btree_map::Entry};

pub type NodeId = u32;
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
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

#[derive(Clone, Copy, PartialEq, Eq, Hash, Ord, PartialOrd, Debug)]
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
            } else if (b == b'+' || b == b'-') && (!seen_e && seen_esign) {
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
            //e//println!(
            //    "expected paren at pos={} byte={:?} ident was {:?}",
            //    self.pos,
            //    self.data.get(self.pos),
            //    st
            //);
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
                //e//println!(
                //    "unexpected byte at pos={} byte={:?}",
                //    self.pos,
                //   self.data.get(self.pos)
                //);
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
            //println!(
            //    "trailing at pos={} byte={:?}",
            //    self.pos,
            //    self.data.get(self.pos)
            //);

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
/*
 * Design, We will take a function from the parser thingy and add our own shit.
 * 1 -  Recompute is not a big issue
 * 2 - I thing we can just accomplish that by taking more than the highest valued id. lets take highest value and add that by idk..3;
 * 3 - 3? teen tigada kaam bigada
 * 4 - After that we proceed normally and doing computation multiple times is a cost we accept and a thing that is too rare to optimize for.
 */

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
    /*
     *
     * TODO:
     *  - Add ways to add typebool type as it wont be present as not needed, probably.
     *  - Debug and fix NANFILL.
     *  - Fix Constant
     *  - Fix the bound value.
     *  - Write true static shader, Get most values at compile time  if possible. Use macros if required.
     */

    pub fn inject_spirv(&self, md: &mut Module) /*-> Module*/
    {
        let glsl450_id = md
            .ext_inst_imports
            .iter()
            .find_map(|inst| match &inst.operands[..] {
                [Operand::LiteralString(name)] if name == "GLSL.std.450" => inst.result_id,

                _ => None,
            })
            .expect("missing GLSL.std.450 import");
        let fid = md
            .debug_names
            .iter()
            .find_map(|x| match &x.operands[..] {
                [Operand::IdRef(id), Operand::LiteralString(name)] if name == "frep(f1;f1;f1;" => {
                    Some(*id)
                }

                _ => None,
            })
            .expect("missing frep");
        let func = md
            .functions
            .iter_mut()
            .find(|x| x.def_id() == Some(fid))
            .unwrap();

        let mut id: u32 = md.header.as_ref().unwrap().bound; //offset;

        let float = md
            .types_global_values
            .iter()
            .find(|inst| {
                if inst.class.opcode != spirv::Op::TypeFloat {}
                matches!(inst.operands.as_slice(), [Operand::LiteralBit32(32)])
            })
            .unwrap()
            .result_id
            .unwrap();
        md.types_global_values.push(Instruction::new(
            spirv::Op::TypeBool,
            None,
            Some(id),
            vec![],
        ));
        let bool = id;
        id += 1;
        func.blocks.clear();
        let mut block = Block::new();

        block
            .instructions
            .push(Instruction::new(spirv::Op::Label, None, Some(id), vec![]));
        id += 1;

        let x = {
            block.instructions.push(Instruction::new(
                spirv::Op::Load,
                Some(float),
                Some(id),
                vec![Operand::IdRef(func.parameters[0].result_id.unwrap())],
            ));
            id
        };
        id += 1;

        let y = {
            block.instructions.push(Instruction::new(
                spirv::Op::Load,
                Some(float),
                Some(id),
                vec![Operand::IdRef(func.parameters[1].result_id.unwrap())],
            ));
            id
        };
        id += 1;
        let z = {
            block.instructions.push(Instruction::new(
                spirv::Op::Load,
                Some(float),
                Some(id),
                vec![Operand::IdRef(func.parameters[2].result_id.unwrap())],
            ));
            id
        };
        id += 1;
        let mut values: Vec<Word> = vec![0; self.nodes.len()];
        let offset = 0; //md.header.as_ref().unwrap().bound;
        //let mut id: u32 = md.header.as_ref().unwrap().bound; //offset;
        //dbg!(offset);
        //dbg!(id);

        for (i, k) in self.nodes.iter().enumerate() {
            //println!("----------");
            //dbg!(i);
            //dbg!(k);
            //dbg!(id);
            id = match k.op {
                Op::Square => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    id += 1;
                    block.instructions.push(Instruction::new(
                        spirv::Op::FMul,
                        Some(float),
                        Some(id),
                        vec![Operand::IdRef(cid as Word), Operand::IdRef(cid as Word)],
                    ));
                    id
                    //                   b.f_mul(float, None, cid, cid).unwrap()
                }
                Op::Sqrt => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    id += 1;
                    block.instructions.push(Instruction::new(
                        spirv::Op::ExtInst,
                        Some(float),
                        Some(id),
                        vec![
                            Operand::IdRef(glsl450_id),
                            Operand::LiteralExtInstInteger(spirv::GlslStd450Op::Sqrt as u32),
                            Operand::IdRef(cid as Word),
                        ],
                    ));
                    id
                }
                Op::Abs => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    id += 1;
                    block.instructions.push(Instruction::new(
                        spirv::Op::ExtInst,
                        Some(float),
                        Some(id),
                        vec![
                            Operand::IdRef(glsl450_id),
                            Operand::LiteralExtInstInteger(spirv::GlslStd450Op::FAbs as u32),
                            Operand::IdRef(cid as Word),
                        ],
                    ));
                    id
                }
                Op::Neg => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    id += 1;
                    block.instructions.push(Instruction::new(
                        spirv::Op::FNegate,
                        Some(float),
                        Some(id),
                        vec![Operand::IdRef(cid as Word)],
                    ));
                    id
                }
                Op::Sin => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    id += 1;
                    block.instructions.push(Instruction::new(
                        spirv::Op::ExtInst,
                        Some(float),
                        Some(id),
                        vec![
                            Operand::IdRef(glsl450_id),
                            Operand::LiteralExtInstInteger(spirv::GlslStd450Op::Sin as u32),
                            Operand::IdRef(cid as Word),
                        ],
                    ));
                    id
                }
                Op::Cos => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    id += 1;
                    block.instructions.push(Instruction::new(
                        spirv::Op::ExtInst,
                        Some(float),
                        Some(id),
                        vec![
                            Operand::IdRef(glsl450_id),
                            Operand::LiteralExtInstInteger(spirv::GlslStd450Op::Cos as u32),
                            Operand::IdRef(cid as Word),
                        ],
                    ));
                    id
                }
                Op::Tan => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    id += 1;
                    block.instructions.push(Instruction::new(
                        spirv::Op::ExtInst,
                        Some(float),
                        Some(id),
                        vec![
                            Operand::IdRef(glsl450_id),
                            Operand::LiteralExtInstInteger(spirv::GlslStd450Op::Tan as u32),
                            Operand::IdRef(cid as Word),
                        ],
                    ));
                    id
                }
                Op::ASin => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    id += 1;
                    block.instructions.push(Instruction::new(
                        spirv::Op::ExtInst,
                        Some(float),
                        Some(id),
                        vec![
                            Operand::IdRef(glsl450_id),
                            Operand::LiteralExtInstInteger(spirv::GlslStd450Op::Asin as u32),
                            Operand::IdRef(cid as Word),
                        ],
                    ));
                    id
                }
                Op::ACos => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    id += 1;
                    block.instructions.push(Instruction::new(
                        spirv::Op::ExtInst,
                        Some(float),
                        Some(id),
                        vec![
                            Operand::IdRef(glsl450_id),
                            Operand::LiteralExtInstInteger(spirv::GlslStd450Op::Acos as u32),
                            Operand::IdRef(cid as Word),
                        ],
                    ));
                    id
                }
                Op::ATan => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    id += 1;
                    block.instructions.push(Instruction::new(
                        spirv::Op::ExtInst,
                        Some(float),
                        Some(id),
                        vec![
                            Operand::IdRef(glsl450_id),
                            Operand::LiteralExtInstInteger(spirv::GlslStd450Op::Atan as u32),
                            Operand::IdRef(cid as Word),
                        ],
                    ));
                    id
                }
                Op::Log => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    id += 1;
                    block.instructions.push(Instruction::new(
                        spirv::Op::ExtInst,
                        Some(float),
                        Some(id),
                        vec![
                            Operand::IdRef(glsl450_id),
                            Operand::LiteralExtInstInteger(spirv::GlslStd450Op::Log as u32),
                            Operand::IdRef(cid as Word),
                        ],
                    ));
                    id
                }
                Op::Exp => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    id += 1;
                    block.instructions.push(Instruction::new(
                        spirv::Op::ExtInst,
                        Some(float),
                        Some(id),
                        vec![
                            Operand::IdRef(glsl450_id),
                            Operand::LiteralExtInstInteger(spirv::GlslStd450Op::Exp as u32),
                            Operand::IdRef(cid as Word),
                        ],
                    ));
                    id
                }
                Op::Add => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    let cid2 = values[k.args[1] as usize] + offset;
                    //dbg!(cid2);

                    id += 1;
                    block.instructions.push(Instruction::new(
                        spirv::Op::FAdd,
                        Some(float),
                        Some(id),
                        vec![Operand::IdRef(cid as Word), Operand::IdRef(cid2 as Word)],
                    ));
                    id
                }
                Op::Mul => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    let cid2 = values[k.args[1] as usize] + offset;
                    //dbg!(cid2);

                    id += 1;
                    block.instructions.push(Instruction::new(
                        spirv::Op::FMul,
                        Some(float),
                        Some(id),
                        vec![Operand::IdRef(cid as Word), Operand::IdRef(cid2 as Word)],
                    ));
                    id
                }
                Op::Min => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    let cid2 = values[k.args[1] as usize] + offset;
                    //dbg!(cid2);

                    id += 1;
                    block.instructions.push(Instruction::new(
                        spirv::Op::ExtInst,
                        Some(float),
                        Some(id),
                        vec![
                            Operand::IdRef(glsl450_id),
                            Operand::LiteralExtInstInteger(spirv::GlslStd450Op::FMin as u32),
                            Operand::IdRef(cid as Word),
                            Operand::IdRef(cid2 as Word),
                        ],
                    ));
                    id
                }
                Op::Max => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    let cid2 = values[k.args[1] as usize] + offset;
                    //dbg!(cid2);
                    id += 1;
                    block.instructions.push(Instruction::new(
                        spirv::Op::ExtInst,
                        Some(float),
                        Some(id),
                        vec![
                            Operand::IdRef(glsl450_id),
                            Operand::LiteralExtInstInteger(spirv::GlslStd450Op::FMax as u32),
                            Operand::IdRef(cid as Word),
                            Operand::IdRef(cid2 as Word),
                        ],
                    ));
                    id
                }
                Op::Sub => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    let cid2 = values[k.args[1] as usize] + offset;
                    //dbg!(cid2);
                    id += 1;
                    block.instructions.push(Instruction::new(
                        spirv::Op::FSub,
                        Some(float),
                        Some(id),
                        vec![Operand::IdRef(cid as Word), Operand::IdRef(cid2 as Word)],
                    ));
                    id
                }
                Op::Div => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    let cid2 = values[k.args[1] as usize] + offset;
                    //dbg!(cid2);
                    id += 1;
                    block.instructions.push(Instruction::new(
                        spirv::Op::FDiv,
                        Some(float),
                        Some(id),
                        vec![Operand::IdRef(cid as Word), Operand::IdRef(cid2 as Word)],
                    ));
                    id
                }
                Op::ATan2 => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    let cid2 = values[k.args[1] as usize] + offset;
                    //dbg!(cid2);

                    id += 1;
                    block.instructions.push(Instruction::new(
                        spirv::Op::ExtInst,
                        Some(float),
                        Some(id),
                        vec![
                            Operand::IdRef(glsl450_id),
                            Operand::LiteralExtInstInteger(spirv::GlslStd450Op::Atan2 as u32),
                            Operand::IdRef(cid as Word),
                            Operand::IdRef(cid2 as Word),
                        ],
                    ));
                    id
                }
                Op::Mod => {
                    let cid = values[k.args[0] as usize] + offset;
                    let cid2 = values[k.args[1] as usize] + offset;
                    //dbg!(cid);
                    id += 1;
                    //dbg!(cid2);
                    block.instructions.push(Instruction::new(
                        spirv::Op::FMod,
                        Some(float),
                        Some(id),
                        vec![Operand::IdRef(cid as Word), Operand::IdRef(cid2 as Word)],
                    ));
                    id
                }
                Op::NANFILL => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    id += 1;

                    block.instructions.push(Instruction::new(
                        spirv::Op::IsNan,
                        Some(bool),
                        Some(id),
                        vec![Operand::IdRef(cid as Word)],
                    ));
                    let lid = id;
                    id += 1;
                    block.instructions.push(Instruction::new(
                        spirv::Op::Select,
                        Some(float),
                        Some(id),
                        vec![
                            Operand::IdRef(lid as Word),
                            Operand::IdRef(values[k.args[1] as usize] + offset as Word),
                            Operand::IdRef(cid as Word),
                        ],
                    ));
                    //dbg!(values[k.args[1] as usize] + offset);

                    id
                }
                //Compare,
                //Recip,
                //Var, VAR WILL BE SIMULATED WITH CONST.
                Op::Const => {
                    id += 1;
                    md.types_global_values.push(Instruction::new(
                        spirv::Op::Constant,
                        Some(float),
                        Some(id),
                        vec![Operand::LiteralBit32(k.args[0])],
                    ));
                    //dbg!(k.args[1] + offset);
                    id
                } //b.constant_bit32(float, k.args[0] + offset as u32),
                Op::Pow => {
                    let cid = values[k.args[0] as usize] + offset;
                    let cid2 = values[k.args[1] as usize] + offset;
                    //dbg!(cid);
                    id += 1;
                    //dbg!(cid2);
                    block.instructions.push(Instruction::new(
                        spirv::Op::ExtInst,
                        Some(float),
                        Some(id),
                        vec![
                            Operand::IdRef(glsl450_id),
                            Operand::LiteralExtInstInteger(spirv::GlslStd450Op::Pow as u32),
                            Operand::IdRef(cid as Word),
                            Operand::IdRef(cid2 as Word),
                        ],
                    ));
                    id
                }
                Op::X => id,
                Op::Y => id,
                Op::Z => id,
            } as u32;

            match k.op {
                Op::X => {
                    values[i] = x;
                    //println!("X, thus value[{}] should be:{}, is {}", i, x, values[i]);
                }
                Op::Y => {
                    values[i] = y;
                    //println!("Y, thus value[{}] should be :{} is {}", i, y, values[i]);
                }
                Op::Z => {
                    values[i] = z;
                    //println!("Z, thus value[{}] should be :{} is {}", i, z, values[i]);
                }
                _ => {
                    values[i] = id;
                    //println!(
                    //    "{:?}, thus value[{}] should be :{} is {}",
                    //    k.op, i, id, values[i]
                    //);
                }
            }
            if block.instructions.len() > 0 {
                //println!(
                //    "The instruction added : {}",
                //    block.instructions[block.instructions.len() - 1].disassemble()
                //);
            }
            //dbg!(&values);

            //values[i] = id;
        }
        //dbg!(&values);
        block.instructions.push(Instruction::new(
            spirv::Op::ReturnValue,
            None,
            None,
            vec![Operand::IdRef((values[values.len() - 1]) as u32)],
        ));
        func.blocks.push(block);
        md.header.as_mut().unwrap().bound = values.iter().max().unwrap() + 1;
        // return md;
    }
}
