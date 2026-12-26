use std::collections::HashMap;
use std::fmt;
use std::fs::{self, File};
use std::io::{Cursor, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use acliv_core::paths;
use base64::Engine as _;
use flate2::read::GzDecoder;
use minisign_verify::{PublicKey, Signature};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const APP_BUNDLE_ID: &str = "com.aicli.historyviewer";
pub const DEFAULT_FEED_URL: &str =
    "https://github.com/occva/acliv/releases/latest/download/acliv-update.json";
const TARGET_KEY: &str = "darwin-aarch64";
const MAX_FEED_BYTES: u64 = 1024 * 1024;
const MAX_ARTIFACT_BYTES: u64 = 256 * 1024 * 1024;
const MAX_EXTRACTED_BYTES: u64 = 512 * 1024 * 1024;
const MAX_ARCHIVE_ENTRIES: usize = 50_000;
const DEFAULT_MIN_MACOS: &str = "15.0";

const UPDATE_T: &[(&str, &str)] = &[
    ("不支持的平台：{}", "Unsupported platform: {}"),
    ("更新配置错误：{}", "Update configuration error: {}"),
    ("网络请求失败：{}", "Network request failed: {}"),
    ("更新元数据无效：{}", "Invalid update metadata: {}"),
    ("当前系统不兼容：{}", "Incompatible system: {}"),
    ("下载失败：{}", "Download failed: {}"),
    (
        "更新包 SHA-256 不匹配（期望 {}，实际 {}）",
        "Update package SHA-256 mismatch (expected {}, got {})",
    ),
    (
        "更新包签名校验失败：{}",
        "Update package signature verification failed: {}",
    ),
    ("解压更新包失败：{}", "Failed to extract update package: {}"),
    ("应用包校验失败：{}", "App bundle validation failed: {}"),
    ("安装失败：{}", "Installation failed: {}"),
    ("启动更新失败：{}", "Failed to launch update: {}"),
    ("版本号无效：{}", "Invalid version: {}"),
    (
        "自动更新仅支持 macOS Apple Silicon 发布包",
        "Automatic updates are only supported for macOS Apple Silicon releases",
    ),
    (
        "更新源必须是 HTTPS（调试构建允许 localhost）",
        "Update feed must use HTTPS (localhost is allowed in debug builds)",
    ),
    ("HTTP {}（{}）", "HTTP {} ({})"),
    ("更新元数据过大", "Update metadata is too large"),
    ("更新元数据不是 UTF-8：{}", "Update metadata is not valid UTF-8: {}"),
    ("JSON 解析失败：{}", "JSON parse failed: {}"),
    ("不支持的清单格式版本 {}", "Unsupported manifest format version {}"),
    ("清单版本号无效：{}", "Invalid manifest version: {}"),
    ("当前版本号无效：{}", "Invalid current version: {}"),
    ("清单缺少 {} 目标", "Manifest is missing the {} target"),
    (
        "更新包地址必须是 HTTPS（调试构建允许 localhost）",
        "Update package URL must use HTTPS (localhost is allowed in debug builds)",
    ),
    ("sha256 字段无效", "Invalid sha256 field"),
    ("缺少更新签名", "Missing update signature"),
    (
        "更新包大小超出允许范围（{} 字节）",
        "Update package size is out of range ({} bytes)",
    ),
    ("需要 macOS {} 或更高", "Requires macOS {} or later"),
    ("未配置更新公钥", "Update public key is not configured"),
    ("base64 解码失败：{}", "Base64 decoding failed: {}"),
    ("签名内容不是 UTF-8：{}", "Signature content is not valid UTF-8: {}"),
    ("公钥解析失败：{}", "Failed to parse public key: {}"),
    ("签名解析失败：{}", "Failed to parse signature: {}"),
    ("更新包条目数量过多", "Too many update package entries"),
    (
        "更新包包含不安全的路径：{}",
        "Update package contains an unsafe path: {}",
    ),
    (
        "更新包包含不支持的条目类型：{}",
        "Update package contains an unsupported entry type: {}",
    ),
    ("更新包解压后过大", "Extracted update package is too large"),
    (
        "更新包路径越界：{}",
        "Update package path escapes destination: {}",
    ),
    ("Info.plist 缺少 {}", "Info.plist is missing {}"),
    (
        "更新包内缺少 .app 应用包",
        "Update package does not contain an .app bundle",
    ),
    (
        "读取 Contents/Info.plist 失败：{}",
        "Failed to read Contents/Info.plist: {}",
    ),
    ("Info.plist 根节点不是字典", "Info.plist root is not a dictionary"),
    ("应用标识不匹配：{}", "Bundle identifier mismatch: {}"),
    ("Info.plist 版本号无效：{}", "Invalid Info.plist version: {}"),
    ("期望版本号无效：{}", "Invalid expected version: {}"),
    ("应用版本不匹配：期望 {}，实际 {}", "App version mismatch: expected {}, got {}"),
    ("CFBundleExecutable 路径无效", "Invalid CFBundleExecutable path"),
    ("缺少可执行文件：{}", "Missing executable: {}"),
    ("无法执行 codesign：{}", "Failed to run codesign: {}"),
    (
        "代码签名校验失败：{}",
        "Code signature verification failed: {}",
    ),
    (
        "无法读取签名信息：{}",
        "Failed to read signature information: {}",
    ),
    (
        "代码签名 TeamIdentifier 不匹配（期望 {}）",
        "Code signature TeamIdentifier mismatch (expected {})",
    ),
    (
        "读取解压目录失败：{}",
        "Failed to read extracted directory: {}",
    ),
    (
        "更新包应包含且仅包含一个 .app，实际 {} 个",
        "Update package must contain exactly one .app, found {}",
    ),
    ("更新包地址不是 HTTPS", "Update package URL is not HTTPS"),
    (
        "创建更新目录失败：{}",
        "Failed to create updates directory: {}",
    ),
    (
        "创建暂存目录失败：{}",
        "Failed to create staging directory: {}",
    ),
    ("更新包过大（{} 字节）", "Update package is too large ({} bytes)"),
    (
        "创建下载文件失败：{}",
        "Failed to create download file: {}",
    ),
    (
        "更新包超过最大允许大小",
        "Update package exceeds the maximum allowed size",
    ),
    (
        "下载内容超过声明的文件大小",
        "Download exceeded the declared file size",
    ),
    ("写入更新包失败：{}", "Failed to write update package: {}"),
    (
        "落盘更新包失败：{}",
        "Failed to flush update package to disk: {}",
    ),
    (
        "文件不完整：期望 {} 字节，实际下载 {} 字节",
        "Incomplete file: expected {} bytes, downloaded {} bytes",
    ),
    ("读取更新包失败：{}", "Failed to read update package: {}"),
    (
        "创建解压目录失败：{}",
        "Failed to create extraction directory: {}",
    ),
    ("无法确定应用路径：{}", "Failed to determine app path: {}"),
    (
        "当前不是从 .app 安装包运行，无法自动替换应用",
        "Not running from an installed .app bundle; automatic replacement is unavailable",
    ),
    ("复制应用包失败：{}", "Failed to copy app bundle: {}"),
    ("复制应用包失败", "Failed to copy app bundle"),
    ("暂存的应用包不存在", "Staged app bundle does not exist"),
    (
        "无法确定应用安装目录",
        "Failed to determine app installation directory",
    ),
    ("应用目录不可写：{}", "App directory is not writable: {}"),
    ("应用目录名称无效", "Invalid app directory name"),
    ("写入更新脚本失败：{}", "Failed to write update script: {}"),
    ("设置脚本权限失败：{}", "Failed to set script permissions: {}"),
    (
        "写入待更新状态失败：{}",
        "Failed to write pending update state: {}",
    ),
    ("启动更新脚本失败：{}", "Failed to start update script: {}"),
];

fn t(zh: &'static str) -> &'static str {
    crate::i18n::tr(UPDATE_T, zh)
}

#[derive(Debug)]
pub enum UpdateError {
    UnsupportedPlatform(String),
    Config(String),
    Network(String),
    Metadata(String),
    IncompatibleSystem(String),
    Download(String),
    DigestMismatch { expected: String, actual: String },
    Signature(String),
    Extract(String),
    BundleValidation(String),
    NotInstalled(String),
    Install(String),
}

impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedPlatform(m) => {
                write!(f, "{}", crate::i18n::format(UPDATE_T, "不支持的平台：{}", &[&m]))
            }
            Self::Config(m) => {
                write!(f, "{}", crate::i18n::format(UPDATE_T, "更新配置错误：{}", &[&m]))
            }
            Self::Network(m) => {
                write!(f, "{}", crate::i18n::format(UPDATE_T, "网络请求失败：{}", &[&m]))
            }
            Self::Metadata(m) => {
                write!(f, "{}", crate::i18n::format(UPDATE_T, "更新元数据无效：{}", &[&m]))
            }
            Self::IncompatibleSystem(m) => {
                write!(f, "{}", crate::i18n::format(UPDATE_T, "当前系统不兼容：{}", &[&m]))
            }
            Self::Download(m) => {
                write!(f, "{}", crate::i18n::format(UPDATE_T, "下载失败：{}", &[&m]))
            }
            Self::DigestMismatch { expected, actual } => {
                write!(
                    f,
                    "{}",
                    crate::i18n::format(
                        UPDATE_T,
                        "更新包 SHA-256 不匹配（期望 {}，实际 {}）",
                        &[&expected, &actual],
                    )
                )
            }
            Self::Signature(m) => {
                write!(
                    f,
                    "{}",
                    crate::i18n::format(UPDATE_T, "更新包签名校验失败：{}", &[&m])
                )
            }
            Self::Extract(m) => {
                write!(f, "{}", crate::i18n::format(UPDATE_T, "解压更新包失败：{}", &[&m]))
            }
            Self::BundleValidation(m) => {
                write!(f, "{}", crate::i18n::format(UPDATE_T, "应用包校验失败：{}", &[&m]))
            }
            Self::NotInstalled(m) => {
                write!(f, "{}", crate::i18n::format(UPDATE_T, "安装失败：{}", &[&m]))
            }
            Self::Install(m) => {
                write!(f, "{}", crate::i18n::format(UPDATE_T, "启动更新失败：{}", &[&m]))
            }
        }
    }
}

