use std::io::{self, Write};
use std::path::Path;

use crate::cli::scaffold;
use crate::compiler::codegen::build_project_with_config;
use crate::compiler::components::load_component_graph;
use crate::config::toml_parser::parse_app_toml;
use crate::devserver::server::DevServer;
use crate::semantic::analyzer::validate_component;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn run(args: &[String]) -> Result<(), String> {
    if args.len() < 2 {
        print_help();
        return Ok(());
    }

    let command = args[1].as_str();

    match command {
        "--version" | "-v" | "version" => {
            let mut out = io::stdout().lock();
            let _ = writeln!(out, "zvelte version {}", VERSION);
            Ok(())
        }
        "--help" | "-h" | "help" => {
            print_help();
            Ok(())
        }
        "new" => {
            if args.len() < 3 {
                return Err(
                    "'zvelte new' requires a project name.\nUsage: zvelte new <project-name>"
                        .to_string(),
                );
            }
            let proj_name = &args[2];
            let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
            scaffold::create_project(proj_name, &cwd)?;

            let mut out = io::stdout().lock();
            let _ = writeln!(
                out,
                "\n\x1b[32m✔\x1b[0m Created Zvelte project \x1b[1m{}\x1b[0m\n  ├── app.toml\n  └── app.zvelte\n\nNext steps:\n  cd {}\n  zvelte dev\n",
                proj_name, proj_name
            );
            Ok(())
        }
        "check" => {
            let target_path = if args.len() >= 3 { &args[2] } else { "." };
            let proj_dir = Path::new(target_path);

            let toml_path = proj_dir.join("app.toml");
            let toml_source = std::fs::read_to_string(&toml_path)
                .map_err(|e| format!("failed to read app.toml: {}", e))?;
            let cfg = parse_app_toml(&toml_source)
                .map_err(|e| format!("invalid configuration in app.toml: {}", e))?;

            let graph = load_component_graph(proj_dir, &cfg.project.entry)?;
            for loaded in &graph.components {
                validate_component(&loaded.component, &cfg, &loaded.child_imports)
                    .map_err(|e| format!("semantic error in {}: {}", loaded.rel_path, e))?;
            }

            let root = &graph.components[0].component;
            let mut out = io::stdout().lock();
            let _ = writeln!(
                out,
                "\x1b[32m✔\x1b[0m Check passed: '{}' (mode: {}, renderer: {}, {} state vars, {} scripts, {} components)",
                cfg.project.name,
                cfg.app.mode.as_str(),
                cfg.app.renderer.as_str(),
                root.states.len(),
                root.scripts.len(),
                graph.components.len()
            );
            Ok(())
        }
        "build" => {
            let target_path = if args.len() >= 3 { &args[2] } else { "." };
            let proj_dir = Path::new(target_path);

            let toml_path = proj_dir.join("app.toml");
            let toml_source = std::fs::read_to_string(&toml_path)
                .map_err(|e| format!("failed to read app.toml: {}", e))?;
            let cfg = parse_app_toml(&toml_source)
                .map_err(|e| format!("invalid configuration in app.toml: {}", e))?;

            let out_dir = if cfg.build.output.is_empty() {
                "dist"
            } else {
                cfg.build.output.as_str()
            };

            let mut out = io::stdout().lock();
            let _ = writeln!(out, "Building project for production via Zvelte Rust engine...");
            let res = build_project_with_config(proj_dir, &cfg, out_dir)?;

            let _ = writeln!(
                out,
                "\x1b[32m✔\x1b[0m Production build complete in \x1b[1m{}/\x1b[0m",
                res.output_dir
            );
            match (res.tailwind_utilities, res.unocss_rules) {
                (tw, uno) if tw > 0 && uno > 0 => {
                    let _ = writeln!(
                        out,
                        "  ├── index.html ({} bytes, {} Tailwind utilities, {} UnoCSS rules)",
                        res.html_bytes, tw, uno
                    );
                }
                (tw, 0) if tw > 0 => {
                    let _ = writeln!(
                        out,
                        "  ├── index.html ({} bytes, {} Tailwind utilities)",
                        res.html_bytes, tw
                    );
                }
                (0, uno) if uno > 0 => {
                    let _ = writeln!(
                        out,
                        "  ├── index.html ({} bytes, {} UnoCSS rules)",
                        res.html_bytes, uno
                    );
                }
                _ => {
                    let _ = writeln!(out, "  ├── index.html ({} bytes)", res.html_bytes);
                }
            }
            let mut trailing: Vec<String> = Vec::with_capacity(4);
            if res.ssr_pages > 0 {
                trailing.push(format!("{} pre-rendered SSR/SSG route(s)", res.ssr_pages));
            }
            if res.source_map_bytes > 0 {
                trailing.push(format!(
                    "{}.map ({} bytes) [Source Map v3]",
                    res.js_filename, res.source_map_bytes
                ));
            }
            if res.wasm_bytes > 0 {
                trailing.push(format!(
                    "app.wasm ({} bytes) [WebAssembly wasm32]",
                    res.wasm_bytes
                ));
            }
            if res.worker_bytes > 0 {
                trailing.push(format!(
                    "worker.py ({} bytes) [Python Server RPC]",
                    res.worker_bytes
                ));
            }
            if res.native_bytes > 0 {
                let lib_name = if cfg!(target_os = "windows") {
                    "native.dll"
                } else if cfg!(target_os = "macos") {
                    "libnative.dylib"
                } else {
                    "libnative.so"
                };
                trailing.push(format!(
                    "{} ({} bytes) [Rust Native C-ABI cdylib]",
                    lib_name, res.native_bytes
                ));
            }
            let js_branch = if trailing.is_empty() { "└──" } else { "├──" };
            let _ = writeln!(
                out,
                "  {} {} ({} bytes)",
                js_branch, res.js_filename, res.js_bytes
            );
            for (idx, line) in trailing.iter().enumerate() {
                let branch = if idx + 1 == trailing.len() { "└──" } else { "├──" };
                let _ = writeln!(out, "  {} {}", branch, line);
            }
            Ok(())
        }
        #[cfg(feature = "server")]
        "start" => crate::server::run(&args[2..]),
        #[cfg(not(feature = "server"))]
        "start" => Err("rebuild Zvelte with the server feature to use start".into()),
        "dev" => {
            let target_path = if args.len() >= 3 { &args[2] } else { "." };
            let proj_dir = Path::new(target_path);

            let toml_path = proj_dir.join("app.toml");
            let toml_source = std::fs::read_to_string(&toml_path)
                .map_err(|e| format!("failed to read app.toml: {}", e))?;
            let cfg = parse_app_toml(&toml_source)
                .map_err(|e| format!("invalid configuration in app.toml: {}", e))?;

            let mut server = DevServer::new(proj_dir, &cfg.dev.host, cfg.dev.port)?;
            server.serve(None)?;
            Ok(())
        }
        "clean" => {
            let target_path = if args.len() >= 3 { &args[2] } else { "." };
            let proj_dir = Path::new(target_path);

            let mut out = io::stdout().lock();
            let _ = writeln!(out, "Cleaning build artifacts and cache...");
            let mut dist_name = "dist".to_string();
            let mut cache_name = ".zvelte".to_string();
            if let Ok(toml_source) = std::fs::read_to_string(proj_dir.join("app.toml")) {
                if let Ok(cfg) = parse_app_toml(&toml_source) {
                    if !cfg.build.output.is_empty() {
                        dist_name = cfg.build.output;
                    }
                    if !cfg.build.cache.is_empty() {
                        cache_name = cfg.build.cache;
                    }
                }
            }

            for dir_name in [
                dist_name.as_str(),
                cache_name.as_str(),
                "dist",
                ".zvelte",
                ".rustby",
            ] {
                let p = proj_dir.join(dir_name);
                if p.exists() {
                    let _ = std::fs::remove_dir_all(&p);
                }
            }

            let _ = writeln!(
                out,
                "\x1b[32m✔\x1b[0m Clean complete. User source files preserved."
            );
            Ok(())
        }
        unknown => Err(format!(
            "unknown command '{}'. Run 'zvelte --help' for available commands.",
            unknown
        )),
    }
}

pub fn print_help() {
    let mut out = io::stdout().lock();
    let _ = write!(
        out,
        r#"Zvelte Compiler v{} (Deep-Optimized Rust Core)
A high-performance, multi-language reactive web framework supporting Python server blocks
and Rust native C-ABI / wasm32 modules with fine-grained DOM reactivity.

USAGE:
  zvelte <command> [options]

COMMANDS:
  new <name>       Create a new project with strict two-file layout (app.toml + app.zvelte)
  check [dir]      Type-check and validate component markup, state, and scripts
  build [dir]      Compile project to optimized production artifacts in dist/
  dev [dir]        Start local development server with automatic port probing & Python RPC
  start [dir]      Serve a production build (server feature, see start --help)
  clean [dir]      Remove build outputs and caches while strictly preserving user sources
  version, -v      Print version information
  help, -h         Print this help message
"#,
        VERSION
    );
}
