use rspirv::binary::Disassemble;

mod DAG;
fn main() {
    println!("Hello, world!");
    let dag = DAG::DAG::new();
    let d = dag.generate_spirv();
    for x in &d {
        print!("0x{:x} ", x);
    }
    let mut loader = rspirv::dr::Loader::new();
    rspirv::binary::parse_words(&d, &mut loader).unwrap();
    let module = loader.module();
    println!("{}", module.disassemble());
}