impl std::error::Error for UpdateError {}

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub version: String,
    pub notes: Option<String>,
    pub pub_date: Option<String>,
    pub url: String,
    pub sha256: String,
    pub signature: String,
    pub size: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct StagedUpdate {
    pub version: String,
    pub app_path: PathBuf,
}

#[derive(Debug)]
pub enum CheckResult {
    UpToDate { latest: String },
    Available(UpdateInfo),
}

#[derive(Debug, Deserialize)]
struct Feed {
    #[serde(default = "default_format")]
    format: u32,
    version: String,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    pub_date: Option<String>,
    #[serde(default)]
    min_os: Option<String>,
    targets: HashMap<String, TargetAsset>,
}

fn default_format() -> u32 {
    1
}

#[derive(Debug, Deserialize)]
struct TargetAsset {
    url: String,
    sha256: String,
    signature: String,
    #[serde(default)]
    size: Option<u64>,
}

#[derive(Debug, Serialize, Deserialize)]
struct PendingUpdate {
    version: String,
}

fn normalize_version(value: &str) -> String {
    value.trim().trim_start_matches('v').to_string()
}

fn parse_pair(value: &str) -> Result<(u32, u32), UpdateError> {
    let mut parts = value.trim().split('.');
    let major = parts
        .next()
        .and_then(|v| v.parse::<u32>().ok())
        .ok_or_else(|| {
            UpdateError::Metadata(crate::i18n::format(
                UPDATE_T,
                "版本号无效：{}",
                &[&value],
            ))
        })?;
    let minor = parts
        .next()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(0);
    Ok((major, minor))
}

