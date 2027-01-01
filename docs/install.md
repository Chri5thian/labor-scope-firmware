# Install the program

This installs the computer program: the window, the terminal view, the command line and the MCP server. It
changes nothing on the Scope. The Python library is not in it: see [Python](#python).

**There is no published release yet.** Until there is one, the links and the one-line commands below do not
work: take the same files from the [pipeline](#before-there-is-a-release), or
[build it yourself](#build-it-yourself).

| System | With a file | In a terminal |
|---|---|---|
| Windows 10 and 11 | `labor-scope-setup.exe` | `install.ps1` |
| macOS, Apple silicon and Intel | `labor-scope-macos.dmg` | `install.sh` |
| Debian, Ubuntu and the like | `labor-scope-linux-x64.deb` or `-arm64.deb` | `install.sh` |
| Another Linux | | `install.sh` |

The files are on the [releases](https://github.com/Chri5thian/labor-scope-firmware/releases/latest) page. The
programs are not signed, as that costs money every year. So Windows and macOS warn you the first time.
`SHA256SUMS` has the checksums, to see that a file came in whole.

## Windows

1. Download `labor-scope-setup.exe` and open it. If Windows says that it protected your PC, it does not know
   this program: choose "More info" and "Run anyway" only if you got the file from the page above.
2. Follow the steps. It installs for you only and asks for no administrator.
3. Open "Labor Scope" in the Start menu. "Labor Scope (demo)" shows made-up signals, without a Scope.

Or in PowerShell, which does the same without questions:

```powershell
irm https://raw.githubusercontent.com/Chri5thian/labor-scope-firmware/main/install.ps1 | iex
```

After that `labor-scope` works in a new terminal. To remove it: Settings, Apps, Labor Scope.

## macOS

1. Download `labor-scope-macos.dmg`, open it, and drag Labor Scope to Applications.
2. Open it. macOS refuses that the first time. Go to System Settings, Privacy & Security, and choose "Open
   Anyway" at the bottom.

For the command line, or if you like the terminal better:

```sh
curl -fsSL https://raw.githubusercontent.com/Chri5thian/labor-scope-firmware/main/install.sh | sh
```

To remove it: move the app to the Trash, or `rm ~/.local/bin/labor-scope`.

## Linux

On Debian, Ubuntu and the like, download the `.deb` for your computer (`x64` for most, `arm64` for a
Raspberry Pi with a 64-bit system) and install it:

```sh
sudo apt install ./labor-scope-linux-x64.deb
```

It needs Ubuntu 22.04, Debian 12 or newer. It puts Labor Scope in the menu, and lets you open the port of the
Scope without more settings. To remove it: `sudo apt remove labor-scope`.

On another Linux, or for you only and without `sudo`. This needs glibc 2.35, so a system from 2022 or newer, and
not Alpine:

```sh
curl -fsSL https://raw.githubusercontent.com/Chri5thian/labor-scope-firmware/main/install.sh | sh
```

That one does not touch the system, so you may have to add yourself to the group that owns the port, mostly
`dialout` (`sudo usermod -aG dialout $USER`, then log in again). Without the libraries of a desktop it
installs the version without the window. To remove it: `rm ~/.local/bin/labor-scope`.

## Python

The library `labor_scope` is a package of its own. It does not need the program, and the program does not need
it. You need Python 3.10 or newer, and it is best to use a virtual environment:

```sh
python -m venv .venv
.venv\Scripts\activate           # Windows
source .venv/bin/activate        # macOS and Linux
```

Then take one of these two ways.

**A ready package.** Take the `.whl` file for your system from the release, or as
[below](#before-there-is-a-release) from the artifacts that start with `python-`, and install it with its
whole name:

| System | File |
|---|---|
| Windows | `labor_scope-2.0.0-cp310-abi3-win_amd64.whl` |
| macOS with Apple silicon | `labor_scope-2.0.0-cp310-abi3-macosx_11_0_arm64.whl` |
| Linux x64 | `labor_scope-2.0.0-cp310-abi3-linux_x86_64.whl` |
| Linux arm64 | `labor_scope-2.0.0-cp310-abi3-linux_aarch64.whl` |

```sh
python -m pip install labor_scope-2.0.0-cp310-abi3-win_amd64.whl
```

`cp310-abi3` means that it works with Python 3.10 and everything after it.

**From the source**, for any system, also a Mac with Intel. It needs [Rust](https://rustup.rs) and Git, and
takes a few minutes:

```sh
python -m pip install "labor-scope @ git+https://github.com/Chri5thian/labor-scope-firmware#subdirectory=rust/labor-scope-python"
```

It is not on PyPI, so do not use `pip install labor-scope`: that would be a package of somebody else, if there
is one.

See whether it works, without a Scope:

```sh
python -c "import labor_scope; print(labor_scope.Scope(demo=True).read().measure()[0])"
```

How to use it is in its [own documentation](../rust/labor-scope-python/README.md). To remove it:
`python -m pip uninstall labor-scope`.

## About the one-line commands

They download the newest release from GitHub, check its checksum, and install it. Nothing is installed if the
checksum is wrong. Run them again to update. On Windows, close Labor Scope first, and AI assistants that use
it. You can read them first:
[install.sh](../install.sh) and [install.ps1](../install.ps1). For another version or folder:

```sh
curl -fsSL https://raw.githubusercontent.com/Chri5thian/labor-scope-firmware/main/install.sh \
    | LABOR_SCOPE_VERSION=v2.0 LABOR_SCOPE_DIR=~/bin sh
```

## Is it working?

```sh
labor-scope --version
labor-scope measure --demo    # numbers of made-up signals
labor-scope --demo            # the window with made-up signals
labor-scope list              # the connected Scopes
```

## Before there is a release

GitHub builds all these files with every change. This needs a GitHub account:

1. Open [Actions](https://github.com/Chri5thian/labor-scope-firmware/actions) and the newest run with a green
   mark.
2. At the bottom, under Artifacts, take `program-windows-x64`, `program-macos`, `program-linux-x64` or
   `program-linux-arm64`.
   For Python: `python-windows-latest`, `python-macos-latest`, `python-ubuntu-22.04` or
   `python-ubuntu-22.04-arm`.
3. Unpack it. The installer is in it, and the program itself in a `.zip` or `.tar.gz`, which also works
   without installing. On a Mac that one needs this first, in its folder:
   `xattr -d com.apple.quarantine labor-scope`.

## Build it yourself

You need [Rust](https://rustup.rs) and Git.

```sh
git clone https://github.com/Chri5thian/labor-scope-firmware
cd labor-scope-firmware
cargo install --locked --path rust/labor-scope
```

`cargo` puts `labor-scope` in its own folder, which is in your PATH. With `--no-default-features` it builds
without the window.

- Windows: Rust also asks for the C++ build tools of Visual Studio.
- macOS: the window needs Xcode with its Metal toolchain. The command line tools alone cannot compile its
  graphics.
- Linux: the window needs the development files of Wayland, xkbcommon (with its X11 part), XCB and
  fontconfig. On Ubuntu: `sudo apt install libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev
  libx11-xcb-dev libfontconfig-dev libfreetype-dev`.
