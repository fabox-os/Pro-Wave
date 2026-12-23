//! `cargo xtask shots`: photographs of the named scenes at the four window sizes, with no display
//! server. Prints how long each frame took.
//!
//! `shots [DIR] [--scene NAME] [--size WxH] [--scale S] [--check]`: `--scene` and `--size` may be
//! repeated; `--check` renders each picture twice and fails if they differ.
//!
//! It is an example so that it can use the headless harness without the program carrying it.

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
mod tool {
    use std::path::PathBuf;
    use std::process::ExitCode;

    use anyhow::{bail, Context, Result};
    use gpui::AppContext;
    use prowave_gpui::scenes::{self, Root, Scene, SCENES};
    use prowave_ui_kit::headless::{Harness, Shot};

    const SIZES: [(u32, u32); 4] = [(1920, 1080), (1470, 920), (1280, 800), (1024, 700)];

    struct Options {
        dir: PathBuf,
        scenes: Vec<&'static Scene>,
        sizes: Vec<(u32, u32)>,
        scale: f32,
        check: bool,
    }

    fn parse(args: impl Iterator<Item = String>) -> Result<Options> {
        let mut o = Options {
            dir: PathBuf::from("target/shots"),
            scenes: Vec::new(),
            sizes: Vec::new(),
            scale: 1.0,
            check: false,
        };
        let mut args = args;
        while let Some(arg) = args.next() {
            let mut value = || args.next().with_context(|| format!("{arg} needs a value"));
            match arg.as_str() {
                "--scene" => {
                    let name = value()?;
                    let names: Vec<_> = SCENES.iter().map(|s| s.name).collect();
                    o.scenes.push(
                        scenes::find(&name)
                            .with_context(|| format!("no scene {name}; there are {names:?}"))?,
                    );
                }
                "--size" => {
                    let size = value()?;
                    let parsed = size
                        .split_once('x')
                        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
                    o.sizes
                        .push(parsed.with_context(|| format!("{size} is not WxH"))?);
                }
                "--scale" => o.scale = value()?.parse().context("--scale takes a number")?,
                "--check" => o.check = true,
                dir if !dir.starts_with('-') => o.dir = PathBuf::from(dir),
                other => bail!("unknown option {other}"),
            }
        }
        if o.scenes.is_empty() {
            o.scenes = SCENES.iter().collect();
        }
        if o.sizes.is_empty() {
            o.sizes = SIZES.to_vec();
        }
        Ok(o)
    }

    fn shoot(harness: &mut Harness, scene: &Scene, (w, h): (u32, u32), scale: f32) -> Result<Shot> {
        let build = scene.build;
        let build = move |window: &mut gpui::Window, cx: &mut gpui::App| {
            let view = build(window, cx);
            cx.new(|_| Root(view))
        };
        harness.shot_after(w, h, scale, build, scene.input(scale))
    }

    fn run(o: &Options) -> Result<()> {
        std::fs::create_dir_all(&o.dir)?;
        let mut harness = Harness::new()?;
        let mut differing = Vec::new();
        for scene in &o.scenes {
            for &size in &o.sizes {
                let shot = shoot(&mut harness, scene, size, o.scale)?;
                let png = shot.png()?;
                let mut name = format!("{}-{}x{}", scene.name, size.0, size.1);
                if o.scale != 1.0 {
                    name += &format!("@{}", o.scale);
                }
                if o.check && shoot(&mut harness, scene, size, o.scale)?.png()? != png {
                    differing.push(name.clone());
                }
                std::fs::write(o.dir.join(format!("{name}.png")), png)?;
                println!(
                    "{name}: layout and paint {:.1} ms, render and read back {:.1} ms",
                    shot.frame.as_secs_f64() * 1000.0,
                    shot.render.as_secs_f64() * 1000.0,
                );
            }
        }
        if !differing.is_empty() {
            bail!("not the same picture twice: {differing:?}");
        }
        println!("pictures in {}", o.dir.display());
        Ok(())
    }

    pub fn main() -> ExitCode {
        match parse(std::env::args().skip(1)).and_then(|o| run(&o)) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("shots: {e:#}");
                ExitCode::FAILURE
            }
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn main() -> std::process::ExitCode {
    tool::main()
}

#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
fn main() {
    eprintln!("headless screenshots only run on Linux and FreeBSD");
    std::process::exit(1);
}