fn current_macos_version() -> Option<(u32, u32)> {
    #[cfg(target_os = "macos")]
    {
        let output = Command::new("/usr/bin/sw_vers")
            .arg("-productVersion")
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let text = String::from_utf8(output.stdout).ok()?;
        parse_pair(&text).ok()
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

fn is_trusted_url(url: &str) -> bool {
    if url.starts_with("https://") {
        return true;
    }
    if cfg!(debug_assertions) {
        let lower = url.to_ascii_lowercase();
        return lower.starts_with("http://127.0.0.1:") || lower.starts_with("http://localhost:");
    }
    false
}

pub fn check(current_version: &str) -> Result<CheckResult, UpdateError> {
    if !cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        return Err(UpdateError::UnsupportedPlatform(
            t("自动更新仅支持 macOS Apple Silicon 发布包").to_string(),
        ));
    }
    let feed_url = {
        #[cfg(debug_assertions)]
        {
            std::env::var("ACLIV_UPDATE_FEED_URL")
                .ok()
                .filter(|v| !v.trim().is_empty())
                .unwrap_or_else(|| {
                    option_env!("ACLIV_UPDATE_FEED_URL")
                        .map(str::to_string)
                        .unwrap_or_else(|| DEFAULT_FEED_URL.to_string())
                })
        }
        #[cfg(not(debug_assertions))]
        {
            option_env!("ACLIV_UPDATE_FEED_URL")
                .map(str::to_string)
                .unwrap_or_else(|| DEFAULT_FEED_URL.to_string())
        }
    };
    if !is_trusted_url(&feed_url) {
        return Err(UpdateError::Config(
            t("更新源必须是 HTTPS（调试构建允许 localhost）").to_string(),
        ));
    }
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(20))
        .connect_timeout(Duration::from_secs(10))
        .user_agent(format!("acliv/{}", current_version))
        .build()
        .map_err(|e| UpdateError::Network(e.to_string()))?;
    let response = client
        .get(&feed_url)
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .map_err(|e| UpdateError::Network(e.to_string()))?;
    if !response.status().is_success() {
        return Err(UpdateError::Network(crate::i18n::format(
            UPDATE_T,
            "HTTP {}（{}）",
            &[&response.status(), &feed_url],
        )));
    }
    if let Some(len) = response.content_length() {
        if len > MAX_FEED_BYTES {
            return Err(UpdateError::Metadata(t("更新元数据过大").to_string()));
        }
    }
    let mut body = Vec::new();
    response
        .take(MAX_FEED_BYTES + 1)
        .read_to_end(&mut body)
        .map_err(|e| UpdateError::Network(e.to_string()))?;
    if body.len() as u64 > MAX_FEED_BYTES {
        return Err(UpdateError::Metadata(t("更新元数据过大").to_string()));
    }
    let text = std::str::from_utf8(&body)
        .map_err(|e| {
            UpdateError::Metadata(crate::i18n::format(
                UPDATE_T,
                "更新元数据不是 UTF-8：{}",
                &[&e],
            ))
        })?;
    parse_feed(text, current_version, current_macos_version())
}

fn parse_feed(
    text: &str,
    current_version: &str,
    os_version: Option<(u32, u32)>,
) -> Result<CheckResult, UpdateError> {
    let feed: Feed = serde_json::from_str(text)
        .map_err(|e| {
            UpdateError::Metadata(crate::i18n::format(
                UPDATE_T,
                "JSON 解析失败：{}",
                &[&e],
            ))
        })?;
    if feed.format != 1 {
        return Err(UpdateError::Metadata(crate::i18n::format(
            UPDATE_T,
            "不支持的清单格式版本 {}",
            &[&feed.format],
        )));
    }
    let latest = Version::parse(&normalize_version(&feed.version)).map_err(|e| {
        UpdateError::Metadata(crate::i18n::format(
            UPDATE_T,
            "清单版本号无效：{}",
            &[&e],
        ))
    })?;
    let current = Version::parse(&normalize_version(current_version)).map_err(|e| {
        UpdateError::Metadata(crate::i18n::format(
            UPDATE_T,
            "当前版本号无效：{}",
            &[&e],
        ))
    })?;
    let target = feed
        .targets
        .get(TARGET_KEY)
        .ok_or_else(|| {
            UpdateError::Metadata(crate::i18n::format(
                UPDATE_T,
                "清单缺少 {} 目标",
                &[&TARGET_KEY],
            ))
        })?;
    if !is_trusted_url(&target.url) {
        return Err(UpdateError::Metadata(
            t("更新包地址必须是 HTTPS（调试构建允许 localhost）").to_string(),
        ));
    }
    if target.sha256.len() != 64 || !target.sha256.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(UpdateError::Metadata(t("sha256 字段无效").to_string()));
    }
    if target.signature.trim().is_empty() {
        return Err(UpdateError::Metadata(t("缺少更新签名").to_string()));
    }
    if let Some(size) = target.size {
        if size == 0 || size > MAX_ARTIFACT_BYTES {
            return Err(UpdateError::Metadata(crate::i18n::format(
                UPDATE_T,
                "更新包大小超出允许范围（{} 字节）",
                &[&size],
            )));
        }
    }
    let min_os = feed.min_os.as_deref().unwrap_or(DEFAULT_MIN_MACOS);
    let min_pair = parse_pair(min_os)?;
    if let Some(os) = os_version {
        if os < min_pair {
            return Err(UpdateError::IncompatibleSystem(crate::i18n::format(
                UPDATE_T,
                "需要 macOS {} 或更高",
                &[&min_os],
            )));
        }
    }
    if latest <= current {
        return Ok(CheckResult::UpToDate {
            latest: latest.to_string(),
        });
    }
    Ok(CheckResult::Available(UpdateInfo {
        version: latest.to_string(),
        notes: feed.notes,
        pub_date: feed.pub_date,
        url: target.url.clone(),
        sha256: target.sha256.to_ascii_lowercase(),
        signature: target.signature.trim().to_string(),
        size: target.size,
    }))
}

