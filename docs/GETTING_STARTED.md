# 🚀 Getting Started with Zvelte

> Step-by-step guide to building and installing the deep-optimized Rust-powered **Zvelte** compiler and creating your first **Python + Svelte** reactive web application.

---

## 📋 Prerequisites

1. **Rust Toolchain (`1.85+`, Edition 2024):** Needed to compile the `zvelte` CLI binary from source (`std`-only, zero external crate dependencies).
   ```bash
   rustc --version
   cargo --version
   ```
2. **Python `3.10+`:** Powers `<script lang="python">` server workers via CPython JSON-RPC and SSE streaming.
   ```bash
   python3 --version
   ```
3. **Supported Operating Systems:**
   - Linux (Ubuntu 22.04+, Debian, Fedora, Arch) & WSL2
   - Windows 10 / 11 (see [Windows Setup Guide](WINDOWS_SETUP.md))
   - macOS (Apple Silicon & Intel)

---

## 🛠️ Step 1: Build & Install Zvelte

Clone the repository and compile the zero-dependency Rust release binary (`1,018.7 KB` `release` with `opt-level = 3` fat LTO, or `818.3 KB` `release-small` with `opt-level = "z"`, including built-in Tailwind CSS & UnoCSS compilers, multi-file component bundler, source maps, Python SSE streaming & `wasm32` emitter):

```bash
# 1. Clone the repository
git clone git@github.com:babar-xagi/Zvelte.git
cd Zvelte

# 2. Run the full compiler & integration test suite (41 tests)
cargo test -- --test-threads=1

# 3. Build deep-optimized release binary (opt-level = 3, fat LTO, stripped)
cargo build --release
# Optional size-optimized 818 KB binary:
# cargo build --profile release-small

# 4. Install to your local user bin directory
mkdir -p ~/.local/bin
cp target/release/zvelte ~/.local/bin/

# 5. Verify installation
zvelte --version
```

Expected output:
```text
zvelte version 0.2.1
```

---

## 📦 Step 2: Create Your First Project

```bash
zvelte new my-app
cd my-app
```

Output:
```text
✔ Created Zvelte project my-app
  ├── app.toml
  └── app.zvelte

Next steps:
  cd my-app
  zvelte dev
```

Your project directory contains **strictly two files**:
- `app.toml`: Project settings (`mode = "python"`, port, hot reload, build output).
- `app.zvelte`: Single-file component with `<script lang="python">`, reactive markup, and CSS.

---

## 💻 Step 3: Start the Live Development Server

```bash
zvelte dev
```

Output:
```text
  ✔ Python server worker supervisor online

  ✔ Zvelte dev server running at http://127.0.0.1:3000/
```

Open [http://127.0.0.1:3000/](http://127.0.0.1:3000/) in your browser. Edit `app.zvelte` or `app.toml` and save — Zvelte automatically recompiles, restarts the Python worker, and refreshes your browser tab!

---

## 🧪 Step 4: Validate & Build for Production

```bash
# Validate syntax and state references
zvelte check

# Compile production assets to dist/
zvelte build

# Clean generated dist/ and .zvelte/ artifacts cleanly
zvelte clean
```
