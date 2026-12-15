//! 安装版识别、更新包下载校验与静默安装（v1.16.0 / G6，v1.17.0 改用 GitHub digest）。
//!
//! # 边界
//!
//! * 只有**安装版**能自动替换：安装器把目录写进
//!   `HKCU\Software\Barline\InstallDir`；当前 exe 的父目录与它相同才算安装版。
//!   便携版只打开发布页，不自动安装。
//! * 优先使用 GitHub Release 资产自带的 `digest`（`sha256:<hex>`）；
//!   旧版本 / 接口缺字段时回退下载 `.sha256` 文件。两者都没有就放弃。
//! * 安装包是 NSIS 构建的，静默参数 `/S`；安装成功由安装器重新拉起程序。
//!
//! 下载走 WinHTTP，哈希用自带的 SHA-256；两者都有独立单测。

mod download;
mod sha256;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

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
pub const REPO: &str = "Yi-One1/Barline";
pub const RELEASES_PAGE: &str = "https://github.com/Yi-One1/Barline/releases";
const ASSET_PREFIX: &str = "https://github.com/Yi-One1/Barline/releases/download/";

/// 设置页发来的更新请求（资产地址由 G5 的检查结果提供）。
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallUpdateRequest {
    pub version: String,
    pub setup_url: String,
    /// GitHub 资产元数据里的 `digest`，形如 `sha256:<64 位十六进制>`；旧版本可能为空。
    #[serde(default)]
    pub digest: String,
    /// 回退用：`.sha256` 资产地址；有 digest 时可以为空。
    #[serde(default)]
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
    format!("Barline-v{version}-x64-setup.exe")
}

pub fn sha_name(version: &str) -> String {
    format!("{}.sha256", asset_name(version))
}

/// 更新包临时根：`<exe 同级>\temp`（v2.0.0 / G3），exe 目录不可写时回退系统 TEMP。
///
/// 为什么不用 `%TEMP%`：那是 C 盘，用户要求「尽量绿色」。放在程序自己的目录下，
/// 装完、下次启动就能一并清掉，也不会和别的程序抢名字。
pub fn temp_root() -> PathBuf {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| {
        if let Some(exe) = crate::platform::exe_dir() {
            let dir = exe.join("temp");
            if crate::platform::dir_is_writable(&dir) {
                return dir;
            }
        }
        crate::log_debug!("exe 目录不可写，更新包回退系统 TEMP");
        std::env::temp_dir()
    })
    .clone()
}

/// 单个版本的更新包目录：`<temp_root>\barline-update-<版本>`。
///
/// 目录名带版本，是为了让「同版本重试」能安全地整个删掉重建，
/// 而「不同版本」互不干扰（旧版本由 [`cleanup_stale`] 清）。
pub fn update_dir(version: &str) -> PathBuf {
    temp_root().join(format!("{STALE_PREFIX}{version}"))
}

/// 更新包目录的统一前缀。清理时**只认这个前缀的目录**，别的一概不碰。
const STALE_PREFIX: &str = "barline-update-";

/// 启动期清理：删掉更新临时根下所有 `barline-update-*` **目录**。
///
/// 返回 `(删掉的目录数, 失败的目录数)`。三条纪律：
/// 1. **只删目录**，且必须匹配前缀——根目录里如果有别的文件 / 目录，一个都不碰；
/// 2. 删不掉不算错（典型：安装包正在运行、文件被占用），留给下次启动；
/// 3. 根目录不存在就直接返回，不顺手把它建出来。
pub fn cleanup_stale() -> (u32, u32) {
    cleanup_stale_in(&temp_root())
}

/// [`cleanup_stale`] 的可测内核（根目录可注入）。
fn cleanup_stale_in(root: &Path) -> (u32, u32) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return (0, 0);
    };
    let mut removed = 0u32;
    let mut failed = 0u32;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with(STALE_PREFIX) {
            continue;
        }
        // 只删目录：同名的普通文件不归我们管
        let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
        if !is_dir {
            continue;
        }
        match std::fs::remove_dir_all(entry.path()) {
            Ok(()) => removed += 1,
            Err(e) => {
                failed += 1;
                crate::log_debug!("清理更新包失败（{name}）：{e}");
            }
        }
    }
    if removed > 0 {
        crate::log_info!("已清理 {removed} 个旧更新包目录（{root:?}）");
    }
    (removed, failed)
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