fn updater_pubkey() -> Result<String, UpdateError> {
    #[cfg(debug_assertions)]
    if let Ok(value) = std::env::var("ACLIV_UPDATER_PUBKEY") {
        if !value.trim().is_empty() {
            return Ok(value.trim().to_string());
        }
    }
    if let Some(value) = option_env!("ACLIV_UPDATER_PUBKEY") {
        if !value.trim().is_empty() {
            return Ok(value.trim().to_string());
        }
    }
    let key = include_str!("../../resources/updater-pubkey.txt").trim();
    if key.is_empty() || key.contains("{{") {
        return Err(UpdateError::Config(t("未配置更新公钥").to_string()));
    }
    Ok(key.to_string())
}

fn decode_minisign_text(value: &str) -> Result<String, UpdateError> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(value.trim())
        .map_err(|e| {
            UpdateError::Signature(crate::i18n::format(
                UPDATE_T,
                "base64 解码失败：{}",
                &[&e],
            ))
        })?;
    String::from_utf8(bytes).map_err(|e| {
        UpdateError::Signature(crate::i18n::format(
            UPDATE_T,
            "签名内容不是 UTF-8：{}",
            &[&e],
        ))
    })
}

fn verify_signature(data: &[u8], signature: &str, pubkey: &str) -> Result<(), UpdateError> {
    let pubkey_text = decode_minisign_text(pubkey)?;
    let public_key = PublicKey::decode(&pubkey_text).map_err(|e| {
        UpdateError::Signature(crate::i18n::format(
            UPDATE_T,
            "公钥解析失败：{}",
            &[&e],
        ))
    })?;
    let signature_text = decode_minisign_text(signature)?;
    let parsed = Signature::decode(&signature_text).map_err(|e| {
        UpdateError::Signature(crate::i18n::format(
            UPDATE_T,
            "签名解析失败：{}",
            &[&e],
        ))
    })?;
    public_key
        .verify(data, &parsed, true)
        .map_err(|e| UpdateError::Signature(e.to_string()))
}

fn validate_relative_path(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && path
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
}

fn extract_archive(data: &[u8], destination: &Path) -> Result<(), UpdateError> {
    let decoder = GzDecoder::new(Cursor::new(data));
    let mut archive = tar::Archive::new(decoder);
    let entries = archive
        .entries()
        .map_err(|e| UpdateError::Extract(e.to_string()))?;
    let mut total = 0u64;
    let mut count = 0usize;
    for entry in entries {
        let mut entry = entry.map_err(|e| UpdateError::Extract(e.to_string()))?;
        count += 1;
        if count > MAX_ARCHIVE_ENTRIES {
            return Err(UpdateError::Extract(t("更新包条目数量过多").to_string()));
        }
        let path = entry
            .path()
            .map_err(|e| UpdateError::Extract(e.to_string()))?
            .to_path_buf();
        if !validate_relative_path(&path) {
            return Err(UpdateError::Extract(crate::i18n::format(
                UPDATE_T,
                "更新包包含不安全的路径：{}",
                &[&path.display()],
            )));
        }
        let kind = entry.header().entry_type();
        if !(kind.is_file() || kind.is_dir()) {
            return Err(UpdateError::Extract(crate::i18n::format(
                UPDATE_T,
                "更新包包含不支持的条目类型：{}",
                &[&path.display()],
            )));
        }
        total = total.saturating_add(entry.size());
        if total > MAX_EXTRACTED_BYTES {
            return Err(UpdateError::Extract(t("更新包解压后过大").to_string()));
        }
        let unpacked = entry
            .unpack_in(destination)
            .map_err(|e| UpdateError::Extract(e.to_string()))?;
        if !unpacked {
            return Err(UpdateError::Extract(crate::i18n::format(
                UPDATE_T,
                "更新包路径越界：{}",
                &[&path.display()],
            )));
        }
    }
    Ok(())
}

fn plist_string(dict: &plist::Dictionary, key: &str) -> Result<String, UpdateError> {
    dict.get(key)
        .and_then(|v| v.as_string())
        .map(str::to_string)
        .ok_or_else(|| {
            UpdateError::BundleValidation(crate::i18n::format(
                UPDATE_T,
                "Info.plist 缺少 {}",
                &[&key],
            ))
        })
}

fn validate_bundle(app: &Path, version: &str) -> Result<(), UpdateError> {
    if app.extension().and_then(|e| e.to_str()) != Some("app") || !app.is_dir() {
        return Err(UpdateError::BundleValidation(
            t("更新包内缺少 .app 应用包").to_string(),
        ));
    }
    let info_path = app.join("Contents/Info.plist");
    let value = plist::Value::from_file(&info_path).map_err(|e| {
        UpdateError::BundleValidation(crate::i18n::format(
            UPDATE_T,
            "读取 Contents/Info.plist 失败：{}",
            &[&e],
        ))
    })?;
    let dict = value
        .as_dictionary()
        .ok_or_else(|| {
            UpdateError::BundleValidation(t("Info.plist 根节点不是字典").to_string())
        })?;
    let bundle_id = plist_string(dict, "CFBundleIdentifier")?;
    if bundle_id != APP_BUNDLE_ID {
        return Err(UpdateError::BundleValidation(crate::i18n::format(
            UPDATE_T,
            "应用标识不匹配：{}",
            &[&bundle_id],
        )));
    }
    let bundle_version = plist_string(dict, "CFBundleShortVersionString")?;
    let actual = Version::parse(&normalize_version(&bundle_version)).map_err(|e| {
        UpdateError::BundleValidation(crate::i18n::format(
            UPDATE_T,
            "Info.plist 版本号无效：{}",
            &[&e],
        ))
    })?;
    let expected = Version::parse(&normalize_version(version)).map_err(|e| {
        UpdateError::BundleValidation(crate::i18n::format(
            UPDATE_T,
            "期望版本号无效：{}",
            &[&e],
        ))
    })?;
    if actual != expected {
        return Err(UpdateError::BundleValidation(crate::i18n::format(
            UPDATE_T,
            "应用版本不匹配：期望 {}，实际 {}",
            &[&expected, &actual],
        )));
    }
    let executable = plist_string(dict, "CFBundleExecutable")?;
    if executable.contains('/') || executable.contains("..") {
        return Err(UpdateError::BundleValidation(
            t("CFBundleExecutable 路径无效").to_string(),
        ));
    }
    let exe_path = app.join("Contents/MacOS").join(&executable);
    if !exe_path.is_file() {
        return Err(UpdateError::BundleValidation(crate::i18n::format(
            UPDATE_T,
            "缺少可执行文件：{}",
            &[&exe_path.display()],
        )));
    }
    verify_codesign_if_configured(app)?;
    Ok(())
}

