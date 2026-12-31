# Preparing the Windows prerelease

Use a clean reviewed revision and run the checks in [CONTRIBUTING.md](../CONTRIBUTING.md). Verify the GitHub Windows and Linux jobs against the exact candidate and record independent QA in [alpha acceptance](ALPHA_ACCEPTANCE.md).

On Windows x64 with the MSVC build tools and Windows SDK:

```powershell
cargo build --release --locked -p soneca-app
cargo install cargo-about --version 0.9.3 --locked --features cli
.\scripts\generate-notices.ps1
.\scripts\package-windows.ps1 -Version 0.1.0-alpha.1 -Executable .\target\release\soneca-app.exe
```

The ZIP is portable and bundles the notices. Publish the ZIP, the Inno Setup per-user installer and checksum manifest together. Build the installer with `-IncludeInstaller` on a Windows host with Inno Setup 6. The ZIP contains the executable and all notices. Use the Windows artifact from CI for the exact reviewed commit. The CI build links the CRT statically and remaps its source paths. Run the extracted executable and verify the hashes of files downloaded from the release. Do the public build with `SONECA_PERSONAL_ICON_DIR` unset. A local-only build can set this variable to an absolute directory with `soneca.ico` and `soneca.png`. Keep personal builds in a separate Cargo target directory and out of release packaging.

The native-window smoke test uses a fresh output directory and the application's `--self-test` option. Keep evidence limited to deterministic test sessions and review screenshot contents before publication.
