//! 安装版识别、更新包下载校验与静默安装（v1.16.0 / G6）。
//!
//! # 边界
//!
//! * 只有**安装版**能自动替换：安装器把目录写进
//!   `HKCU\Software\Barline\InstallDir`；当前 exe 的父目录与它相同才算安装版。
//!   便携版只打开发布页，不自动安装。
//! * 安装包必须带 `.sha256`；校验不过就放弃，绝不执行来源不明的东西。
//! * 安装包是 NSIS 构建的，静默参数 `/S`；安装成功由安装器重新拉起程序。
//!
//! 下载走 WinHTTP，哈希用自带的 SHA-256；两者都有独立单测。

mod download;
mod sha256;

use std::path::{Path, PathBuf};

use serde::Deserialize;
use windows::core::w;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, REG_SZ,
};

/// 安装标记：与 NSIS 安装脚本 `WriteRegStr HKCU "Software\Barline" ...` 对应。
pub const REG_SUBKEY: &str = "Software\\Barline";
pub const REG_INSTALL_DIR: &str = "InstallDir";
/// 安装器写入的程序文件名（自动更新按这个找安装后的 exe）。
pub const EXE_NAME: &str = "barline.exe";
/// 发布仓库与发布页。
pub const REPO: &str = "Yi-One1/QuLan-Barline";
pub const RELEASES_PAGE: &str = "https://github.com/Yi-One1/QuLan-Barline/releases";
const ASSET_PREFIX: &str = "https://github.com/Yi-One1/QuLan-Barline/releases/download/";

/// 设置页发来的更新请求（资产地址由 G5 的检查结果提供）。
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallUpdateRequest {
    pub version: String,
    pub setup_url: String,
    pub sha_url: String,
}

/// 后台下载/校验阶段，UI 只显示文案。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Downloading,
    Verifying,
}

impl Stage {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Downloading => "downloading",
            Self::Verifying => "verifying",
        }
    }
}

/// 校验通过的安装包。
#[derive(Debug, Clone)]
pub struct ReadyUpdate {
    pub setup: PathBuf,
}

pub fn asset_name(version: &str) -> String {
    format!("Barline_v{version}_setup.exe")
}

pub fn sha_name(version: &str) -> String {
    format!("{}.sha256", asset_name(version))
}

/// 当前 exe 是否位于安装目录。
pub fn is_installed() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    is_installed_at(&exe, install_dir().as_deref())
}

