use std::{fs::File, io::Write, path::Path};

use rspirv::binary::{Assemble, Disassemble};

use crate::DAG::Parser;

mod DAG;
mod vulkan;
fn main() {
    let mut parser = Parser::new(
        "nanfill(sin(x) + cos(y) + tan(z) + asin(x) + acos(y) + atan(z) + atan2(sin(x), cos(y)) + log(abs(x) + 1.0) + exp(y) + sqrt(abs(z) + 1.0) + square(x) + square(y) + square(z) + min(sin(x), cos(y)) + max(cos(y), tan(z)) + min(square(x), square(y)) + max(square(y), square(z)) + pow(abs(x) + 1.0, 2.0) + pow(abs(y) + 1.0, 3.0) + pow(abs(z) + 1.0, 0.5) + x * y + y * z + x * z + x * y * z + x / (abs(y) + 1.0) + y / (abs(z) + 1.0) + z / (abs(x) + 1.0) + x % 0.5 + y % 0.3 + z % 0.7 + -x + -y + -z + -(sin(x)) + -(cos(y)) + -(tan(z)) + sin(x + y) + cos(y + z) + tan(x + z) + sin(x * y) + cos(y * z) + log(abs(sin(x)) + 1.0) + exp(cos(y)) + sqrt(abs(tan(z)) + 1.0) + sin(square(x)) + cos(square(y)) + tan(square(z)) + pow(abs(sin(x)) + 1.0, 2.0) + min(sin(x + y), cos(y + z)) + max(tan(x + z), sin(x * y)) + atan2(sin(x + y), cos(y + z)) + nanfill(log(abs(x - y) + 1.0), 0.0) + nanfill(sqrt(abs(y - z) + 1.0), 0.0) + nanfill(pow(abs(sin(x)), 0.5), 0.0), 0.0)",
    );
    let _root = parser.parse().unwrap();
    let s = parser.dag.generate_spirv();

    for x in &s {
        print!("0x{:x} ", x);
    }

    let mut loader = rspirv::dr::Loader::new();
    rspirv::binary::parse_words(&s, &mut loader).unwrap();
    let module = loader.module();
    let mut f = File::create(Path::new("parserspv.spv")).unwrap();
    let mut words = module.assemble();
    let bytes: Vec<u8> = unsafe {
        let ptr = words.as_mut_ptr() as *mut u8;
        let len = words.len() * 4;
        let cap = words.capacity() * 4;
        std::mem::forget(words);
        Vec::from_raw_parts(ptr, len, cap)
    };
    f.write(&bytes[0..]).unwrap();
    println!("{}", module.disassemble());
}
