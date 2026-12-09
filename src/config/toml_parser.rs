use super::types::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TomlError {
    MissingSection(String),
    MissingField(String),
    InvalidValue(String),
}

impl std::fmt::Display for TomlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TomlError::MissingSection(s) => write!(f, "missing section '[{}]'", s),
            TomlError::MissingField(k) => write!(f, "missing field '{}'", k),
            TomlError::InvalidValue(v) => write!(f, "invalid value '{}'", v),
        }
    }
}

impl std::error::Error for TomlError {}

#[inline]
fn strip_toml_comment(val: &str) -> &str {
    let bytes = val.as_bytes();
    if !bytes.contains(&b'#') {
        return val.trim();
    }
    let mut in_double = false;
    let mut in_single = false;
    let mut prev_backslash = false;

    for (idx, &b) in bytes.iter().enumerate() {
        if in_double {
            if prev_backslash {
                prev_backslash = false;
            } else if b == b'\\' {
                prev_backslash = true;
            } else if b == b'"' {
                in_double = false;
            }
        } else if in_single {
            if b == b'\'' {
                in_single = false;
            }
        } else if b == b'"' {
            in_double = true;
        } else if b == b'\'' {
            in_single = true;
        } else if b == b'#' {
            return val[..idx].trim();
        }
    }
    val.trim()
}

fn parse_toml_string_array(raw: &str) -> Result<Vec<String>, TomlError> {
    let trimmed = raw.trim();
    if !trimmed.starts_with('[') || !trimmed.ends_with(']') {
        return Err(TomlError::InvalidValue(raw.to_string()));
    }
    let inner = trimmed[1..trimmed.len() - 1].trim();
    if inner.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    let bytes = inner.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    while i < len {
        while i < len && (bytes[i].is_ascii_whitespace() || bytes[i] == b',') {
            i += 1;
        }
        if i >= len {
            break;
        }
        let q = bytes[i];
        if q == b'"' || q == b'\'' {
            i += 1;
            let start = i;
            while i < len && bytes[i] != q {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                } else {
                    i += 1;
                }
            }
            if i >= len {
                return Err(TomlError::InvalidValue(raw.to_string()));
            }
            out.push(inner[start..i].to_string());
            i += 1;
        } else {
            let start = i;
            while i < len && bytes[i] != b',' && !bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            out.push(inner[start..i].to_string());
        }
    }
    Ok(out)
}

