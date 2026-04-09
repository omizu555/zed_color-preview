use std::fs;
use zed_extension_api::{self as zed, LanguageServerId, Result};

struct ColorPreviewExtension {
    cached_binary_path: Option<String>,
}

impl ColorPreviewExtension {
    fn language_server_binary_path(
        &mut self,
        language_server_id: &LanguageServerId,
        worktree: &zed::Worktree,
    ) -> Result<String> {
        // 1. Check if the binary is on PATH
        if let Some(path) = worktree.which("color-lsp-server") {
            return Ok(path);
        }

        // 2. Check cached path
        if let Some(path) = &self.cached_binary_path {
            if fs::metadata(path).is_ok_and(|stat| stat.is_file()) {
                return Ok(path.clone());
            }
        }

        // 3. Try to download from GitHub releases (if published)
        zed::set_language_server_installation_status(
            language_server_id,
            &zed::LanguageServerInstallationStatus::CheckingForUpdate,
        );

        let release = zed::latest_github_release(
            "example/zed-color-preview",
            zed::GithubReleaseOptions {
                require_assets: true,
                pre_release: false,
            },
        );

        match release {
            Ok(release) => {
                let (platform, arch) = zed::current_platform();
                let (os_str, ext) = match platform {
                    zed::Os::Mac => ("apple-darwin", "tar.gz"),
                    zed::Os::Linux => ("unknown-linux-gnu", "tar.gz"),
                    zed::Os::Windows => ("pc-windows-msvc", "zip"),
                };
                let arch_str = match arch {
                    zed::Architecture::Aarch64 => "aarch64",
                    zed::Architecture::X86 | zed::Architecture::X8664 => "x86_64",
                };

                let asset_name =
                    format!("color-lsp-server-{arch_str}-{os_str}.{ext}");

                let asset = release
                    .assets
                    .iter()
                    .find(|a| a.name == asset_name)
                    .ok_or_else(|| {
                        format!("no asset found matching {:?}", asset_name)
                    })?;

                let version_dir = format!("color-lsp-server-{}", release.version);
                fs::create_dir_all(&version_dir).map_err(|e| {
                    format!("failed to create directory '{version_dir}': {e}")
                })?;

                let binary_name = if matches!(platform, zed::Os::Windows) {
                    "color-lsp-server.exe"
                } else {
                    "color-lsp-server"
                };
                let binary_path = format!("{version_dir}/{binary_name}");

                if !fs::metadata(&binary_path).is_ok_and(|stat| stat.is_file()) {
                    zed::set_language_server_installation_status(
                        language_server_id,
                        &zed::LanguageServerInstallationStatus::Downloading,
                    );

                    let file_type = match platform {
                        zed::Os::Mac | zed::Os::Linux => {
                            zed::DownloadedFileType::GzipTar
                        }
                        zed::Os::Windows => zed::DownloadedFileType::Zip,
                    };

                    zed::download_file(&asset.download_url, &version_dir, file_type)
                        .map_err(|e| format!("failed to download file: {e}"))?;

                    zed::make_file_executable(&binary_path)?;

                    // Clean up old versions
                    let entries = fs::read_dir(".").map_err(|e| {
                        format!("failed to list working directory: {e}")
                    })?;
                    for entry in entries {
                        let entry = entry.map_err(|e| {
                            format!("failed to load directory entry: {e}")
                        })?;
                        if entry.file_name().to_str() != Some(&version_dir) {
                            fs::remove_dir_all(entry.path()).ok();
                        }
                    }
                }

                self.cached_binary_path = Some(binary_path.clone());
                Ok(binary_path)
            }
            Err(_) => Err(
                "color-lsp-server not found on PATH and no GitHub release available. \
                 Please build it with: cd extensions/color-preview/server && cargo build --release \
                 Then add the binary to your PATH."
                    .to_string(),
            ),
        }
    }
}

impl zed::Extension for ColorPreviewExtension {
    fn new() -> Self {
        Self {
            cached_binary_path: None,
        }
    }

    fn language_server_command(
        &mut self,
        language_server_id: &LanguageServerId,
        worktree: &zed::Worktree,
    ) -> Result<zed::Command> {
        Ok(zed::Command {
            command: self.language_server_binary_path(language_server_id, worktree)?,
            args: vec![],
            env: Default::default(),
        })
    }
}

zed::register_extension!(ColorPreviewExtension);
