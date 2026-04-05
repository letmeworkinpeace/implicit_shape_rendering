use std::collections::HashMap;
use std::collections::hash_map::Entry;
pub type NodeId = u64;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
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
    Var,
    Const,
    Pow,
    NRoot,
    X,
    Y,
    Z,
    Extension,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Node {
    pub op: Op,
    pub args: [NodeId; 2],
}
pub struct DAG {
    pub nodes: Vec<Node>,
    pub interner: HashMap<Node, NodeId>,
}
impl DAG {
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
}
