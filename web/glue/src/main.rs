//! web-glue <engine.wasm> <out folder>

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let (Some(wasm), Some(out)) = (args.next(), args.next()) else { anyhow::bail!("web-glue <engine.wasm> <out folder>") };
    wasm_bindgen_cli_support::Bindgen::new().input_path(wasm).web(true)?.typescript(false).generate(out)
}
