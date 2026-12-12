mod cli;
mod compiler;
mod decompiler;
mod material;
mod project;
mod util;

fn main() -> anyhow::Result<()> {
    cli::run()
}
