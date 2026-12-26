#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppMode {
    Python,
    Rust,
    Hybrid,
}

impl AppMode {
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "python" | "py" => Some(AppMode::Python),
            "rust" | "rs" => Some(AppMode::Rust),
            "hybrid" => Some(AppMode::Hybrid),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            AppMode::Python => "python",
            AppMode::Rust => "rust",
            AppMode::Hybrid => "hybrid",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Renderer {
    Js,
    Wasm,
    Auto,
}

impl Renderer {
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "js" => Some(Renderer::Js),
            "wasm" => Some(Renderer::Wasm),
            "auto" => Some(Renderer::Auto),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Renderer::Js => "js",
            Renderer::Wasm => "wasm",
            Renderer::Auto => "auto",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectConfig {
    pub name: String,
    pub version: String,
    pub entry: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppSection {
    pub target: String,
    pub mode: AppMode,
    pub renderer: Renderer,
    pub strict: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolchainConfig {
    pub rust: String,
    pub python: String,
}

// Windows virtual environments provide python.exe. A python3.exe on PATH
// can instead be the Microsoft Store app execution alias.
pub const DEFAULT_PYTHON_EXECUTABLE: &str = if cfg!(windows) { "python" } else { "python3" };

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PythonConfig {
    pub enabled: bool,
    pub executable: String,
    pub execution: String,
    pub rust_acceleration: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RustConfig {
    pub enabled: bool,
    pub executable: String,
    pub native_modules: bool,
    pub wasm_modules: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevConfig {
    pub host: String,
    pub port: u16,
    pub hot_reload: bool,
    pub open_browser: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildConfig {
    pub output: String,
    pub cache: String,
    pub optimization: String,
    pub minify: bool,
    pub source_maps: bool,
    pub asset_hashing: bool,
    pub ssr: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutingConfig {
    pub enabled: bool,
    pub mode: String, // "history" or "hash"
    pub base: String,
    pub prerender: Vec<String>,
}

impl Default for RoutingConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            mode: "history".to_string(),
            base: String::new(),
            prerender: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TailwindConfig {
    pub enabled: bool,
    pub preflight: bool,
    pub dark_mode: String, // "media" or "class"
    pub mode: String,      // "auto", "builtin", or "cli"
    pub explicit: bool,    // true if [tailwind] section present in app.toml
}

impl Default for TailwindConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            preflight: true,
            dark_mode: "media".to_string(),
            mode: "auto".to_string(),
            explicit: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnoCssConfig {
    pub enabled: bool,
    pub preflight: bool,
    pub attributify: bool,
    pub variant_group: bool,
    pub dark_mode: String, // "media" or "class"
    pub preset: String,    // "uno", "wind3", "wind4", "mini"
    pub mode: String,      // "auto", "builtin", "cli", "off"
    pub shortcuts: Vec<(String, String)>,
    pub explicit: bool,
}

impl Default for UnoCssConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            preflight: true,
            attributify: true,
            variant_group: true,
            dark_mode: "media".to_string(),
            preset: "uno".to_string(),
            mode: "auto".to_string(),
            shortcuts: Vec::new(),
            explicit: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppConfig {
    pub project: ProjectConfig,
    pub app: AppSection,
    pub toolchain: ToolchainConfig,
    pub python: PythonConfig,
    pub rust: RustConfig,
    pub dev: DevConfig,
    pub build: BuildConfig,
    pub routing: RoutingConfig,
    pub tailwind: TailwindConfig,
    pub unocss: UnoCssConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            project: ProjectConfig {
                name: "zvelte-app".to_string(),
                version: "0.1.0".to_string(),
                entry: "app.zvelte".to_string(),
            },
            app: AppSection {
                target: "web".to_string(),
                mode: AppMode::Hybrid,
                renderer: Renderer::Js,
                strict: true,
            },
            toolchain: ToolchainConfig {
                rust: "1.80+".to_string(),
                python: "3.10+".to_string(),
            },
            python: PythonConfig {
                enabled: true,
                executable: DEFAULT_PYTHON_EXECUTABLE.to_string(),
                execution: "server".to_string(),
                rust_acceleration: true,
            },
            rust: RustConfig {
                enabled: true,
                executable: "rustc".to_string(),
                native_modules: true,
                wasm_modules: true,
            },
            dev: DevConfig {
                host: "127.0.0.1".to_string(),
                port: 3000,
                hot_reload: true,
                open_browser: false,
            },
            build: BuildConfig {
                output: "dist".to_string(),
                cache: ".zvelte".to_string(),
                optimization: "release".to_string(),
                minify: false,
                source_maps: true,
                asset_hashing: false,
                ssr: false,
            },
            routing: RoutingConfig::default(),
            tailwind: TailwindConfig::default(),
            unocss: UnoCssConfig::default(),
        }
    }
}