fn verify_codesign_if_configured(app: &Path) -> Result<(), UpdateError> {
    let team_id = option_env!("ACLIV_EXPECTED_TEAM_ID")
        .map(str::to_string)
        .or_else(|| {
            #[cfg(debug_assertions)]
            {
                std::env::var("ACLIV_EXPECTED_TEAM_ID").ok()
            }
            #[cfg(not(debug_assertions))]
            {
                None
            }
        })
        .filter(|v| !v.trim().is_empty());
    let Some(team_id) = team_id else {
        return Ok(());
    };
    let code_sign = Command::new("/usr/bin/codesign")
        .args(["--verify", "--deep", "--strict"])
        .arg(app)
        .output()
        .map_err(|e| {
            UpdateError::Install(crate::i18n::format(
                UPDATE_T,
                "无法执行 codesign：{}",
                &[&e],
            ))
        })?;
    if !code_sign.status.success() {
        let stderr = String::from_utf8_lossy(&code_sign.stderr);
        return Err(UpdateError::BundleValidation(crate::i18n::format(
            UPDATE_T,
            "代码签名校验失败：{}",
            &[&stderr.trim()],
        )));
    }
    let details = Command::new("/usr/bin/codesign")
        .args(["-dv", "--verbose=4"])
        .arg(app)
        .output()
        .map_err(|e| {
            UpdateError::Install(crate::i18n::format(
                UPDATE_T,
                "无法读取签名信息：{}",
                &[&e],
            ))
        })?;
    let text = String::from_utf8_lossy(&details.stderr);
    let expected = format!("TeamIdentifier={}", team_id.trim());
    if !text.lines().any(|line| line.trim() == expected) {
        return Err(UpdateError::BundleValidation(crate::i18n::format(
            UPDATE_T,
            "代码签名 TeamIdentifier 不匹配（期望 {}）",
            &[&team_id],
        )));
    }
    Ok(())
}

fn find_and_validate_app(extract_dir: &Path, version: &str) -> Result<PathBuf, UpdateError> {
    let mut apps = Vec::new();
    for entry in fs::read_dir(extract_dir)
        .map_err(|e| {
            UpdateError::BundleValidation(crate::i18n::format(
                UPDATE_T,
                "读取解压目录失败：{}",
                &[&e],
            ))
        })?
    {
        let entry = entry.map_err(|e| UpdateError::BundleValidation(e.to_string()))?;
        let path = entry.path();
        let is_app = path.is_dir() && path.extension().and_then(|e| e.to_str()) == Some("app");
        if is_app {
            apps.push(path);
        }
    }
    if apps.len() != 1 {
        return Err(UpdateError::BundleValidation(crate::i18n::format(
            UPDATE_T,
            "更新包应包含且仅包含一个 .app，实际 {} 个",
            &[&apps.len()],
        )));
    }
    let app = apps.remove(0);
    validate_bundle(&app, version)?;
    Ok(app)
}

pub fn download_and_stage(
    info: &UpdateInfo,
    progress: &AtomicU64,
) -> Result<StagedUpdate, UpdateError> {
    if !is_trusted_url(&info.url) {
        return Err(UpdateError::Config(
            t("更新包地址不是 HTTPS").to_string(),
        ));
    }
    let pubkey = updater_pubkey()?;
    let updates_dir = paths::app_data_dir().join("updates");
    fs::create_dir_all(&updates_dir).map_err(|e| {
        UpdateError::Download(crate::i18n::format(
            UPDATE_T,
            "创建更新目录失败：{}",
            &[&e],
        ))
    })?;
    cleanup_stale_staging(&updates_dir);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let staging_dir = updates_dir.join(format!("staging-{}-{stamp}", info.version));
    fs::create_dir_all(&staging_dir).map_err(|e| {
        UpdateError::Download(crate::i18n::format(
            UPDATE_T,
            "创建暂存目录失败：{}",
            &[&e],
        ))
    })?;
    let artifact_path = staging_dir.join("ACLIV-update.tar.gz");

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(15 * 60))
        .connect_timeout(Duration::from_secs(20))
        .user_agent(format!("acliv/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| UpdateError::Network(e.to_string()))?;
    let mut response = client
        .get(&info.url)
        .header(reqwest::header::ACCEPT, "application/octet-stream")
        .send()
        .map_err(|e| UpdateError::Network(e.to_string()))?;
    if !response.status().is_success() {
        return Err(UpdateError::Download(format!("HTTP {}", response.status())));
    }
    let content_length = response.content_length();
    let expected_size = info.size.or(content_length);
    if let Some(size) = expected_size {
        if size > MAX_ARTIFACT_BYTES {
            return Err(UpdateError::Metadata(crate::i18n::format(
                UPDATE_T,
                "更新包过大（{} 字节）",
                &[&size],
            )));
        }
    }

    let mut file = File::create(&artifact_path).map_err(|e| {
        UpdateError::Download(crate::i18n::format(
            UPDATE_T,
            "创建下载文件失败：{}",
            &[&e],
        ))
    })?;
    let mut downloaded = 0u64;
    progress.store(0, Ordering::Relaxed);
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let read = response
            .read(&mut buffer)
            .map_err(|e| UpdateError::Download(e.to_string()))?;
        if read == 0 {
            break;
        }
        downloaded = downloaded.saturating_add(read as u64);
        if downloaded > MAX_ARTIFACT_BYTES {
            return Err(UpdateError::Download(
                t("更新包超过最大允许大小").to_string(),
            ));
        }
        if let Some(expected) = expected_size {
            if downloaded > expected {
                return Err(UpdateError::Download(
                    t("下载内容超过声明的文件大小").to_string(),
                ));
            }
        }
        file.write_all(&buffer[..read]).map_err(|e| {
            UpdateError::Download(crate::i18n::format(
                UPDATE_T,
                "写入更新包失败：{}",
                &[&e],
            ))
        })?;
        progress.store(downloaded, Ordering::Relaxed);
    }
    file.sync_all().map_err(|e| {
        UpdateError::Download(crate::i18n::format(
            UPDATE_T,
            "落盘更新包失败：{}",
            &[&e],
        ))
    })?;
    drop(file);
    if let Some(expected) = expected_size {
        if downloaded != expected {
            return Err(UpdateError::Download(crate::i18n::format(
                UPDATE_T,
                "文件不完整：期望 {} 字节，实际下载 {} 字节",
                &[&expected, &downloaded],
            )));
        }
    }

    let data = fs::read(&artifact_path).map_err(|e| {
        UpdateError::Download(crate::i18n::format(
            UPDATE_T,
            "读取更新包失败：{}",
            &[&e],
        ))
    })?;
    if data.len() as u64 > MAX_ARTIFACT_BYTES {
        return Err(UpdateError::Download(
            t("更新包超过最大允许大小").to_string(),
        ));
    }
    let actual = hex::encode(Sha256::digest(&data));
    if !actual.eq_ignore_ascii_case(&info.sha256) {
        return Err(UpdateError::DigestMismatch {
            expected: info.sha256.clone(),
            actual,
        });
    }
    verify_signature(&data, &info.signature, &pubkey)?;
    let extract_dir = staging_dir.join("extracted");
    fs::create_dir_all(&extract_dir).map_err(|e| {
        UpdateError::Extract(crate::i18n::format(
            UPDATE_T,
            "创建解压目录失败：{}",
            &[&e],
        ))
    })?;
    extract_archive(&data, &extract_dir)?;
    drop(data);
    let _ = fs::remove_file(&artifact_path);
    let app_path = find_and_validate_app(&extract_dir, &info.version)?;
    let _ = &staging_dir;
    Ok(StagedUpdate {
        version: info.version.clone(),
        app_path,
    })
}

