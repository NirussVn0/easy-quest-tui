# Releasing Easy Quest TUI

## 1. Create a GitHub release

1. Update `version` in `Cargo.toml` and `pkgver` in `packaging/aur/PKGBUILD`, and update `Cargo.lock` and `.SRCINFO` accordingly.
2. Run `cargo check`, `cargo test`, and `cargo build --release`.
3. Commit the version change, then create and push a matching tag such as `v2.0.1`.
4. The release workflow attaches a Linux x86_64 binary tarball to the GitHub release.

## 2. Windows installation

The release tarball contains a Linux binary and cannot run natively on Windows. Use a Linux
environment such as WSL to download and extract the release tarball, then run `./easy-quest`.
Alternatively, build from source with a Rust toolchain on Windows.

## 3. Arch Linux / CachyOS via yay

`yay` searches the Arch User Repository (AUR), not arbitrary GitHub repositories. The
`packaging/aur/PKGBUILD` must be published to the AUR as `easy-quest-tui` first; it builds
the binary with Cargo:

```bash
yay -S easy-quest-tui
```

Before submitting each release:

1. Download the GitHub source archive for the matching tag.
2. Run `sha256sum easy-quest-tui-<version>.tar.gz`.
3. Update `sha256sums` in `PKGBUILD` with that checksum.
4. Test with `makepkg --syncdeps --install` in a clean environment.
5. Generate `.SRCINFO` using `makepkg --printsrcinfo > .SRCINFO`.
6. Commit `PKGBUILD` and `.SRCINFO` to the AUR package repository and push it.

The GitHub repository remains the source of truth; the AUR repository only contains
the package recipe.
