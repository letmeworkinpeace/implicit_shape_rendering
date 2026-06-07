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
Designing a better API for SPIRV assembling.
wraps over rspirv, majorly to provide an ID.
All internal. Cuz theres no point in revealing that shit no?
*/
pub struct SpirvAsm{
    pub index:u32,
    pub initial_bound:u32,//TODO: ADD AND FIX THIS
    pub glslid:u32,
    pub fn_id:u32,
    pub float_id:u32,
    pub bool_id:u32,
    pub block:Block,
    pub module:Module,
}
// funcsig ="frep(f1;f1;f1;"   for frep.
impl SpirvAsm{
    pub fn new(mut module:  Module, func_sig:&str)->Self{
        // to find
        //glslang450, function id, types,
        let mut index: u32 = module.header.as_ref().unwrap().bound;
        let mut initial_bound=  module.header.as_ref().unwrap().bound;
        let glslid =module
            .ext_inst_imports
            .iter()
            .find_map(|inst| match &inst.operands[..] {
                [Operand::LiteralString(name)] if name == "GLSL.std.450" => inst.result_id,

                _ => None,
            })
            .unwrap_or_else(||unreachable!());
        let fn_id =  module
            .debug_names
            .iter()
            .find_map(|x| match &x.operands[..] {
                [Operand::IdRef(id), Operand::LiteralString(name)] if name == func_sig => {
                    Some(*id)
                }

                _ => None,
            })
            .unwrap_or_else(||unreachable!());
        let float_id = module
            .types_global_values
            .iter()
            .find(|inst| {
                inst.class.opcode == spirv::Op::TypeFloat &&
                matches!(inst.operands.as_slice(), [Operand::LiteralBit32(32)])
            })
            .unwrap()
            .result_id
            .unwrap();
        let bool_id =  module.types_global_values
            .iter().find(|inst| inst.class.opcode == spirv::Op::TypeBool )
            .map(|inst| inst.result_id.unwrap())
            .unwrap_or_else(|| {
                module.types_global_values.push(Instruction::new(
                    spirv::Op::TypeBool,
                    None,
                    Some(index),
                    vec![],
                ));
                let id = index;
                index+=1;
                id
            });

        let mut blk= Block::new();

        blk
            .instructions
            .push(Instruction::new(spirv::Op::Label, None, Some(index), vec![]));
        index += 1;
        SpirvAsm{
            index,glslid,fn_id,
            module,float_id,bool_id,
            block:blk,initial_bound
        }
    }
    pub fn get_id(&mut self)->u32{/*self.index+=1;*/ return self.index;}
    pub fn set_parameter(&mut self,index:usize,)->u32{
        let func =  self.module
            .functions
            .iter_mut()
            .find(|x| x.def_id() == Some(self.fn_id))
            .unwrap();
        assert!(func.parameters.len()>index);
        self.index+=1;
        self.block.instructions.push(Instruction::new(
            spirv::Op::Load,
            Some(self.float_id),
            Some(self.index),
            vec![Operand::IdRef(func.parameters[index].result_id.unwrap())],
        ));
        self.index
    }// need to provide cid cid2 as args.
    pub fn add_instruction(&mut self, op:spirv::Op, operands:Vec<Operand>)/*->u32*/{

        self.index+=1;
        self.block.instructions.push(Instruction::new(
            op,
            Some(self.float_id),
            Some(self.index),
            operands,
        ));
        /*self.index*/
    }
    pub fn add_bool_instruction(&mut self, op:spirv::Op, operands:Vec<Operand>)/*->u32*/{

        self.index+=1;
        self.block.instructions.push(Instruction::new(
            op,
            Some(self.bool_id),
            Some(self.index),
            operands,
        ));
        /*self.index*/
    }
    pub fn add_constant(&mut self, val:u32)/*->u32*/{
        self.index += 1;
        self.module.types_global_values.push(Instruction::new(
            spirv::Op::Constant,
            Some(self.float_id),
            Some(self.index),
            vec![Operand::LiteralBit32(val)],
        ));

    }
    pub fn add_glsl_instruction(&mut self, op:GlslStd450Op, mut operands:Vec<Operand>)/*->u32*/{

        self.index+=1;
        let mut  ops=vec![Operand::IdRef(self.glslid),Operand::LiteralExtInstInteger(op as u32),];
        ops.append(&mut operands);
        self.block.instructions.push(Instruction::new(
            spirv::Op::ExtInst,
            Some(self.float_id),
            Some(self.index),
            ops,
        ));
    }
    pub fn finish(&mut self, final_val:u32, max:u32){
        self.block.instructions.push(Instruction::new(
                    spirv::Op::ReturnValue,
                    None,
                    None,
                    vec![Operand::IdRef(final_val as u32)],
                ));
        let block = std::mem::take(&mut self.block);

        let mut func =  self.module
            .functions
            .iter_mut()
            .find(|x| x.def_id() == Some(self.fn_id))
            .unwrap();
        func.blocks.clear();
        func.blocks.push(block);
        self.module.header.as_mut().unwrap().bound = max+1;//values.iter().max().unwrap() + 1;
    }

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