fn cleanup_stale_staging(updates_dir: &Path) {
    let Ok(entries) = fs::read_dir(updates_dir) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if !name.starts_with("staging-") {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            let old = entry
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|m| now.duration_since(m).ok())
                .is_some_and(|age| age > Duration::from_secs(24 * 60 * 60));
            if old {
                let _ = fs::remove_dir_all(path);
            }
        }
    }
}

/// Drop the callback without calling it if the main window fails to start.
pub fn prepare_update_on_startup() -> Option<impl FnOnce()> {
    let updates_dir = paths::app_data_dir().join("updates");
    if !updates_dir.is_dir() {
        return None;
    }
    cleanup_stale_staging(&updates_dir);
    pending_confirmation(&updates_dir)
}

fn current_app_bundle() -> Result<PathBuf, UpdateError> {
    let exe = std::env::current_exe().map_err(|e| {
        UpdateError::NotInstalled(crate::i18n::format(
            UPDATE_T,
            "无法确定应用路径：{}",
            &[&e],
        ))
    })?;
    let mut cursor = exe.as_path();
    while let Some(path) = cursor.parent() {
        if path.extension().and_then(|e| e.to_str()) == Some("app") && path.is_dir() {
            return Ok(path.to_path_buf());
        }
        cursor = path;
    }
    Err(UpdateError::NotInstalled(
        t("当前不是从 .app 安装包运行，无法自动替换应用").to_string(),
    ))
}

fn copy_bundle(source: &Path, destination: &Path) -> Result<(), UpdateError> {
    if let Some(parent) = destination.parent() {
        let _ = fs::remove_dir_all(destination);
        let _ = fs::create_dir_all(parent);
    }
    let ditto = Command::new("/usr/bin/ditto")
        .arg(source)
        .arg(destination)
        .status();
    if let Ok(status) = ditto {
        if status.success() {
            return Ok(());
        }
    }
    let status = Command::new("/bin/cp")
        .args(["-R", "-p"])
        .arg(source)
        .arg(destination)
        .status()
        .map_err(|e| {
            UpdateError::Install(crate::i18n::format(
                UPDATE_T,
                "复制应用包失败：{}",
                &[&e],
            ))
        })?;
    if !status.success() {
        return Err(UpdateError::Install(t("复制应用包失败").to_string()));
    }
    Ok(())
}

const APPLY_SCRIPT: &str = r#"#!/bin/sh
set -u
OLD_PID="$1"
STAGED="$2"
TARGET="$3"
BACKUP="$4"
VERSION="$5"
CONFIRM="$6"
PENDING="$7"
LOG="$8"

log() {
  printf '%s %s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$*" >> "$LOG"
}

while kill -0 "$OLD_PID" 2>/dev/null; do
  sleep 0.2
done

trap 'rm -f "$PENDING" "$CONFIRM"' EXIT
if ! rm -f "$CONFIRM"; then
  log "failed to clear previous startup confirmation"
  exit 1
fi
rm -rf "$BACKUP" 2>/dev/null || true

if [ -e "$TARGET" ]; then
  if ! mv "$TARGET" "$BACKUP"; then
    log "failed to move existing app to backup"
    exit 1
  fi
fi

if ! mv "$STAGED" "$TARGET"; then
  log "failed to move staged app into place"
  [ -e "$BACKUP" ] && mv "$BACKUP" "$TARGET"
  exit 1
fi

log "installed $VERSION, launching"
/usr/bin/open -n "$TARGET" >> "$LOG" 2>&1 || true