/// 最新发布（原生关于页「检查更新」用；旧 WebView2 页是浏览器里直接 fetch 的）。
#[derive(Debug, Clone, PartialEq)]
pub struct LatestRelease {
    /// 不带 `v` 的版本号
    pub version: String,
    pub setup_url: String,
    /// GitHub 资产元数据里的 digest（可能为空）
    pub digest: String,
    /// digest 为空时的回退校验文件地址
    pub sha_url: String,
}

const LATEST_API: &str = "https://api.github.com/repos/Yi-One1/Barline/releases/latest";
/// 发布 JSON 上限（含 release notes，正常几十 KB）。
const MAX_RELEASE_JSON: usize = 2 * 1024 * 1024;

/// 查 GitHub 最新发布：`Ok(None)` = 已是最新。
pub fn check_latest() -> Result<Option<LatestRelease>, String> {
    let body = download::get_text(LATEST_API, MAX_RELEASE_JSON)?;
    parse_latest(&body, env!("CARGO_PKG_VERSION"))
}

/// 解析 `releases/latest` 响应（拆出来便于单测）。
pub fn parse_latest(body: &str, current: &str) -> Result<Option<LatestRelease>, String> {
    let v: serde_json::Value =
        serde_json::from_str(body).map_err(|e| format!("更新信息解析失败（{e}）"))?;
    let version = v
        .get("tag_name")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim_start_matches('v')
        .to_string();
    if version.is_empty() {
        return Err(String::from("更新信息缺少版本号"));
    }
    if !version_gt(&version, current) {
        return Ok(None);
    }

    let setup_name = asset_name(&version);
    let sha_asset = sha_name(&version);
    let mut setup_url = String::new();
    let mut digest = String::new();
    let mut sha_url = String::new();
    for a in v.get("assets").and_then(|a| a.as_array()).into_iter().flatten() {
        let name = a.get("name").and_then(|n| n.as_str()).unwrap_or("");
        let url = a
            .get("browser_download_url")
            .and_then(|u| u.as_str())
            .unwrap_or("");
        if name == setup_name {
            setup_url = url.to_string();
            digest = a
                .get("digest")
                .and_then(|d| d.as_str())
                .unwrap_or("")
                .to_string();
        } else if name == sha_asset {
            sha_url = url.to_string();
        }
    }
    if setup_url.is_empty() {
        return Err(String::from("新版本没有可用的安装包，请到发布页下载"));
    }
    Ok(Some(LatestRelease { version, setup_url, digest, sha_url }))
}

/// 拒绝低版本/同版本与不匹配的资产名，防止页面被注入后乱下载。
pub fn validate_request(req: &InstallUpdateRequest, current: &str) -> Result<(), String> {
    if !version_gt(&req.version, current) {
        return Err(format!("请求的版本 {} 不比当前 {} 新", req.version, current));
    }
    validate_url(&req.setup_url, &asset_name(&req.version))?;
    if req.digest.trim().is_empty() {
        validate_url(&req.sha_url, &sha_name(&req.version))?;
    } else {
        parse_digest(&req.digest)?;
    }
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
    let dir = update_dir(&req.version);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("无法创建更新临时目录（{e}）"))?;

    let setup = dir.join(asset_name(&req.version));
    let sha_file = dir.join(sha_name(&req.version));

    on_stage(Stage::Downloading);
    download::to_file(&req.setup_url, &setup)?;

    on_stage(Stage::Verifying);
    let (expected, source) = if req.digest.trim().is_empty() {
        download::to_file(&req.sha_url, &sha_file)?;
        let text = std::fs::read_to_string(&sha_file)
            .map_err(|e| format!("无法读取校验文件（{e}）"))?;
        (parse_sha256(&text)?, ".sha256")
    } else {
        (parse_digest(&req.digest)?, "GitHub digest")
    };
    let actual = sha256::hex_digest_file(&setup)
        .map_err(|e| format!("无法读取安装包计算哈希（{e}）"))?;
    if !actual.eq_ignore_ascii_case(&expected) {
        let _ = std::fs::remove_file(&setup);
        return Err(String::from(
            "更新安装包校验失败（SHA-256 不一致），已放弃安装",
        ));
    }
    crate::log_info!("更新：SHA-256 校验通过（来源={source}，{actual}）");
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