    pub fn inject_spirv(&self,  spv:&mut SpirvAsm) /*-> Module*/
    {
       /* let glsl450_id = md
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
        id += 1;*/
        let x = spv.set_parameter(0);
        let y = spv.set_parameter(1);
        let z=spv.set_parameter(2);
        let mut values: Vec<Word> = vec![0; self.nodes.len()];// will be user?
        let offset = 0;// will be user? offset is useless.
        for (i, k) in self.nodes.iter().enumerate() {
            /*id =*/ match k.op {
                Op::Square => {
                    //This entire pattern needs to go.
                    let cid = values[k.args[0] as usize];
                    //dbg!(cid);
                    /*
                    spv.block.instructions.push(Instruction::new(
                        spirv::Op::FMul,
                        Some(spv.float_id),
                        Some(spv.index),
                        vec![Operand::IdRef(cid as Word), Operand::IdRef(cid as Word)],
                    ));
                    spv.index=1;*/

                    spv.add_instruction(spirv::Op::FMul, vec![Operand::IdRef(cid as Word), Operand::IdRef(cid as Word)]);
                }
                Op::Sqrt => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    /*id += 1;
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
                    id;*/
                    spv.add_glsl_instruction(GlslStd450Op::Sqrt,vec![Operand::IdRef(cid as Word)]);

                }
                Op::Abs => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    /*id += 1;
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
                    id*/
                    spv.add_glsl_instruction(GlslStd450Op::FAbs,vec![Operand::IdRef(cid as Word)]);

                }
                Op::Neg => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    /*id += 1;
                    block.instructions.push(Instruction::new(
                        spirv::Op::FNegate,
                        Some(float),
                        Some(id),
                        vec![Operand::IdRef(cid as Word)],
                    ));
                    id*/
                    spv.add_instruction(spirv::Op::FNegate, vec![Operand::IdRef(cid as Word)]);

                }
                Op::Sin => {

                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    /*id += 1;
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
                    id*/
                    spv.add_glsl_instruction(GlslStd450Op::Sin,vec![Operand::IdRef(cid as Word)]);
                }
                Op::Cos => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    /*id += 1;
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
                    id*/
                    spv.add_glsl_instruction(GlslStd450Op::Cos,vec![Operand::IdRef(cid as Word)]);
                }
                Op::Tan => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    /*id += 1;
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
                    id*/
                    spv.add_glsl_instruction(GlslStd450Op::Tan,vec![Operand::IdRef(cid as Word)]);
                }
                Op::ASin => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    /*id += 1;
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
                    id*/
                    spv.add_glsl_instruction(GlslStd450Op::Asin,vec![Operand::IdRef(cid as Word)]);
                }
                Op::ACos => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    /*id += 1;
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
                    id*/
                    spv.add_glsl_instruction(GlslStd450Op::Acos,vec![Operand::IdRef(cid as Word)]);
                }
                Op::ATan => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    /*id += 1;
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
                    id*/
                    spv.add_glsl_instruction(GlslStd450Op::Atan,vec![Operand::IdRef(cid as Word)]);
                }
                Op::Log => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    /*id += 1;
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
                    id*/
                    spv.add_glsl_instruction(GlslStd450Op::Log,vec![Operand::IdRef(cid as Word)]);
                }
                Op::Exp => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    /*id += 1;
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
                    id*/
                    spv.add_glsl_instruction(GlslStd450Op::Exp,vec![Operand::IdRef(cid as Word)]);
                }
                Op::Add => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    let cid2 = values[k.args[1] as usize] + offset;
                    //dbg!(cid2);

                   /* id += 1;
                    block.instructions.push(Instruction::new(
                        spirv::Op::FAdd,
                        Some(float),
                        Some(id),
                        vec![Operand::IdRef(cid as Word), Operand::IdRef(cid2 as Word)],
                    ));
                    id*/
                    spv.add_instruction(spirv::Op::FAdd, vec![Operand::IdRef(cid as Word),Operand::IdRef(cid2 as Word)]);

                }
                Op::Mul => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    let cid2 = values[k.args[1] as usize] + offset;
                    //dbg!(cid2);

                    /*id += 1;
                    block.instructions.push(Instruction::new(
                        spirv::Op::FMul,
                        Some(float),
                        Some(id),
                        vec![Operand::IdRef(cid as Word), Operand::IdRef(cid2 as Word)],
                    ));
                    id*/
                    spv.add_instruction(spirv::Op::FMul, vec![Operand::IdRef(cid as Word),Operand::IdRef(cid2 as Word)]);
                }
                Op::Min => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    let cid2 = values[k.args[1] as usize] + offset;
                    //dbg!(cid2);

                    /*id += 1;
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
                    id*/
                    spv.add_glsl_instruction(GlslStd450Op::FMin,vec![Operand::IdRef(cid as Word),Operand::IdRef(cid2 as Word)]);

                }
                Op::Max => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    let cid2 = values[k.args[1] as usize] + offset;
                    //dbg!(cid2);
                    /*id += 1;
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
                    id*/
                    spv.add_glsl_instruction(GlslStd450Op::FMax,vec![Operand::IdRef(cid as Word),Operand::IdRef(cid2 as Word)]);
                }
                Op::Sub => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    let cid2 = values[k.args[1] as usize] + offset;
                    //dbg!(cid2);
                    /*id += 1;
                    block.instructions.push(Instruction::new(
                        spirv::Op::FSub,
                        Some(float),
                        Some(id),
                        vec![Operand::IdRef(cid as Word), Operand::IdRef(cid2 as Word)],
                    ));
                    id*/
                    spv.add_instruction(spirv::Op::FSub, vec![Operand::IdRef(cid as Word),Operand::IdRef(cid2 as Word)]);

                }
                Op::Div => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    let cid2 = values[k.args[1] as usize] + offset;
                    //dbg!(cid2);
                    /*id += 1;
                    block.instructions.push(Instruction::new(
                        spirv::Op::FDiv,
                        Some(float),
                        Some(id),
                        vec![Operand::IdRef(cid as Word), Operand::IdRef(cid2 as Word)],
                    ));
                    id*/
                    spv.add_instruction(spirv::Op::FDiv, vec![Operand::IdRef(cid as Word),Operand::IdRef(cid2 as Word)]);

                }
                Op::ATan2 => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    let cid2 = values[k.args[1] as usize] + offset;
                    //dbg!(cid2);

                   /* id += 1;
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
                    id*/
                    spv.add_glsl_instruction(GlslStd450Op::Atan2,vec![Operand::IdRef(cid as Word),Operand::IdRef(cid2 as Word)]);

                }
                Op::Mod => {
                    let cid = values[k.args[0] as usize] + offset;
                    let cid2 = values[k.args[1] as usize] + offset;
                    //dbg!(cid);
                   /* id += 1;
                    //dbg!(cid2);
                    block.instructions.push(Instruction::new(
                        spirv::Op::FMod,
                        Some(float),
                        Some(id),
                        vec![Operand::IdRef(cid as Word), Operand::IdRef(cid2 as Word)],
                    ));
                    id*/
                    spv.add_instruction(spirv::Op::FMod, vec![Operand::IdRef(cid as Word),Operand::IdRef(cid2 as Word)]);

                }
                Op::NANFILL => {
                    let cid = values[k.args[0] as usize] + offset;
                    //dbg!(cid);
                    /*id += 1;

                    block.instructions.push(Instruction::new(
                        spirv::Op::IsNan,
                        Some(bool),
                        Some(id),
                        vec![Operand::IdRef(cid as Word)],
                    ));*/
                    spv.add_bool_instruction(spirv::Op::IsNan, vec![Operand::IdRef(cid as Word)]);
                    let lid = spv.index;
                    /*id += 1;
                    block.instructions.push(Instruction::new(
                        spirv::Op::Select,
                        Some(float),
                        Some(id),
                        vec![
                            Operand::IdRef(lid as Word),
                            Operand::IdRef(values[k.args[1] as usize] + offset as Word),
                            Operand::IdRef(cid as Word),
                        ],
                    ));*/
                    spv.add_instruction(spirv::Op::Select, vec![Operand::IdRef(lid as Word),Operand::IdRef(values[k.args[1] as usize]  as Word),Operand::IdRef(cid as Word)]);

                    //dbg!(values[k.args[1] as usize] + offset);

                    //id
                }
                //Compare,
                //Recip,
                //Var, VAR WILL BE SIMULATED WITH CONST.
                Op::Const => {
                    /*id += 1;
                    md.types_global_values.push(Instruction::new(
                        spirv::Op::Constant,
                        Some(float),
                        Some(id),
                        vec![Operand::LiteralBit32(k.args[0])],
                    ));
                    //dbg!(k.args[1] + offset);
                    id*/
                    spv.add_constant(k.args[0]);
                }, //b.constant_bit32(float, k.args[0] + offset as u32),
                Op::Pow => {
                    let cid = values[k.args[0] as usize] + offset;
                    let cid2 = values[k.args[1] as usize] + offset;
                    //dbg!(cid);
                    /*id += 1;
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
                    id*/
                    spv.add_glsl_instruction(GlslStd450Op::Pow,vec![Operand::IdRef(cid as Word),Operand::IdRef(cid2 as Word)]);

                },
                _=>{},
            } /*as u32*/;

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
                    values[i] = spv.index;
                    //println!(
                    //    "{:?}, thus value[{}] should be :{} is {}",
                    //    k.op, i, id, values[i]
                    //);
                }
            }
            if spv.block.instructions.len() > 0 {
                //println!(
                //    "The instruction added : {}",
                //    block.instructions[block.instructions.len() - 1].disassemble()
                //);
            }
            //dbg!(&values);

            //values[i] = id;
        }
        //dbg!(&values);
        /*spv.block.instructions.push(Instruction::new(
            spirv::Op::ReturnValue,
            None,
            None,
            vec![Operand::IdRef((values[values.len() - 1]) as u32)],
        ));*/
        //spv.finish();


        spv.finish(values[values.len() - 1] as u32, values.iter().max().unwrap()+1);
        //func.blocks.push(block);
        //md.header.as_mut().unwrap().bound = values.iter().max().unwrap() + 1;
        // return md;
    }
}