/// 纯函数版本：便于测试，不碰注册表。
pub fn is_installed_at(exe: &Path, install_dir: Option<&Path>) -> bool {
    let Some(dir) = install_dir else {
        return false;
    };
    let Some(parent) = exe.parent() else {
        return false;
    };
    match (parent.canonicalize(), dir.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// 从注册表读取安装目录。
pub fn install_dir() -> Option<PathBuf> {
    let key = open_install_key()?;
    let mut size: u32 = 0;
    // SAFETY: 只查询大小；lpcbdata 指向本地变量。
    let rc = unsafe {
        RegQueryValueExW(
            key.0,
            w!("InstallDir"),
            None,
            None,
            None,
            Some(&mut size),
        )
    };
    if rc != ERROR_SUCCESS || size == 0 {
        return None;
    }
    let mut buf = vec![0u8; size as usize];
    let mut kind = REG_SZ;
    // SAFETY: buf 长度 ≥ size；最多写入 size 字节。
    let rc = unsafe {
        RegQueryValueExW(
            key.0,
            w!("InstallDir"),
            None,
            Some(&mut kind),
            Some(buf.as_mut_ptr()),
            Some(&mut size),
        )
    };
    if rc != ERROR_SUCCESS {
        return None;
    }
    let units: Vec<u16> = buf
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    let path = String::from_utf16_lossy(&units)
        .trim_end_matches('\0')
        .to_string();
    if path.is_empty() {
        None
    } else {
        Some(PathBuf::from(path))
    }
}

struct KeyGuard(HKEY);

impl Drop for KeyGuard {
    fn drop(&mut self) {
        // SAFETY: 句柄来自成功的 RegOpenKeyExW，且只关闭一次。
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

fn open_install_key() -> Option<KeyGuard> {
    let mut key = HKEY::default();
    // SAFETY: 子键名是静态 NUL 结尾宽字符串；key 写出范围合法。
    let rc = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\Barline"),
            None,
            KEY_QUERY_VALUE,
            &mut key,
        )
    };
    (rc == ERROR_SUCCESS).then_some(KeyGuard(key))
}

/// 拒绝低版本/同版本与不匹配的资产名，防止页面被注入后乱下载。
pub fn validate_request(req: &InstallUpdateRequest, current: &str) -> Result<(), String> {
    if !version_gt(&req.version, current) {
        return Err(format!("请求的版本 {} 不比当前 {} 新", req.version, current));
    }
    validate_url(&req.setup_url, &asset_name(&req.version))?;
    validate_url(&req.sha_url, &sha_name(&req.version))?;
    Ok(())
}

fn validate_url(url: &str, file: &str) -> Result<(), String> {
    let suffix = format!("/{file}");
    if url.starts_with(ASSET_PREFIX) && url.ends_with(&suffix) {
        Ok(())
    } else {
        Err(format!("更新地址不在预期范围内：{url}"))
    }
}

/// 严格比较 `x.y.z`（允许前缀 `v`）。
pub fn version_gt(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

fn parse_version(text: &str) -> Option<[u64; 3]> {
    let text = text.trim().trim_start_matches(['v', 'V']);
    let mut parts = text.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some([major, minor, patch])
}

/// 下载 + 校验。成功返回安装包路径；失败时尽量清理半成品。
pub fn prepare(
    req: &InstallUpdateRequest,
    on_stage: impl Fn(Stage),
) -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join(format!("barline-update-{}", req.version));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("无法创建更新临时目录（{e}）"))?;

    let setup = dir.join(asset_name(&req.version));
    let sha_file = dir.join(sha_name(&req.version));

    on_stage(Stage::Downloading);
    download::to_file(&req.setup_url, &setup)?;
    download::to_file(&req.sha_url, &sha_file)?;

    on_stage(Stage::Verifying);
    let expected = parse_sha256(
        &std::fs::read_to_string(&sha_file)
            .map_err(|e| format!("无法读取校验文件（{e}）"))?,
    )?;
    let actual = sha256::hex_digest_file(&setup)
        .map_err(|e| format!("无法读取安装包计算哈希（{e}）"))?;
    if !actual.eq_ignore_ascii_case(&expected) {
        let _ = std::fs::remove_file(&setup);
        return Err(String::from(
            "更新安装包校验失败（SHA-256 不一致），已放弃安装",
        ));
    }
    crate::log_info!("更新：SHA-256 校验通过（{actual}）");
    Ok(setup)
}

/// 取 `.sha256` 文件的第一段 64 位十六进制。
pub fn parse_sha256(text: &str) -> Result<String, String> {
    let token = text.split_whitespace().next().unwrap_or("");
    if token.len() == 64 && token.chars().all(|c| c.is_ascii_hexdigit()) {
        Ok(token.to_ascii_lowercase())
    } else {
        Err(String::from("校验文件格式不正确"))
    }
}

/// 静默启动 NSIS 安装包。安装器会先结束正在运行的旧版本，
/// 成功后在 `.onInstSuccess` 里拉起新版本；当前进程随后退出。
pub fn run_installer(setup: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new(setup)
        .arg("/S")
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("启动安装程序失败：{e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asset_names_match_installer_contract() {
        assert_eq!(asset_name("1.16.0"), "Barline_v1.16.0_setup.exe");
        assert_eq!(sha_name("1.16.0"), "Barline_v1.16.0_setup.exe.sha256");
        assert_eq!(REG_SUBKEY, "Software\\Barline");
        assert_eq!(REG_INSTALL_DIR, "InstallDir");
        assert_eq!(EXE_NAME, "barline.exe");
    }

    #[test]
    fn version_comparison_is_strict() {
        assert!(version_gt("1.16.0", "1.15.0"));
        assert!(version_gt("v2.0.0", "1.99.99"));
        assert!(!version_gt("1.15.0", "1.15.0"));
        assert!(!version_gt("1.14.9", "1.15.0"));
        assert!(!version_gt("nightly", "1.15.0"));
        assert!(!version_gt("1.16", "1.15.0"));
    }

    #[test]
    fn sha_file_parsing() {
        let ok = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  Barline_v1.16.0_setup.exe";
        assert_eq!(
            parse_sha256(ok).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(parse_sha256("not-a-hash").is_err());
        assert!(parse_sha256(&"g".repeat(64)).is_err());
    }

    #[test]
    fn request_urls_must_be_this_release() {
        let req = InstallUpdateRequest {
            version: String::from("1.16.0"),
            setup_url: String::from(
                "https://github.com/Yi-One1/QuLan-Barline/releases/download/v1.16.0/Barline_v1.16.0_setup.exe",
            ),
            sha_url: String::from(
                "https://github.com/Yi-One1/QuLan-Barline/releases/download/v1.16.0/Barline_v1.16.0_setup.exe.sha256",
            ),
        };
        assert!(validate_request(&req, "1.15.0").is_ok());
        assert!(validate_request(&req, "1.16.0").is_err(), "同版本不能更新");

        let mut bad = req.clone();
        bad.setup_url = String::from("https://evil.example/Barline_v1.16.0_setup.exe");
        assert!(validate_request(&bad, "1.15.0").is_err());

        let mut bad_name = req;
        bad_name.version = String::from("1.16.1");
        assert!(validate_request(&bad_name, "1.15.0").is_err());
    }

    #[test]
    fn installed_detection_compares_parent_directory() {
        let root = std::env::temp_dir().join(format!(
            "barline-update-test-{}",
            std::process::id()
        ));
        let install = root.join("install");
        let portable = root.join("portable");
        std::fs::create_dir_all(&install).unwrap();
        std::fs::create_dir_all(&portable).unwrap();
        let installed_exe = install.join(EXE_NAME);
        let portable_exe = portable.join(EXE_NAME);
        std::fs::write(&installed_exe, b"x").unwrap();
        std::fs::write(&portable_exe, b"x").unwrap();

        assert!(is_installed_at(&installed_exe, Some(&install)));
        assert!(!is_installed_at(&portable_exe, Some(&install)));
        assert!(!is_installed_at(&installed_exe, None));

        let _ = std::fs::remove_dir_all(&root);
    }
}
