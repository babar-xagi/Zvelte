# 🪟 Run Zvelte on Windows

For WSL Ubuntu, open an Ubuntu terminal and follow the [Bash walkthrough](GETTING_STARTED.md). The commands below target native Windows PowerShell.

## 🧰 Check prerequisites

Install Git, a current stable [Rust toolchain](https://rustup.rs/) with the Windows build tools it requests, and Python 3.10+ for Python apps. Open a new PowerShell window and check the commands.

```powershell
git --version
rustc --version
cargo --version
python --version
```

## 📦 Build and try an example

```powershell
git clone https://github.com/babar-xagi/Zvelte.git
Set-Location Zvelte
cargo build --locked --release
$env:Path = "$PWD\target\release;$env:Path"
zvelte --version
zvelte check examples\01-counter
zvelte dev examples\01-counter
```

Open the URL printed by the CLI. The counter usually runs on port 3001. Press **Ctrl+C** to stop. The PATH change applies only to this terminal.

## 🐍 Create an app

From the repository root, move to the parent directory so your app has its own workspace.

```powershell
Set-Location ..
zvelte new my-app
Set-Location my-app
zvelte check
zvelte dev
```

Open the printed URL and click the starter counter. If the Python worker cannot start, set `executable = "python"` in the existing `[python]` section of `app.toml` and restart the server.

Try the [Python example and keyed list](GETTING_STARTED.md). After stopping the server, run `zvelte build` and `Get-ChildItem dist`. Keep server code and libraries private. [Output and cleanup rules](CLI_REFERENCE.md) also apply on Windows.

The current benchmark and walkthrough were verified on WSL Ubuntu. Native Windows is a separate [CI target](../.github/workflows/ci.yml).
