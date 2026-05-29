use shaderc::{Compiler, ShaderKind};

pub fn shader2spirv(data: &str, kind: ShaderKind) -> Vec<u32> {
    let mut compiler = Compiler::new().unwrap();
    let mut options = shaderc::CompileOptions::new().unwrap();
    options.set_optimization_level(shaderc::OptimizationLevel::Performance);

    options.set_target_env(
        shaderc::TargetEnv::Vulkan,
        shaderc::EnvVersion::Vulkan1_4 as u32,
    );
    match kind {
        ShaderKind::Fragment => {
            let spirv = compiler
                .compile_into_spirv(data, kind, "shader.frag", "main", None)
                .unwrap();
            let words: &[u32] = spirv.as_binary();
            return words.to_vec();
        }
        ShaderKind::Fragment => {
            let spirv = compiler
                .compile_into_spirv(data, kind, "shader.vert", "main", None)
                .unwrap();
            let words: &[u32] = spirv.as_binary();
            return words.to_vec();
        }
        ShaderKind::Compute => {
            let spirv = compiler
                .compile_into_spirv(data, kind, "shader.compute", "main", None)
                .unwrap();
            let words: &[u32] = spirv.as_binary();
            return words.to_vec();
        }
        _ => {
            unreachable!()
        }
    }
}

pub fn searchfn(shader: &[u32]) -> (usize, usize) {
    let mut loader = rspirv::dr::Loader::new();
    rspirv::binary::parse_words(shader, &mut loader);
    let module = loader.module();

    todo!()
}
