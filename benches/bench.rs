use criterion::{Criterion, criterion_group, criterion_main};
use spfrep::Parser;
use std::hint::black_box;

fn bench_parse(c: &mut Criterion) {
    let eq = "nanfill(sin(x) + cos(y) + tan(z) + asin(x) + acos(y) + atan(z) + atan2(sin(x), cos(y)) + log(abs(x) + 1.0) + exp(y) + sqrt(abs(z) + 1.0) + square(x) + square(y) + square(z) + min(sin(x), cos(y)) + max(cos(y), tan(z)) + min(square(x), square(y)) + max(square(y), square(z)) + pow(abs(x) + 1.0, 2.0) + pow(abs(y) + 1.0, 3.0) + pow(abs(z) + 1.0, 0.5) + x * y + y * z + x * z + x * y * z + x / (abs(y) + 1.0) + y / (abs(z) + 1.0) + z / (abs(x) + 1.0) + x % 0.5 + y % 0.3 + z % 0.7 + -x + -y + -z + -(sin(x)) + -(cos(y)) + -(tan(z)) + sin(x + y) + cos(y + z) + tan(x + z) + sin(x * y) + cos(y * z) + log(abs(sin(x)) + 1.0) + exp(cos(y)) + sqrt(abs(tan(z)) + 1.0) + sin(square(x)) + cos(square(y)) + tan(square(z)) + pow(abs(sin(x)) + 1.0, 2.0) + min(sin(x + y), cos(y + z)) + max(tan(x + z), sin(x * y)) + atan2(sin(x + y), cos(y + z)) + nanfill(log(abs(x - y) + 1.0), 0.0) + nanfill(sqrt(abs(y - z) + 1.0), 0.0) + nanfill(pow(abs(sin(x)), 0.5), 0.0), 0.0)";

    c.bench_function("parse", |b| {
        b.iter(|| {
            let mut p = Parser::new(black_box(eq));
            p.parse().unwrap()
        })
    });
}

fn bench_spirv(c: &mut Criterion) {
    let eq = "nanfill(sin(x) + cos(y) + tan(z) + asin(x) + acos(y) + atan(z) + atan2(sin(x), cos(y)) + log(abs(x) + 1.0) + exp(y) + sqrt(abs(z) + 1.0) + square(x) + square(y) + square(z) + min(sin(x), cos(y)) + max(cos(y), tan(z)) + min(square(x), square(y)) + max(square(y), square(z)) + pow(abs(x) + 1.0, 2.0) + pow(abs(y) + 1.0, 3.0) + pow(abs(z) + 1.0, 0.5) + x * y + y * z + x * z + x * y * z + x / (abs(y) + 1.0) + y / (abs(z) + 1.0) + z / (abs(x) + 1.0) + x % 0.5 + y % 0.3 + z % 0.7 + -x + -y + -z + -(sin(x)) + -(cos(y)) + -(tan(z)) + sin(x + y) + cos(y + z) + tan(x + z) + sin(x * y) + cos(y * z) + log(abs(sin(x)) + 1.0) + exp(cos(y)) + sqrt(abs(tan(z)) + 1.0) + sin(square(x)) + cos(square(y)) + tan(square(z)) + pow(abs(sin(x)) + 1.0, 2.0) + min(sin(x + y), cos(y + z)) + max(tan(x + z), sin(x * y)) + atan2(sin(x + y), cos(y + z)) + nanfill(log(abs(x - y) + 1.0), 0.0) + nanfill(sqrt(abs(y - z) + 1.0), 0.0) + nanfill(pow(abs(sin(x)), 0.5), 0.0), 0.0)";

    c.bench_function("parse+spirv", |b| {
        b.iter(|| {
            let mut p = Parser::new(black_box(eq));
            p.parse().unwrap();
            p.dag.generate_spirv()
        })
    });
}

criterion_group!(benches, bench_parse, bench_spirv);
criterion_main!(benches);