i=0
while [ "$i" -lt 120 ]; do
  if [ -f "$CONFIRM" ] && [ "$(cat "$CONFIRM")" = "$VERSION" ]; then
    log "startup confirmed, removing backup"
    rm -rf "$BACKUP"
    exit 0
  fi
  sleep 0.25
  i=$((i + 1))
done

log "new version did not confirm startup, restoring previous app"
rm -f "$PENDING"
pkill -f "$TARGET/Contents/MacOS/" 2>/dev/null || true
sleep 0.5
rm -rf "$TARGET"
if [ -e "$BACKUP" ]; then
  mv "$BACKUP" "$TARGET"
  /usr/bin/open -n "$TARGET" >> "$LOG" 2>&1 || true
fi
exit 1
"#;

pub fn schedule_install_and_quit(staged: &StagedUpdate) -> Result<(), UpdateError> {
    if !staged.app_path.is_dir() {
        return Err(UpdateError::Install(
            t("暂存的应用包不存在").to_string(),
        ));
    }
    let target = current_app_bundle()?;
    let parent = target
        .parent()
        .ok_or_else(|| {
            UpdateError::NotInstalled(t("无法确定应用安装目录").to_string())
        })?;
    let probe = parent.join(format!(".acliv-update-probe-{}", std::process::id()));
    fs::write(&probe, b"probe").map_err(|e| {
        UpdateError::NotInstalled(crate::i18n::format(
            UPDATE_T,
            "应用目录不可写：{}",
            &[&e],
        ))
    })?;
    let _ = fs::remove_file(&probe);

    let updates_dir = paths::app_data_dir().join("updates");
    fs::create_dir_all(&updates_dir).map_err(|e| {
        UpdateError::Install(crate::i18n::format(
            UPDATE_T,
            "创建更新目录失败：{}",
            &[&e],
        ))
    })?;
    let script_path = updates_dir.join("apply-update.sh");
    let log_path = updates_dir.join("apply-update.log");
    let pending_path = updates_dir.join("pending-update.json");
    let confirm_path = updates_dir.join("update-confirmed");

    let file_name = target
        .file_name()
        .and_then(|v| v.to_str())
        .ok_or_else(|| UpdateError::NotInstalled(t("应用目录名称无效").to_string()))?;
    let staged_next_to_target = parent.join(format!(".{file_name}.update-staged"));
    let backup = parent.join(format!(".{file_name}.previous"));
    copy_bundle(&staged.app_path, &staged_next_to_target)?;

    let write_result = (|| -> Result<(), UpdateError> {
        fs::write(&script_path, APPLY_SCRIPT).map_err(|e| {
            UpdateError::Install(crate::i18n::format(
                UPDATE_T,
                "写入更新脚本失败：{}",
                &[&e],
            ))
        })?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&script_path, fs::Permissions::from_mode(0o755)).map_err(|e| {
                UpdateError::Install(crate::i18n::format(
                    UPDATE_T,
                    "设置脚本权限失败：{}",
                    &[&e],
                ))
            })?;
        }
        let _ = fs::remove_file(&confirm_path);
        let pending = PendingUpdate {
            version: staged.version.clone(),
        };
        fs::write(
            &pending_path,
            serde_json::to_vec(&pending).unwrap_or_else(|_| b"{}".to_vec()),
        )
        .map_err(|e| {
            UpdateError::Install(crate::i18n::format(
                UPDATE_T,
                "写入待更新状态失败：{}",
                &[&e],
            ))
        })?;
        let mut command = Command::new("/bin/sh");
        command
            .arg(&script_path)
            .arg(std::process::id().to_string())
            .arg(&staged_next_to_target)
            .arg(&target)
            .arg(&backup)
            .arg(&staged.version)
            .arg(&confirm_path)
            .arg(&pending_path)
            .arg(&log_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        command
            .spawn()
            .map_err(|e| {
                UpdateError::Install(crate::i18n::format(
                    UPDATE_T,
                    "启动更新脚本失败：{}",
                    &[&e],
                ))
            })?;
        Ok(())
    })();
    if write_result.is_err() {
        let _ = fs::remove_dir_all(&staged_next_to_target);
        let _ = fs::remove_file(&pending_path);
    }
    write_result
}

