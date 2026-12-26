# 🪟 Run Zvelte on Windows

For WSL Ubuntu, open an Ubuntu terminal and follow the [Bash walkthrough](GETTING_STARTED.md). The commands below target native Windows PowerShell.

## 📦 Use the published wheel with uv

From an empty project folder in PowerShell, install the CLI in the virtual environment. This keeps the project independent of any old `zvelte.exe` in your user PATH.

```powershell
uv venv
.\.venv\Scripts\Activate.ps1
uv pip install "zvelte==0.6.0"
Get-Command zvelte, python | Select-Object Name, Source
zvelte --version
zvelte new my-app
Set-Location my-app
```

Both commands should resolve inside `.venv\Scripts`. If `uv tool install` reports an existing executable, use the project install above. `uv tool install` manages a separate user-level tool. It does not install into the activated project environment.

Zvelte 0.6.0 uses `python` for new Windows projects. If you created your app with 0.5.0, edit the existing `[python]` section of `app.toml` so it contains `executable = "python"`. If `Get-Command python3` points to `WindowsApps`, it may launch the Microsoft Store instead of starting the worker.

```powershell
zvelte check
zvelte dev
```

Open the printed address and click the counter three times. The square should update to 9. Press **Ctrl+C** to stop the server. In a new terminal, activate the same virtual environment before running the app again.

## 🧰 Build from source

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