/// 解析 GitHub 资产元数据里的 `digest`，形如 `sha256:<64 位十六进制>`。
pub fn parse_digest(text: &str) -> Result<String, String> {
    let text = text.trim();
    let (kind, hex) = text
        .split_once(':')
        .ok_or_else(|| String::from("GitHub 哈希格式不正确（缺少 sha256: 前缀）"))?;
    if !kind.eq_ignore_ascii_case("sha256") {
        return Err(String::from("GitHub 哈希不是 SHA-256"));
    }
    if hex.len() == 64 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        Ok(hex.to_ascii_lowercase())
    } else {
        Err(String::from("GitHub 哈希格式不正确（不是 64 位十六进制）"))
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

    /// `releases/latest` 的最小样例。
    fn release_json(tag: &str, asset: &str) -> String {
        format!(
            r#"{{"tag_name":"{tag}","assets":[{{"name":"{asset}","browser_download_url":"https://github.com/Yi-One1/Barline/releases/download/{tag}/{asset}","digest":"sha256:{d}"}}]}}"#,
            d = "a".repeat(64)
        )
    }

    #[test]
    fn parse_latest_reports_newer_release() {
        let body = release_json("v2.7.0", "Barline-v2.7.0-x64-setup.exe");
        let got = parse_latest(&body, "2.6.0").unwrap().unwrap();
        assert_eq!(got.version, "2.7.0");
        assert!(got.setup_url.ends_with("/Barline-v2.7.0-x64-setup.exe"));
        assert_eq!(got.digest, format!("sha256:{}", "a".repeat(64)));
    }

    #[test]
    fn parse_latest_ignores_same_or_older() {
        let body = release_json("v2.6.0", "Barline-v2.6.0-x64-setup.exe");
        assert_eq!(parse_latest(&body, "2.6.0").unwrap(), None);
        assert_eq!(parse_latest(&body, "2.7.0").unwrap(), None);
    }

    #[test]
    fn parse_latest_rejects_missing_setup_asset() {
        // 只有旧命名（无 x64 段）的资产 → 视为没有可用安装包
        let body = release_json("v2.7.0", "Barline-v2.7.0-setup.exe");
        assert!(parse_latest(&body, "2.6.0").is_err());
        assert!(parse_latest("{}", "2.6.0").is_err());
        assert!(parse_latest("not json", "2.6.0").is_err());
    }

    #[test]
    fn parse_latest_prefers_digest_and_falls_back_to_sha() {
        // 无 digest 时保留空的 digest，调用方会去下 .sha256
        let body = format!(
            r#"{{"tag_name":"v2.7.0","assets":[{{"name":"Barline-v2.7.0-x64-setup.exe","browser_download_url":"https://github.com/Yi-One1/Barline/releases/download/v2.7.0/Barline-v2.7.0-x64-setup.exe"}},{{"name":"Barline-v2.7.0-x64-setup.exe.sha256","browser_download_url":"https://github.com/Yi-One1/Barline/releases/download/v2.7.0/Barline-v2.7.0-x64-setup.exe.sha256"}}]}}"#
        );
        let got = parse_latest(&body, "2.6.0").unwrap().unwrap();
        assert!(got.digest.is_empty());
        assert!(got.sha_url.ends_with(".sha256"));
        // 与 start_update 的校验口径一致（资产名 + 版本都合规）
        let req = InstallUpdateRequest {
            version: got.version.clone(),
            setup_url: got.setup_url.clone(),
            digest: got.digest.clone(),
            sha_url: got.sha_url.clone(),
        };
        assert!(validate_request(&req, "2.6.0").is_ok());
    }

    #[test]
    fn asset_names_match_installer_contract() {
        assert_eq!(asset_name("1.16.0"), "Barline-v1.16.0-x64-setup.exe");
        assert_eq!(sha_name("1.16.0"), "Barline-v1.16.0-x64-setup.exe.sha256");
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
        let ok = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  Barline-v1.16.0-x64-setup.exe";
        assert_eq!(
            parse_sha256(ok).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(parse_sha256("not-a-hash").is_err());
        assert!(parse_sha256(&"g".repeat(64)).is_err());
    }

    #[test]
    fn digest_parsing_accepts_github_sha256() {
        let hex = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(parse_digest(&format!("sha256:{hex}")).unwrap(), hex);
        assert_eq!(
            parse_digest(&format!("SHA256:{}", hex.to_ascii_uppercase())).unwrap(),
            hex
        );
        assert!(parse_digest(&format!("md5:{hex}")).is_err());
        assert!(parse_digest("sha256:xyz").is_err());
        assert!(parse_digest("").is_err());
        assert!(parse_digest(hex).is_err(), "缺前缀必须拒绝");
    }

    #[test]
    fn request_urls_must_be_this_release() {
        let req = InstallUpdateRequest {
            version: String::from("1.16.0"),
            setup_url: String::from(
                "https://github.com/Yi-One1/Barline/releases/download/v1.16.0/Barline-v1.16.0-x64-setup.exe",
            ),
            digest: String::new(),
            sha_url: String::from(
                "https://github.com/Yi-One1/Barline/releases/download/v1.16.0/Barline-v1.16.0-x64-setup.exe.sha256",
            ),
        };
        assert!(validate_request(&req, "1.15.0").is_ok());
        assert!(validate_request(&req, "1.16.0").is_err(), "同版本不能更新");

        // 有 GitHub digest 时不再要求 .sha256 地址
        let with_digest = InstallUpdateRequest {
            digest: String::from(
                "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            ),
            sha_url: String::new(),
            ..req.clone()
        };
        assert!(validate_request(&with_digest, "1.15.0").is_ok());

        let mut bad_digest = with_digest.clone();
        bad_digest.digest = String::from("sha256:not-hex");
        assert!(validate_request(&bad_digest, "1.15.0").is_err());

        let mut bad = req.clone();
        bad.setup_url = String::from("https://evil.example/Barline-v1.16.0-x64-setup.exe");
        assert!(validate_request(&bad, "1.15.0").is_err());

        let mut bad_name = req;
        bad_name.version = String::from("1.16.1");
        assert!(validate_request(&bad_name, "1.15.0").is_err());
    }

    /// v2.5.0：更新器只认带 x64 的新资产名；旧名只给旧客户端用，新代码必须拒绝。
    #[test]
    fn old_asset_name_is_not_accepted() {
        let req = InstallUpdateRequest {
            version: String::from("1.16.0"),
            setup_url: String::from(
                "https://github.com/Yi-One1/Barline/releases/download/v1.16.0/Barline-v1.16.0-setup.exe",
            ),
            digest: String::from(
                "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            ),
            sha_url: String::new(),
        };
        assert!(
            validate_request(&req, "1.15.0").is_err(),
            "新更新器不能再接受旧资产名"
        );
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

    // ------------------------------------------- v2.0.0 G3：更新包放 exe 同级 temp

    /// 更新包临时根只能是 `<exe 同级>\temp`，不可写才回退系统 TEMP。
    #[test]
    fn update_temp_root_is_exe_temp_or_system_temp() {
        let root = temp_root();
        assert!(root.is_absolute(), "必须是绝对路径：{}", root.display());
        let from_exe = crate::platform::exe_dir().map(|e| e.join("temp"));
        assert!(
            Some(&root) == from_exe.as_ref() || root == std::env::temp_dir(),
            "更新临时根只能是 <exe>\\temp 或系统 TEMP，实际 {}",
            root.display()
        );
    }

    /// 单版本目录名带版本、挂在临时根下。
    #[test]
    fn update_dir_is_named_by_version() {
        let dir = update_dir("1.24.0");
        assert_eq!(
            dir.file_name().and_then(|n| n.to_str()),
            Some("barline-update-1.24.0"),
            "目录名必须带版本：{}",
            dir.display()
        );
        assert_eq!(dir.parent(), Some(temp_root().as_path()));
        // 不同版本互不覆盖（同版本重试才会整目录删重建）
        assert_ne!(update_dir("1.24.0"), update_dir("1.25.0"));
    }

    /// 清理只删「带前缀的目录」：别的目录、以及同名普通文件都不许碰。
    #[test]
    fn cleanup_removes_only_our_dirs() {
        let root = std::env::temp_dir().join(format!("barline_updclean_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();

        let old1 = root.join("barline-update-1.20.0");
        let old2 = root.join("barline-update-1.21.0");
        std::fs::create_dir_all(&old1).unwrap();
        std::fs::create_dir_all(&old2).unwrap();
        std::fs::write(old1.join("Barline-v1.20.0-x64-setup.exe"), b"x").unwrap();
        let other = root.join("user-folder");
        std::fs::create_dir_all(&other).unwrap();
        // 同前缀但是普通文件：不归我们管
        let decoy = root.join("barline-update-9.9.9");
        std::fs::write(&decoy, b"not a dir").unwrap();

        let (removed, failed) = cleanup_stale_in(&root);
        assert_eq!((removed, failed), (2, 0), "两个带前缀的目录都应删掉");
        assert!(!old1.exists());
        assert!(!old2.exists());
        assert!(other.exists(), "非前缀目录不许碰");
        assert!(decoy.exists(), "同前缀的普通文件不许删");

        let _ = std::fs::remove_dir_all(&root);
    }

    /// 根目录不存在：返回 (0,0)，不报错、也不顺手把目录建出来。
    #[test]
    fn cleanup_ignores_missing_root() {
        let root = std::env::temp_dir().join(format!("barline_updclean_missing_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(cleanup_stale_in(&root), (0, 0));
        assert!(!root.exists(), "清理不许创建目录");
    }
}
