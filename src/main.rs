mod app;
mod assets;
mod config;
mod display;
mod menu;
mod pet;
mod render;
mod voice;

fn main() -> anyhow::Result<()> {
    app::run()
}