pub fn parse_app_toml(source: &str) -> Result<AppConfig, TomlError> {
    let mut config = AppConfig::default();
    let mut current_section: &str = "";

    for raw_line in source.lines() {
        let line = raw_line.trim();
        let lb = line.as_bytes();
        if lb.is_empty() || lb[0] == b'#' {
            continue;
        }

        if lb[0] == b'[' && lb[lb.len() - 1] == b']' {
            current_section = line[1..line.len() - 1].trim();
            if current_section == "tailwind" || current_section == "style" {
                config.tailwind.explicit = true;
            } else if current_section == "unocss" || current_section == "unocss.shortcuts" {
                config.unocss.explicit = true;
            }
            continue;
        }

        if let Some(eq_idx) = line.find('=') {
            let key = line[..eq_idx].trim();
            let val_str = strip_toml_comment(line[eq_idx + 1..].trim());
            let vb = val_str.as_bytes();

            let val_unquoted = if vb.len() >= 2
                && ((vb[0] == b'"' && vb[vb.len() - 1] == b'"')
                    || (vb[0] == b'\'' && vb[vb.len() - 1] == b'\''))
            {
                &val_str[1..val_str.len() - 1]
            } else {
                val_str
            };

            match current_section {
                "project" => match key {
                    "name" => config.project.name = val_unquoted.to_string(),
                    "version" => config.project.version = val_unquoted.to_string(),
                    "entry" => config.project.entry = val_unquoted.to_string(),
                    _ => {}
                },
                "app" => match key {
                    "target" => config.app.target = val_unquoted.to_string(),
                    "mode" => {
                        config.app.mode = AppMode::from_str(val_unquoted)
                            .ok_or_else(|| TomlError::InvalidValue(val_unquoted.to_string()))?;
                    }
                    "renderer" => {
                        config.app.renderer = Renderer::from_str(val_unquoted)
                            .ok_or_else(|| TomlError::InvalidValue(val_unquoted.to_string()))?;
                    }
                    "strict" => config.app.strict = val_unquoted == "true",
                    _ => {}
                },
                "toolchain" => match key {
                    "rust" | "zig" => config.toolchain.rust = val_unquoted.to_string(),
                    "python" => config.toolchain.python = val_unquoted.to_string(),
                    _ => {}
                },
                "python" => match key {
                    "enabled" => config.python.enabled = val_unquoted == "true",
                    "executable" => config.python.executable = val_unquoted.to_string(),
                    "execution" => config.python.execution = val_unquoted.to_string(),
                    "version" => config.toolchain.python = val_unquoted.to_string(),
                    "rust_acceleration" | "zig_acceleration" => {
                        config.python.rust_acceleration = val_unquoted == "true"
                    }
                    _ => {}
                },
                "rust" | "zig" => match key {
                    "enabled" => config.rust.enabled = val_unquoted == "true",
                    "executable" => config.rust.executable = val_unquoted.to_string(),
                    "native_modules" => config.rust.native_modules = val_unquoted == "true",
                    "wasm_modules" => config.rust.wasm_modules = val_unquoted == "true",
                    _ => {}
                },
                "dev" => match key {
                    "host" => config.dev.host = val_unquoted.to_string(),
                    "port" => {
                        config.dev.port = val_unquoted
                            .parse::<u16>()
                            .map_err(|_| TomlError::InvalidValue(val_unquoted.to_string()))?;
                    }
                    "hot_reload" => config.dev.hot_reload = val_unquoted == "true",
                    "open_browser" => config.dev.open_browser = val_unquoted == "true",
                    _ => {}
                },
                "build" => match key {
                    "output" | "out_dir" => config.build.output = val_unquoted.to_string(),
                    "cache" => config.build.cache = val_unquoted.to_string(),
                    "optimization" => config.build.optimization = val_unquoted.to_string(),
                    "minify" => config.build.minify = val_unquoted == "true",
                    "source_maps" => config.build.source_maps = val_unquoted == "true",
                    "asset_hashing" => config.build.asset_hashing = val_unquoted == "true",
                    "ssr" => config.build.ssr = val_unquoted == "true",
                    _ => {}
                },
                "routing" | "router" => match key {
                    "enabled" => config.routing.enabled = val_unquoted == "true",
                    "mode" => {
                        if matches!(val_unquoted, "history" | "hash") {
                            config.routing.mode = val_unquoted.to_string();
                        } else {
                            return Err(TomlError::InvalidValue(val_unquoted.to_string()));
                        }
                    }
                    "base" => config.routing.base = val_unquoted.to_string(),
                    "prerender" | "routes" => {
                        config.routing.prerender = parse_toml_string_array(val_str)?;
                    }
                    _ => {}
                },
                "ssr" => match key {
                    "enabled" => config.build.ssr = val_unquoted == "true",
                    "prerender" | "routes" => {
                        config.routing.prerender = parse_toml_string_array(val_str)?;
                    }
                    _ => {}
                },
                "tailwind" | "style" => match key {
                    "enabled" | "tailwind" => {
                        config.tailwind.enabled = val_unquoted == "true";
                        config.tailwind.explicit = true;
                    }
                    "preflight" => config.tailwind.preflight = val_unquoted == "true",
                    "dark_mode" | "darkMode" => {
                        if matches!(val_unquoted, "media" | "class") {
                            config.tailwind.dark_mode = val_unquoted.to_string();
                        } else {
                            return Err(TomlError::InvalidValue(val_unquoted.to_string()));
                        }
                    }
                    "mode" => {
                        if matches!(val_unquoted, "auto" | "builtin" | "cli" | "off") {
                            config.tailwind.mode = val_unquoted.to_string();
                            if val_unquoted == "off" {
                                config.tailwind.enabled = false;
                            }
                        } else {
                            return Err(TomlError::InvalidValue(val_unquoted.to_string()));
                        }
                    }
                    "unocss" => {
                        config.unocss.enabled = val_unquoted == "true";
                        config.unocss.explicit = true;
                    }
                    _ => {}
                },
                "unocss" => match key {
                    "enabled" => {
                        config.unocss.enabled = val_unquoted == "true";
                        config.unocss.explicit = true;
                    }
                    "preflight" => config.unocss.preflight = val_unquoted == "true",
                    "attributify" => config.unocss.attributify = val_unquoted == "true",
                    "variant_group" | "variantGroup" => {
                        config.unocss.variant_group = val_unquoted == "true"
                    }
                    "dark_mode" | "darkMode" => {
                        if matches!(val_unquoted, "media" | "class") {
                            config.unocss.dark_mode = val_unquoted.to_string();
                        } else {
                            return Err(TomlError::InvalidValue(val_unquoted.to_string()));
                        }
                    }
                    "preset" => {
                        if matches!(val_unquoted, "uno" | "wind3" | "wind4" | "mini") {
                            config.unocss.preset = val_unquoted.to_string();
                        } else {
                            return Err(TomlError::InvalidValue(val_unquoted.to_string()));
                        }
                    }
                    "mode" => {
                        if matches!(val_unquoted, "auto" | "builtin" | "cli" | "off") {
                            config.unocss.mode = val_unquoted.to_string();
                            if val_unquoted == "off" {
                                config.unocss.enabled = false;
                            }
                        } else {
                            return Err(TomlError::InvalidValue(val_unquoted.to_string()));
                        }
                    }
                    _ => {}
                },
                "unocss.shortcuts" | "shortcuts" => {
                    config.unocss.explicit = true;
                    config
                        .unocss
                        .shortcuts
                        .push((key.to_string(), val_unquoted.to_string()));
                }
                _ => {}
            }
        }
    }

    Ok(config)
}