fn pending_confirmation(updates_dir: &Path) -> Option<impl FnOnce() + 'static> {
    let confirm_path = updates_dir.join("update-confirmed");
    let _ = fs::remove_file(&confirm_path);
    let pending_path = updates_dir.join("pending-update.json");
    if !pending_path.is_file() {
        return None;
    }
    Some(move || {
        // The helper may have timed out and withdrawn the request while we were drawing.
        let Ok(text) = fs::read_to_string(&pending_path) else {
            return;
        };
        let version = env!("CARGO_PKG_VERSION");
        match serde_json::from_str::<PendingUpdate>(&text) {
            Ok(pending) if pending.version == version => {
                if let Err(error) = fs::write(&confirm_path, version) {
                    eprintln!("acliv: failed to confirm update startup: {error}");
                }
            }
            _ => {
                let _ = fs::remove_file(&pending_path);
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(version: &str, min_os: &str, sha: &str, url: &str) -> String {
        format!(
            r#"{{
              "format": 1,
              "version": "{version}",
              "notes": "test notes",
              "pub_date": "2026-12-24T00:00:00Z",
              "min_os": "{min_os}",
              "targets": {{
                "darwin-aarch64": {{
                  "url": "{url}",
                  "sha256": "{sha}",
                  "signature": "dGVzdA==",
                  "size": 123
                }}
              }}
            }}"#
        )
    }

    #[test]
    fn parse_feed_offers_newer_arm64_release() {
        let sha = "a".repeat(64);
        let text = feed(
            "v1.2.3",
            "15.0",
            &sha,
            "https://example.invalid/acliv.tar.gz",
        );
        match parse_feed(&text, "1.0.30", Some((15, 0))).unwrap() {
            CheckResult::Available(info) => {
                assert_eq!(info.version, "1.2.3");
                assert_eq!(info.sha256, sha);
                assert_eq!(info.size, Some(123));
            }
            other => panic!("expected update, got {other:?}"),
        }
    }

    #[test]
    fn parse_feed_reports_up_to_date_and_system_mismatch() {
        let sha = "b".repeat(64);
        let url = "https://example.invalid/acliv.tar.gz";
        let same = feed("1.0.30", "15.0", &sha, url);
        assert!(matches!(
            parse_feed(&same, "1.0.30", Some((15, 0))).unwrap(),
            CheckResult::UpToDate { .. }
        ));
        let newer = feed("1.0.31", "15.0", &sha, url);
        assert!(matches!(
            parse_feed(&newer, "1.0.30", Some((14, 7))).unwrap_err(),
            UpdateError::IncompatibleSystem(_)
        ));
    }

    #[test]
    fn parse_feed_rejects_insecure_or_malformed_metadata() {
        let sha = "c".repeat(64);
        let bad_url = feed(
            "1.0.31",
            "15.0",
            &sha,
            "http://example.invalid/acliv.tar.gz",
        );
        assert!(matches!(
            parse_feed(&bad_url, "1.0.30", Some((15, 0))).unwrap_err(),
            UpdateError::Metadata(_)
        ));
        let bad_sha = feed("1.0.31", "15.0", "xyz", "https://example.invalid/a.tar.gz");
        assert!(matches!(
            parse_feed(&bad_sha, "1.0.30", Some((15, 0))).unwrap_err(),
            UpdateError::Metadata(_)
        ));
    }

    #[test]
    fn archive_path_validation_blocks_traversal() {
        assert!(validate_relative_path(Path::new(
            "ACLIV.app/Contents/Info.plist"
        )));
        assert!(!validate_relative_path(Path::new("../escape")));
        assert!(!validate_relative_path(Path::new("/absolute")));
        assert!(!validate_relative_path(Path::new("ACLIV.app/../../escape")));
    }

    #[test]
    fn bundle_validation_checks_identity_and_version() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("ACLIV.app");
        fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
        let exe = app.join("Contents/MacOS/acliv");
        fs::write(&exe, b"dummy").unwrap();
        let mut dict = plist::Dictionary::new();
        dict.insert("CFBundleIdentifier".into(), APP_BUNDLE_ID.into());
        dict.insert("CFBundleShortVersionString".into(), "1.2.3".into());
        dict.insert("CFBundleExecutable".into(), "acliv".into());
        plist::to_file_xml(
            app.join("Contents/Info.plist"),
            &plist::Value::Dictionary(dict),
        )
        .unwrap();
        validate_bundle(&app, "1.2.3").unwrap();
        assert!(matches!(
            validate_bundle(&app, "1.2.4").unwrap_err(),
            UpdateError::BundleValidation(_)
        ));
        fs::remove_file(&exe).unwrap();
        assert!(matches!(
            validate_bundle(&app, "1.2.3").unwrap_err(),
            UpdateError::BundleValidation(_)
        ));
    }

    #[test]
    fn update_confirmation_waits_for_window_and_matches_running_version() {
        let dir = tempfile::tempdir().unwrap();
        let pending = dir.path().join("pending-update.json");
        let marker = dir.path().join("update-confirmed");
        let version = env!("CARGO_PKG_VERSION");
        fs::write(&pending, serde_json::json!({"version": version}).to_string()).unwrap();
        fs::write(&marker, version).unwrap();

        // Failed window creation drops the callback, leaving the helper free to roll back.
        drop(pending_confirmation(dir.path()).unwrap());
        assert!(!marker.exists());
        assert!(pending.exists());

        let confirm = pending_confirmation(dir.path()).unwrap();
        assert!(!marker.exists());
        confirm();
        assert_eq!(fs::read_to_string(marker).unwrap(), version);
    }

    #[test]
    fn rollback_withdraws_confirmation_before_late_frame() {
        let dir = tempfile::tempdir().unwrap();
        let pending = dir.path().join("pending-update.json");
        let version = env!("CARGO_PKG_VERSION");
        fs::write(&pending, serde_json::json!({"version": version}).to_string()).unwrap();
        let confirm = pending_confirmation(dir.path()).unwrap();
        fs::remove_file(pending).unwrap();
        confirm();
        assert!(!dir.path().join("update-confirmed").exists());
    }

    #[test]
    fn invalid_or_mismatched_update_cannot_confirm_startup() {
        let dir = tempfile::tempdir().unwrap();
        let pending = dir.path().join("pending-update.json");
        let marker = dir.path().join("update-confirmed");
        for request in ["{", r#"{"version":"other"}"#] {
            fs::write(&pending, request).unwrap();
            fs::write(&marker, env!("CARGO_PKG_VERSION")).unwrap();
            let confirm = pending_confirmation(dir.path()).unwrap();
            confirm();
            assert!(!marker.exists());
            assert!(!pending.exists());
        }
    }

    #[test]
    fn updater_pubkey_is_configured() {
        assert!(updater_pubkey().is_ok());
    }

    #[test]
    fn check_fetches_local_manifest() {
        use std::net::TcpListener;
        let sha = "d".repeat(64);
        let body = feed(
            "1.2.3",
            "15.0",
            &sha,
            "https://example.invalid/acliv.tar.gz",
        );
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut request = [0u8; 2048];
                let _ = stream.read(&mut request);
                let response = format!(
                    "HTTP/1.1 200 OK
Content-Type: application/json
Content-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(response.as_bytes());
            }
        });
        std::env::set_var(
            "ACLIV_UPDATE_FEED_URL",
            format!("http://{addr}/acliv-update.json"),
        );
        let result = check("1.0.30");
        std::env::remove_var("ACLIV_UPDATE_FEED_URL");
        server.join().ok();
        match result.unwrap() {
            CheckResult::Available(info) => assert_eq!(info.version, "1.2.3"),
            other => panic!("expected update, got {other:?}"),
        }
    }

    #[test]
    fn signature_verification_rejects_garbage() {
        let err = verify_signature(b"payload", "AAAA", "AAAA").unwrap_err();
        assert!(matches!(err, UpdateError::Signature(_)));
    }
}
