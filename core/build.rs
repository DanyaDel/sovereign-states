fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=../protocol/sovereign.proto");
    prost_build::compile_protos(&["../protocol/sovereign.proto"], &["../protocol"])
}
