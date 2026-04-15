use crate::DAG::spirv::Word;
use rspirv::{binary::Assemble, spirv};
use smallvec::SmallVec;
use std::collections::{BTreeMap, btree_map::Entry};

pub type NodeId = u64;
enum HashKey {
    Type(TypeKey),
    Const(ConstKey),
    Op(OpKey),
}
enum TypeKey {
    Float(u32),
    Int(u32, bool),
    Vector(u32, u32),
    Pointer(u32, u32),
    Function(u32, SmallVec<[Word; 4]>),
}
enum ConstKey {
    Float(u32, u64),
    Int(u32, u64),
}
struct OpKey {
    opcode: rspirv::spirv::Op,
    rtype: u32,
    ops: SmallVec<[u32; 4]>,
}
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
    Compare,
    Recip,
    //Var, VAR WILL BE SIMULATED WITH CONST.
    Const,
    Pow,
    NRoot,
    X,
    Y,
    Z,
    Extension,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Ord, PartialOrd)]
pub struct Node {
    pub op: Op,
    pub args: [NodeId; 2],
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
        b.capability(spirv::Capability::Shader);
        b.capability(spirv::Capability::Float64);
        b.memory_model(spirv::AddressingModel::Logical, spirv::MemoryModel::Vulkan);
        let float = b.type_float(32, None);
        let pointvec = b.type_vector(float, 3);
        let vf = b.type_function(float, vec![float, float, float]);
        let fn_begin = b
            .begin_function(float, None, spirv::FunctionControl::CONST, vf)
            .unwrap();
        let x = b.function_parameter(float).unwrap();
        let y = b.function_parameter(float).unwrap();
        let z = b.function_parameter(float).unwrap();
        let block = b.begin_block(None).unwrap();
        b.ret().unwrap();
        b.end_function().unwrap();
        println!("{float},{pointvec},{vf},{fn_begin},{x},{y},{z}, {block}");
        let module = b.module();
        let code = module.assemble();
        return code;
    }
}
/*
*
pub fn conv2spirv(&self) -> Vec<u32> {

let mut b = rspirv::dr::Builder::new();
let mut map = BTreeMap::new();
// The function header?
b.set_version(1, 6);
b.capability(spirv::Capability::Shader);
b.capability(spirv::Capability::Float64);
b.memory_model(spirv::AddressingModel::Logical, spirv::MemoryModel::Vulkan);
let float = b.type_float(32, None);
let pointvec = b.type_vector(float, 3);
let vf = b.type_function(float, vec![]);
let x = b.function_parameter(float).unwrap();
let y = b.function_parameter(float).unwrap();
let z = b.function_parameter(float).unwrap();
    let mut hm = HashMap::new();
    let mut hm2 = HashMap::new();

    let mut b = rspirv::dr::Builder::new();
    b.set_version(1, 6);
    b.capability(spirv::Capability::Shader);
    b.capability(spirv::Capability::Float64);
    b.memory_model(spirv::AddressingModel::Logical, spirv::MemoryModel::Vulkan);
    let float = b.type_float(32, None);
    let pointvec = b.type_vector(float, 3);
    let vf = b.type_function(float, vec![]);
    let x = b.function_parameter(float).unwrap();
    let y = b.function_parameter(float).unwrap();
    let z = b.function_parameter(float).unwrap();
    let f = b
        .begin_function(
            float,
            None,
            FunctionControl::INLINE | FunctionControl::CONST,
            vf,
        )
        .unwrap();
    b.begin_block(None).unwrap();
    for (k, _) in self.interner.iter() {
        match k.op {
            Op::Const => {
                if hm.get(&k.args[0]) != None {
                    continue;
                }
                let xx = b.constant_bit64(float, k.args[0]);
                hm.insert(k.args[0], xx);
                hm2.insert(xx, k.args[0]);
            }
            Op::Abs => {
                let arg = self.nodes[k.args[0] as usize];
                let v = hm2.get(arg);
            }
            _ => {}
        }
    }
    b.nop().unwrap();
    b.ret().unwrap();
    b.end_function().unwrap();
    b.entry_point(spirv::ExecutionModel::Vertex, f, "sdf", vec![]);
    let module = b.module();
    let code = module.assemble();
    code
}
*/
