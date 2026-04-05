use spirv_headers::Op;
pub type Word = u32;


#[repr(u32)]
#[derive(Clone, Copy)]
pub enum Version {
    V1_0 = (1 << 16),
    V1_1 = (1 << 16) | (1 << 8),
    V1_2 = (1 << 16) | (2 << 8),
    V1_3 = (1 << 16) | (3 << 8),
    V1_4 = (1 << 16) | (4 << 8),
    V1_5 = (1 << 16) | (5 << 8),
    V1_6 = (1 << 16) | (6 << 8),
}

pub struct Spirv {
    pub data: Vec<Word>,
    next_id: Word,
}


impl Spirv {
    pub fn new(version: Version) -> Self {
        let mut data = Vec::with_capacity(128);

        data.push(0x0723_0203);          // magic
        data.push(version as u32);       // version
        data.push(0);                    // generator
        data.push(1);                    // bound (temporary)
        data.push(0);                    // reserved

        Self {
            data,
            next_id: 1,
        }
    }
    #[inline(always)]
    pub fn id(&mut self) -> Word {
        let id = self.next_id;
        self.next_id += 1;
        id
    }
    #[inline(always)]
    pub fn op(op: Op, wc: u16) -> Word {
        ((wc as u32) << 16) | (op as u32)
    }
    pub fn emit(&mut self, op: u16, operands: &[Word]) {
        let wc = 1 + operands.len() as u16;
        self.data.push(Self::op(op, wc));
        self.data.extend_from_slice(operands);
    }
    pub fn finish(mut self) -> Vec<Word> {
        self.data[3] = self.next_id; // bound = max_id + 1
        self.data
    }
}
