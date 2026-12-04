//! 把 GSI 配置写入本机 Dota，并在 Steam 退出后修改 Dota 2 的启动项。

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

const GSI_CFG: &str = include_str!("../gamestate_integration_dota2_tips.cfg");
const CFG_NAME: &str = "gamestate_integration_dota2_tips.cfg";
const LAUNCH_FLAG: &str = "-gamestateintegration";
const APP_ID: &str = "570";
const GSI_URI_HOST: &str = "127.0.0.1:5394";
const GSI_URI_LOCALHOST: &str = "localhost:5394";
const GSI_TOKEN: &str = "dota2-tips";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CfgPresence {
    Unknown,
    Absent,
    Same,
    OtherFile(String),
    Different,
    Unreadable(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    #[cfg_attr(windows, allow(dead_code))]
    WindowsOnly,
    SteamNotFound,
    DotaNotFound,
    NoAccount,
    Error(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteamAccount {
    pub id: u32,
    pub persona: String,
    pub most_recent: bool,
    pub timestamp: u64,
    pub localconfig: Option<PathBuf>,
    pub launch_readable: bool,
    pub flag_present: bool,
    pub error: Option<String>,
}

impl SteamAccount {
    pub fn display_name(&self) -> String {
        if self.persona.is_empty() {
            format!("ID {}", self.id)
        } else {
            format!("{} ({})", self.persona, self.id)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountTarget {
    Single(u32),
    All,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupStatus {
    pub steam_dir: Option<PathBuf>,
    pub dota_dir: Option<PathBuf>,
    pub cfg_file: Option<PathBuf>,
    pub cfg: CfgPresence,
    pub accounts: Vec<SteamAccount>,
    pub steam_running: bool,
    pub steam_found: bool,
    pub notes: Vec<Note>,
}

impl SetupStatus {
    pub fn pick_default_account_id(&self, saved: Option<u32>) -> Option<u32> {
        if let Some(id) = saved
            && self.accounts.iter().any(|acc| acc.id == id)
        {
            return Some(id);
        }
        if self.accounts.len() == 1 {
            return Some(self.accounts[0].id);
        }
        if let Some(acc) = self.accounts.iter().find(|acc| acc.most_recent) {
            return Some(acc.id);
        }
        if let Some(acc) = self.accounts.iter().find(|acc| acc.flag_present) {
            return Some(acc.id);
        }
        if let Some(acc) = self.accounts.iter().find(|acc| acc.localconfig.is_some()) {
            return Some(acc.id);
        }
        self.accounts.first().map(|acc| acc.id)
    }

    pub fn account_by_id(&self, id: u32) -> Option<&SteamAccount> {
        self.accounts.iter().find(|acc| acc.id == id)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CfgOutcome {
    Written,
    Already,
    Removed,
    Absent,
    SkippedNoDota,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchOutcome {
    Added,
    AlreadyPresent,
    Removed,
    AlreadyAbsent,
    Batch {
        updated: usize,
        already: usize,
        skipped_missing: usize,
        skipped_steam_running: usize,
        failed: Vec<(String, String)>,
    },
    SkippedSteamRunning,
    SkippedNoSteam,
    SkippedNoAccount,
    SkippedNoFile,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionReport {
    pub install: bool,
    pub status: SetupStatus,
    pub cfg: CfgOutcome,
    pub launch: LaunchOutcome,
}

pub fn probe() -> SetupStatus {
    discover()
}

pub fn install(target: Option<AccountTarget>) -> ActionReport {
    run_action(true, target)
}

pub fn uninstall(target: Option<AccountTarget>) -> ActionReport {
    run_action(false, target)
}

fn run_action(install: bool, target: Option<AccountTarget>) -> ActionReport {
    #[cfg(not(windows))]
    {
        let _ = target;
        return ActionReport {
            install,
            status: probe(),
            cfg: CfgOutcome::Failed("仅支持 Windows 自动安装".to_string()),
            launch: LaunchOutcome::SkippedNoSteam,
        };
    }
    #[cfg(windows)]
    {
        let status = discover();
        let cfg = if install {
            install_cfg_from(&status)
        } else {
            remove_cfg_from(&status)
        };
        let resolved_target = target.or_else(|| {
            status
                .pick_default_account_id(None)
                .map(AccountTarget::Single)
        });
        let launch = apply_launch(&status, resolved_target, install, steam_running);
        ActionReport {
            install,
            status: discover(),
            cfg,
            launch,
        }
    }
}

impl SetupStatus {
    fn empty() -> Self {
        Self {
            steam_dir: None,
            dota_dir: None,
            cfg_file: None,
            cfg: CfgPresence::Unknown,
            accounts: Vec::new(),
            steam_running: false,
            steam_found: false,
            notes: Vec::new(),
        }
    }
}

#[cfg(windows)]
fn discover() -> SetupStatus {
    let mut status = SetupStatus::empty();
    status.steam_running = steam_running();
    let Some(steam_dir) = steam_dir_from_registry() else {
        status.notes.push(Note::SteamNotFound);
        return status;
    };
    status.steam_found = true;
    status.steam_dir = Some(steam_dir.clone());
    status.dota_dir = find_dota_dir(&steam_dir);
    if let Some(dir) = &status.dota_dir {
        let path = cfg_path(dir);
        status.cfg_file = Some(path);
        status.cfg = cfg_presence_in_dota(dir);
    } else {
        status.notes.push(Note::DotaNotFound);
    }

    let (accounts, mut notes) = discover_accounts(&steam_dir);
    status.accounts = accounts;
    status.notes.append(&mut notes);
    if status.accounts.is_empty() {
        status.notes.push(Note::NoAccount);
    }
    status
}

#[cfg(not(windows))]
fn discover() -> SetupStatus {
    let mut status = SetupStatus::empty();
    status.notes.push(Note::WindowsOnly);
    status
}

fn discover_accounts(steam_dir: &Path) -> (Vec<SteamAccount>, Vec<Note>) {
    struct Seed {
        persona: String,
        most_recent: bool,
        timestamp: u64,
    }

    let mut seeds: BTreeMap<u32, Seed> = BTreeMap::new();
    let mut notes = Vec::new();

    match read_utf8(&steam_dir.join("config").join("loginusers.vdf")) {
        Ok(text) => match parse_loginusers(&text) {
            Ok(rows) => {
                for row in rows {
                    seeds.insert(
                        row.id,
                        Seed {
                            persona: row.persona,
                            most_recent: row.most_recent,
                            timestamp: row.timestamp,
                        },
                    );
                }
            }
            Err(error) => notes.push(Note::Error(error)),
        },
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => notes.push(Note::Error(format!("无法读取 loginusers.vdf：{error}"))),
    }

    // 补充扫描 userdata 目录，避免未记录在 loginusers.vdf 的本地账号被漏掉
    let userdata = steam_dir.join("userdata");
    if let Ok(entries) = fs::read_dir(&userdata) {
        for entry in entries.flatten() {
            if !entry.path().is_dir() {
                continue;
            }
            let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                continue;
            };
            let Ok(id) = name.parse::<u32>() else {
                continue;
            };
            if id == 0 {
                continue;
            }
            let local_cfg = entry.path().join("config").join("localconfig.vdf");
            if local_cfg.is_file() {
                seeds.entry(id).or_insert(Seed {
                    persona: String::new(),
                    most_recent: false,
                    timestamp: 0,
                });
            }
        }
    }

    let mut accounts = Vec::with_capacity(seeds.len());
    for (id, seed) in seeds {
        let local_path = steam_dir
            .join("userdata")
            .join(id.to_string())
            .join("config")
            .join("localconfig.vdf");
        let (localconfig, launch_readable, flag_present, error) = if local_path.is_file() {
            match read_encoded(&local_path) {
                Ok((body, _)) => match launch_state(&body) {
                    Ok(state) => (Some(local_path), true, state.flag, None),
                    Err(err) => (Some(local_path), false, false, Some(err)),
                },
                Err(err) => (Some(local_path), false, false, Some(err)),
            }
        } else {
            (None, false, false, None)
        };
        accounts.push(SteamAccount {
            id,
            persona: seed.persona,
            most_recent: seed.most_recent,
            timestamp: seed.timestamp,
            localconfig,
            launch_readable,
            flag_present,
            error,
        });
    }

    accounts.sort_by(|a, b| {
        b.most_recent
            .cmp(&a.most_recent)
            .then_with(|| b.timestamp.cmp(&a.timestamp))
            .then_with(|| b.flag_present.cmp(&a.flag_present))
            .then_with(|| a.id.cmp(&b.id))
    });

    (accounts, notes)
}

#[cfg(any(windows, test))]
fn install_cfg_from(status: &SetupStatus) -> CfgOutcome {
    let Some(dir) = &status.dota_dir else {
        return CfgOutcome::SkippedNoDota;
    };
    match write_cfg(dir) {
        Ok(outcome) => outcome,
        Err(error) => CfgOutcome::Failed(error),
    }
}

#[cfg(any(windows, test))]
fn remove_cfg_from(status: &SetupStatus) -> CfgOutcome {
    let Some(dir) = &status.dota_dir else {
        return CfgOutcome::SkippedNoDota;
    };
    match remove_cfg(dir) {
        Ok(outcome) => outcome,
        Err(error) => CfgOutcome::Failed(error),
    }
}

#[cfg(any(windows, test))]
fn apply_launch(
    status: &SetupStatus,
    target: Option<AccountTarget>,
    install: bool,
    is_steam_running: impl Fn() -> bool,
) -> LaunchOutcome {
    if !status.steam_found {
        return LaunchOutcome::SkippedNoSteam;
    }
    let Some(target) = target else {
        return LaunchOutcome::SkippedNoAccount;
    };

    match target {
        AccountTarget::Single(id) => {
            let Some(account) = status.account_by_id(id) else {
                return LaunchOutcome::SkippedNoAccount;
            };
            apply_launch_single(account, install, &is_steam_running)
        }
        AccountTarget::All => {
            if status.accounts.is_empty() {
                return LaunchOutcome::SkippedNoAccount;
            }
            let mut updated = 0_usize;
            let mut already = 0_usize;
            let mut skipped_missing = 0_usize;
            let mut skipped_steam_running = 0_usize;
            let mut failed = Vec::new();

            for account in &status.accounts {
                match apply_launch_single(account, install, &is_steam_running) {
                    LaunchOutcome::Added | LaunchOutcome::Removed => updated += 1,
                    LaunchOutcome::AlreadyPresent | LaunchOutcome::AlreadyAbsent => already += 1,
                    LaunchOutcome::SkippedNoFile => skipped_missing += 1,
                    LaunchOutcome::SkippedSteamRunning => skipped_steam_running += 1,
                    LaunchOutcome::Failed(err) => failed.push((account.display_name(), err)),
                    _ => {}
                }
            }

            if skipped_steam_running > 0 && updated == 0 && failed.is_empty() {
                return LaunchOutcome::SkippedSteamRunning;
            }
            LaunchOutcome::Batch {
                updated,
                already,
                skipped_missing,
                skipped_steam_running,
                failed,
            }
        }
    }
}

#[cfg(any(windows, test))]
fn apply_launch_single(
    account: &SteamAccount,
    install: bool,
    is_steam_running: &impl Fn() -> bool,
) -> LaunchOutcome {
    let Some(path) = &account.localconfig else {
        return LaunchOutcome::SkippedNoFile;
    };
    if account.launch_readable && install && account.flag_present {
        return LaunchOutcome::AlreadyPresent;
    }
    if account.launch_readable && !install && !account.flag_present {
        return LaunchOutcome::AlreadyAbsent;
    }
    write_launch(path, install, is_steam_running)
}

fn cfg_dir(dota_dir: &Path) -> PathBuf {
    dota_dir
        .join("game")
        .join("dota")
        .join("cfg")
        .join("gamestate_integration")
}

fn cfg_path(dota_dir: &Path) -> PathBuf {
    cfg_dir(dota_dir).join(CFG_NAME)
}

fn normalize_cfg_text(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

fn looks_like_compatible_cfg(text: &str) -> bool {
    let Ok(doc) = parse_document(text) else {
        return false;
    };
    for entry in &doc {
        let Vals::Obj(root) = &entry.value else {
            continue;
        };
        let uri_ok = entry_str(root, "uri").is_some_and(|uri| {
            let lower = uri.to_ascii_lowercase();
            lower.contains(GSI_URI_HOST) || lower.contains(GSI_URI_LOCALHOST)
        });
        let token_ok = nested_objs(&root.entries, "auth")
            .into_iter()
            .any(|auth| entry_str(auth, "token").as_deref() == Some(GSI_TOKEN));
        if uri_ok && token_ok {
            return true;
        }
    }
    false
}

fn cfg_presence_in_dota(dota_dir: &Path) -> CfgPresence {
    let primary = cfg_path(dota_dir);
    match cfg_presence(&primary) {
        CfgPresence::Absent => {
            if let Some(other_name) = find_other_compatible_cfg(&cfg_dir(dota_dir)) {
                CfgPresence::OtherFile(other_name)
            } else {
                CfgPresence::Absent
            }
        }
        other => other,
    }
}

fn find_other_compatible_cfg(dir: &Path) -> Option<String> {
    let entries = fs::read_dir(dir).ok()?;
    let mut names: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("cfg"))
                && path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| !n.eq_ignore_ascii_case(CFG_NAME))
        })
        .collect();
    names.sort();
    for path in names {
        let Ok(text) = read_utf8(&path) else {
            continue;
        };
        if looks_like_compatible_cfg(&text)
            && let Some(name) = path.file_name().and_then(|n| n.to_str())
        {
            return Some(name.to_string());
        }
    }
    None
}

fn cfg_presence(path: &Path) -> CfgPresence {
    match fs::read(path) {
        Ok(bytes) => {
            if bytes == GSI_CFG.as_bytes() {
                return CfgPresence::Same;
            }
            if let Ok(text) = std::str::from_utf8(
                bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes),
            ) && normalize_cfg_text(text) == normalize_cfg_text(GSI_CFG)
            {
                return CfgPresence::Same;
            }
            CfgPresence::Different
        }
        Err(error) if error.kind() == ErrorKind::NotFound => CfgPresence::Absent,
        Err(error) => CfgPresence::Unreadable(error.to_string()),
    }
}

fn write_cfg(dota_dir: &Path) -> Result<CfgOutcome, String> {
    let path = cfg_path(dota_dir);
    if matches!(cfg_presence(&path), CfgPresence::Same) {
        return Ok(CfgOutcome::Already);
    }
    replace_bytes(&path, GSI_CFG.as_bytes())
        .map_err(|error| format!("无法写入配置文件：{error}"))?;
    Ok(CfgOutcome::Written)
}

fn remove_cfg(dota_dir: &Path) -> Result<CfgOutcome, String> {
    let path = cfg_path(dota_dir);
    match fs::remove_file(&path) {
        Ok(()) => Ok(CfgOutcome::Removed),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(CfgOutcome::Absent),
        Err(error) => Err(format!("无法删除配置文件：{error}")),
    }
}

fn replace_bytes(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = sibling(path, "tmp");
    fs::write(&tmp, bytes)?;
    if let Err(err) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
}

fn find_dota_dir(steam_dir: &Path) -> Option<PathBuf> {
    let mut libs = Vec::new();
    push_unique(&mut libs, steam_dir.to_path_buf());
    for rel in ["config/libraryfolders.vdf", "steamapps/libraryfolders.vdf"] {
        let Ok(text) = read_utf8(&steam_dir.join(rel)) else {
            continue;
        };
        for lib in library_paths_from_vdf(&text) {
            push_unique(&mut libs, PathBuf::from(lib));
        }
    }

    let mut candidates: Vec<(u8, PathBuf)> = Vec::new();
    for lib in libs {
        let manifest = lib
            .join("steamapps")
            .join(format!("appmanifest_{APP_ID}.acf"));
        let mut dir_names = Vec::new();
        let has_manifest = if let Ok(text) = read_utf8(&manifest) {
            if let Some(installdir) = manifest_installdir(&text) {
                dir_names.push(installdir);
            }
            true
        } else {
            false
        };
        if !dir_names.iter().any(|n| n.eq_ignore_ascii_case("dota 2 beta")) {
            dir_names.push("dota 2 beta".to_string());
        }

        for installdir in dir_names {
            let dir = lib.join("steamapps").join("common").join(&installdir);
            if !dir.join("game").join("dota").is_dir() {
                continue;
            }
            let has_exe = dir
                .join("game")
                .join("bin")
                .join("win64")
                .join("dota2.exe")
                .is_file();
            let has_valid_cfg = matches!(
                cfg_presence_in_dota(&dir),
                CfgPresence::Same | CfgPresence::OtherFile(_)
            );
            let mut score = 0_u8;
            if has_exe {
                score += 4;
            }
            if has_valid_cfg {
                score += 2;
            }
            if has_manifest {
                score += 1;
            }
            if !candidates
                .iter()
                .any(|(_, existing)| normalize_dir(existing) == normalize_dir(&dir))
            {
                candidates.push((score, dir));
            }
        }
    }

    candidates
        .into_iter()
        .max_by_key(|(score, _)| *score)
        .map(|(_, dir)| dir)
}

fn push_unique(dirs: &mut Vec<PathBuf>, path: PathBuf) {
    let next = normalize_dir(&path);
    if dirs.iter().any(|dir| normalize_dir(dir) == next) {
        return;
    }
    dirs.push(path);
}

fn normalize_dir(path: &Path) -> String {
    path.to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase()
}

fn write_launch(path: &Path, install: bool, steam_running: impl Fn() -> bool) -> LaunchOutcome {
    if steam_running() {
        return LaunchOutcome::SkippedSteamRunning;
    }
    let (text, encoding) = match read_encoded(path) {
        Ok(value) => value,
        Err(error) => return LaunchOutcome::Failed(error),
    };
    let edited = match edit_launch_text(&text, install) {
        Ok(value) => value,
        Err(error) => return LaunchOutcome::Failed(error),
    };
    let Some(new_text) = edited else {
        return if install {
            LaunchOutcome::AlreadyPresent
        } else {
            LaunchOutcome::AlreadyAbsent
        };
    };
    if steam_running() {
        return LaunchOutcome::SkippedSteamRunning;
    }
    match write_encoded_with_backup(path, &new_text, encoding) {
        Ok(()) => {
            if install {
                LaunchOutcome::Added
            } else {
                LaunchOutcome::Removed
            }
        }
        Err(error) => LaunchOutcome::Failed(error),
    }
}

fn write_encoded_with_backup(
    path: &Path,
    text: &str,
    encoding: TextEncoding,
) -> Result<(), String> {
    let bytes = encode(text, encoding);
    let tmp = sibling(path, "tmp");
    let bak = sibling(path, "bak");
    fs::write(&tmp, &bytes).map_err(|error| format!("无法写入启动项临时文件：{error}"))?;
    if let Err(error) = fs::copy(path, &bak) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("无法备份 localconfig.vdf：{error}"));
    }
    if let Err(error) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("无法原子替换 localconfig.vdf（原文件未改动）：{error}"));
    }
    Ok(())
}

fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "localconfig.vdf".to_string());
    path.with_file_name(format!("{name}.dota2-tips.{suffix}"))
}

#[derive(Clone, Copy)]
enum TextEncoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
}

fn read_utf8(path: &Path) -> io::Result<String> {
    let bytes = fs::read(path)?;
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    String::from_utf8(bytes.to_vec()).map_err(|error| io::Error::new(ErrorKind::InvalidData, error))
}

fn read_encoded(path: &Path) -> Result<(String, TextEncoding), String> {
    let bytes = fs::read(path).map_err(|error| format!("无法读取 {}：{error}", path.display()))?;
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        let text = String::from_utf8(bytes[3..].to_vec())
            .map_err(|error| format!("localconfig.vdf 不是 UTF-8：{error}"))?;
        return Ok((text, TextEncoding::Utf8Bom));
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return decode_utf16(&bytes[2..], true).map(|text| (text, TextEncoding::Utf16Le));
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return decode_utf16(&bytes[2..], false).map(|text| (text, TextEncoding::Utf16Be));
    }
    let text =
        String::from_utf8(bytes).map_err(|error| format!("localconfig.vdf 不是 UTF-8：{error}"))?;
    Ok((text, TextEncoding::Utf8))
}

fn decode_utf16(bytes: &[u8], le: bool) -> Result<String, String> {
    if !bytes.len().is_multiple_of(2) {
        return Err("localconfig.vdf 的 UTF-16 长度无效".to_string());
    }
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|chunk| {
            if le {
                u16::from_le_bytes([chunk[0], chunk[1]])
            } else {
                u16::from_be_bytes([chunk[0], chunk[1]])
            }
        })
        .collect();
    String::from_utf16(&units)
        .map_err(|error| format!("localconfig.vdf 的 UTF-16 无法解码：{error}"))
}

fn encode(text: &str, encoding: TextEncoding) -> Vec<u8> {
    match encoding {
        TextEncoding::Utf8 => text.as_bytes().to_vec(),
        TextEncoding::Utf8Bom => {
            let mut bytes = vec![0xEF, 0xBB, 0xBF];
            bytes.extend_from_slice(text.as_bytes());
            bytes
        }
        TextEncoding::Utf16Le => encode_utf16(text, true),
        TextEncoding::Utf16Be => encode_utf16(text, false),
    }
}

fn encode_utf16(text: &str, le: bool) -> Vec<u8> {
    let mut bytes = if le {
        vec![0xFF, 0xFE]
    } else {
        vec![0xFE, 0xFF]
    };
    for unit in text.encode_utf16() {
        let part = if le {
            unit.to_le_bytes()
        } else {
            unit.to_be_bytes()
        };
        bytes.extend_from_slice(&part);
    }
    bytes
}

struct LaunchState {
    flag: bool,
}

fn launch_state(text: &str) -> Result<LaunchState, String> {
    let flag = match locate(text)? {
        Loc::Value { raw, .. } => has_flag(&raw),
        Loc::MissingOptions { .. } | Loc::MissingApp { .. } => false,
    };
    Ok(LaunchState { flag })
}

fn edit_launch_text(text: &str, install: bool) -> Result<Option<String>, String> {
    let edited = if install {
        insert_flag(text)?
    } else {
        delete_flag_all(text)?
    };
    if let Some(new_text) = &edited {
        let state = launch_state(new_text)?;
        let ok = if install { state.flag } else { !state.flag };
        if !ok {
            return Err("修改启动项后校验失败，未写入文件".to_string());
        }
    }
    Ok(edited)
}

enum Loc {
    Value {
        span: std::ops::Range<usize>,
        raw: String,
    },
    MissingOptions {
        insert_at: usize,
        prefix: String,
    },
    MissingApp {
        insert_at: usize,
        prefix: String,
    },
}

fn insert_flag(text: &str) -> Result<Option<String>, String> {
    match locate(text)? {
        Loc::Value { span, raw } => {
            if has_flag(&raw) {
                return Ok(None);
            }
            let updated = append_flag(&raw);
            Ok(Some(splice(text, span, &quote_vdf(&updated))))
        }
        Loc::MissingOptions { insert_at, prefix } => Ok(Some(insert_text(
            text,
            insert_at,
            &options_line(&prefix, LAUNCH_FLAG),
        ))),
        Loc::MissingApp { insert_at, prefix } => Ok(Some(insert_text(
            text,
            insert_at,
            &app_block(&prefix, LAUNCH_FLAG),
        ))),
    }
}

fn delete_flag_all(text: &str) -> Result<Option<String>, String> {
    let mut current = text.to_string();
    let mut changed = false;
    // 若存在重复 570 节点均含该参数，循环清除全部实例
    for _ in 0..8 {
        match locate(&current)? {
            Loc::Value { span, raw } => {
                let Some(updated) = strip_flag(&raw) else {
                    break;
                };
                current = splice(&current, span, &quote_vdf(&updated));
                changed = true;
            }
            Loc::MissingOptions { .. } | Loc::MissingApp { .. } => break,
        }
    }
    if changed { Ok(Some(current)) } else { Ok(None) }
}

fn options_line(prefix: &str, options: &str) -> String {
    format!("{prefix}\"LaunchOptions\"\t\t{}", quote_vdf(options))
}

fn app_block(prefix: &str, options: &str) -> String {
    let inner = format!("{prefix}\t");
    format!(
        "{prefix}\"570\"{prefix}{{{inner}\"LaunchOptions\"\t\t{}{prefix}}}",
        quote_vdf(options)
    )
}

/// 大小写无关并遍历全部同名重复分支，优先定位已含 -gamestateintegration 或已有 LaunchOptions 的节点
fn locate(text: &str) -> Result<Loc, String> {
    let doc = parse_document(text)?;
    let apps_list = collect_steam_apps(&doc)?;

    let mut app_objs: Vec<&Obj> = Vec::new();
    for apps in &apps_list {
        for entry in &apps.entries {
            if entry.key == APP_ID {
                match &entry.value {
                    Vals::Obj(obj) => app_objs.push(obj),
                    Vals::Str { .. } => {
                        return Err("localconfig.vdf 里 570 的内容不是对象，已取消修改".to_string());
                    }
                }
            }
        }
    }

    if app_objs.is_empty() {
        let apps = apps_list[0];
        return Ok(Loc::MissingApp {
            insert_at: apps.open_brace + 1,
            prefix: child_prefix(text, apps.open_brace, apps.close_brace),
        });
    }

    let mut first_value: Option<(std::ops::Range<usize>, String)> = None;
    for app_obj in &app_objs {
        for entry in &app_obj.entries {
            if !entry.key.eq_ignore_ascii_case("LaunchOptions") {
                continue;
            }
            match &entry.value {
                Vals::Str { text: raw, span } => {
                    if has_flag(raw) {
                        return Ok(Loc::Value {
                            span: span.clone(),
                            raw: raw.clone(),
                        });
                    }
                    if first_value.is_none() {
                        first_value = Some((span.clone(), raw.clone()));
                    }
                }
                Vals::Obj(_) => {
                    return Err("localconfig.vdf 里 LaunchOptions 不是字符串，已取消修改".to_string());
                }
            }
        }
    }

    if let Some((span, raw)) = first_value {
        return Ok(Loc::Value { span, raw });
    }

    let app_obj = app_objs[0];
    Ok(Loc::MissingOptions {
        insert_at: app_obj.open_brace + 1,
        prefix: child_prefix(text, app_obj.open_brace, app_obj.close_brace),
    })
}

fn collect_steam_apps(doc: &[Entry]) -> Result<Vec<&Obj>, String> {
    let mut current: Vec<&Obj> = nested_objs(doc, "UserLocalConfigStore");
    for key in ["Software", "Valve", "Steam", "apps"] {
        let mut next = Vec::new();
        for obj in current {
            next.extend(nested_objs(&obj.entries, key));
        }
        current = next;
    }
    if current.is_empty() {
        Err("localconfig.vdf 缺少 UserLocalConfigStore/Software/Valve/Steam/apps，已取消修改".to_string())
    } else {
        Ok(current)
    }
}

fn nested_objs<'a>(entries: &'a [Entry], key: &str) -> Vec<&'a Obj> {
    entries
        .iter()
        .filter(|entry| entry.key.eq_ignore_ascii_case(key))
        .filter_map(|entry| match &entry.value {
            Vals::Obj(obj) => Some(obj),
            Vals::Str { .. } => None,
        })
        .collect()
}

fn child_prefix(text: &str, open_brace: usize, close_brace: usize) -> String {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let inside = &text[open_brace + 1..close_brace];
    if let Some(newline) = inside.find('\n') {
        let line = &inside[newline + 1..];
        let indent = line
            .chars()
            .take_while(|ch| *ch == ' ' || *ch == '\t')
            .count();
        if indent > 0 && line[indent..].starts_with('"') {
            return format!("{eol}{}", &line[..indent]);
        }
    }
    format!("{eol}\t\t\t\t")
}

fn splice(text: &str, span: std::ops::Range<usize>, piece: &str) -> String {
    let mut out = String::with_capacity(text.len() - span.len() + piece.len());
    out.push_str(&text[..span.start]);
    out.push_str(piece);
    out.push_str(&text[span.end..]);
    out
}

fn insert_text(text: &str, at: usize, piece: &str) -> String {
    let mut out = String::with_capacity(text.len() + piece.len());
    out.push_str(&text[..at]);
    out.push_str(piece);
    out.push_str(&text[at..]);
    out
}

struct Entry {
    key: String,
    value: Vals,
}

struct Obj {
    open_brace: usize,
    close_brace: usize,
    entries: Vec<Entry>,
}

enum Vals {
    Str {
        text: String,
        span: std::ops::Range<usize>,
    },
    Obj(Obj),
}

const MAX_VDF_DEPTH: usize = 64;

fn parse_document(text: &str) -> Result<Vec<Entry>, String> {
    let mut index = 0;
    let mut entries = Vec::new();
    loop {
        skip(text, &mut index);
        if index >= text.len() {
            break;
        }
        if text[index..].starts_with('}') {
            return Err(vdf_error(index, "多余的结束括号"));
        }
        let (key, _) = parse_string(text, &mut index)?;
        let value = parse_value(text, &mut index, 0)?;
        entries.push(Entry { key, value });
    }
    Ok(entries)
}

fn parse_value(text: &str, index: &mut usize, depth: usize) -> Result<Vals, String> {
    skip(text, index);
    if text[*index..].starts_with('{') {
        Ok(Vals::Obj(parse_object(text, index, depth)?))
    } else if text[*index..].starts_with('"') {
        let (value, span) = parse_string(text, index)?;
        Ok(Vals::Str { text: value, span })
    } else {
        Err(vdf_error(*index, "应为值或对象"))
    }
}

fn parse_object(text: &str, index: &mut usize, depth: usize) -> Result<Obj, String> {
    if depth >= MAX_VDF_DEPTH {
        return Err(vdf_error(*index, "VDF 嵌套层级过深"));
    }
    skip(text, index);
    if !text[*index..].starts_with('{') {
        return Err(vdf_error(*index, "应为对象"));
    }
    let open_brace = *index;
    *index += 1;
    let mut entries = Vec::new();
    loop {
        skip(text, index);
        if *index >= text.len() {
            return Err(vdf_error(open_brace, "对象未闭合"));
        }
        if text[*index..].starts_with('}') {
            let close_brace = *index;
            *index += 1;
            return Ok(Obj {
                open_brace,
                close_brace,
                entries,
            });
        }
        let (key, _) = parse_string(text, index)?;
        let value = parse_value(text, index, depth + 1)?;
        entries.push(Entry { key, value });
    }
}

fn parse_string(text: &str, index: &mut usize) -> Result<(String, std::ops::Range<usize>), String> {
    skip(text, index);
    if !text[*index..].starts_with('"') {
        return Err(vdf_error(*index, "应为引号字符串"));
    }
    let start = *index;
    *index += 1;
    let mut out = String::new();
    while *index < text.len() {
        let ch = text[*index..].chars().next().unwrap();
        if ch == '\\' {
            *index += 1;
            let Some(next) = text[*index..].chars().next() else {
                return Err(vdf_error(*index, "转义未结束"));
            };
            match next {
                '\\' | '"' => out.push(next),
                'n' => out.push('\n'),
                't' => out.push('\t'),
                other => {
                    out.push('\\');
                    out.push(other);
                }
            }
            *index += next.len_utf8();
            continue;
        }
        *index += ch.len_utf8();
        if ch == '"' {
            return Ok((out, start..*index));
        }
        out.push(ch);
    }
    Err(vdf_error(start, "引号未闭合"))
}

fn skip(text: &str, index: &mut usize) {
    loop {
        let rest = &text[*index..];
        let trimmed = rest.trim_start_matches(|ch: char| ch.is_whitespace());
        *index += rest.len() - trimmed.len();
        if text[*index..].starts_with("//") {
            match text[*index..].find('\n') {
                Some(rel) => *index += rel + 1,
                None => *index = text.len(),
            }
            continue;
        }
        break;
    }
}

fn vdf_error(index: usize, detail: &str) -> String {
    format!("VDF 在第 {index} 字节附近无法解析：{detail}")
}

fn quote_vdf(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn library_paths_from_vdf(text: &str) -> Vec<String> {
    let Ok(doc) = parse_document(text) else {
        return Vec::new();
    };
    let Some(root) = doc
        .iter()
        .find(|entry| entry.key.eq_ignore_ascii_case("libraryfolders"))
    else {
        return Vec::new();
    };
    let Vals::Obj(obj) = &root.value else {
        return Vec::new();
    };
    let mut paths = Vec::new();
    for entry in &obj.entries {
        match &entry.value {
            Vals::Str { text, .. }
                if entry.key.chars().all(|ch| ch.is_ascii_digit()) && !text.is_empty() =>
            {
                paths.push(text.clone());
            }
            Vals::Obj(child) => {
                if let Some(path) = entry_str(child, "path")
                    && !path.is_empty()
                {
                    paths.push(path);
                }
            }
            _ => {}
        }
    }
    paths
}

fn manifest_installdir(text: &str) -> Option<String> {
    let doc = parse_document(text).ok()?;
    let root = doc
        .iter()
        .find(|entry| entry.key.eq_ignore_ascii_case("AppState"))?;
    let Vals::Obj(obj) = &root.value else {
        return None;
    };
    let dir = entry_str(obj, "installdir")?;
    if dir.is_empty() { None } else { Some(dir) }
}

struct LoginUserRow {
    id: u32,
    persona: String,
    most_recent: bool,
    timestamp: u64,
}

fn parse_loginusers(text: &str) -> Result<Vec<LoginUserRow>, String> {
    let doc = parse_document(text)?;
    let Some(root) = doc
        .iter()
        .find(|entry| entry.key.eq_ignore_ascii_case("users"))
    else {
        return Ok(Vec::new());
    };
    let Vals::Obj(users) = &root.value else {
        return Ok(Vec::new());
    };
    let mut rows = Vec::new();
    for entry in &users.entries {
        let Vals::Obj(obj) = &entry.value else {
            continue;
        };
        let Some(id) = account_id(&entry.key) else {
            continue;
        };
        let persona = entry_str(obj, "PersonaName").unwrap_or_default();
        let most_recent = entry_str(obj, "MostRecent").as_deref() == Some("1");
        let timestamp = entry_str(obj, "Timestamp")
            .and_then(|value| value.parse().ok())
            .unwrap_or(0);
        rows.push(LoginUserRow {
            id,
            persona,
            most_recent,
            timestamp,
        });
    }
    Ok(rows)
}

fn entry_str(obj: &Obj, key: &str) -> Option<String> {
    let entry = obj
        .entries
        .iter()
        .find(|entry| entry.key.eq_ignore_ascii_case(key))?;
    match &entry.value {
        Vals::Str { text, .. } => Some(text.clone()),
        Vals::Obj(_) => None,
    }
}

fn account_id(steam64: &str) -> Option<u32> {
    const BASE: u64 = 76561197960265728;
    let id: u64 = steam64.parse().ok()?;
    u32::try_from(id.checked_sub(BASE)?).ok()
}

fn has_flag(options: &str) -> bool {
    tokenize_spans(options)
        .iter()
        .any(|token| is_flag(&token.text))
}

fn is_flag(token: &str) -> bool {
    token.eq_ignore_ascii_case(LAUNCH_FLAG)
}

fn append_flag(options: &str) -> String {
    let trimmed = options.trim();
    if trimmed.is_empty() {
        LAUNCH_FLAG.to_string()
    } else {
        format!("{trimmed} {LAUNCH_FLAG}")
    }
}

/// 仅摘除匹配的 `-gamestateintegration` 参数，原样保留其余启动项的引号、空格与反斜杠。
fn strip_flag(options: &str) -> Option<String> {
    let tokens = tokenize_spans(options);
    if !tokens.iter().any(|token| is_flag(&token.text)) {
        return None;
    }
    let kept: Vec<(usize, &TokenSpan)> = tokens
        .iter()
        .enumerate()
        .filter(|(_, token)| !is_flag(&token.text))
        .collect();
    if kept.is_empty() {
        return Some(String::new());
    }
    let mut out = String::with_capacity(options.len());
    for (pos, &(orig_idx, token)) in kept.iter().enumerate() {
        if pos > 0 {
            let (prev_orig_idx, prev_token) = kept[pos - 1];
            if orig_idx == prev_orig_idx + 1 {
                out.push_str(&options[prev_token.end..token.start]);
            } else {
                out.push(' ');
            }
        }
        out.push_str(&options[token.start..token.end]);
    }
    Some(out)
}

struct TokenSpan {
    start: usize,
    end: usize,
    text: String,
}

fn tokenize_spans(options: &str) -> Vec<TokenSpan> {
    let mut tokens = Vec::new();
    let mut iter = options.char_indices().peekable();
    while let Some(&(start, ch)) = iter.peek() {
        if ch.is_whitespace() {
            iter.next();
            continue;
        }
        let mut buf = String::new();
        let mut in_quotes = false;
        let mut end = start;
        while let Some(&(idx, c)) = iter.peek() {
            if !in_quotes && c.is_whitespace() {
                break;
            }
            iter.next();
            end = idx + c.len_utf8();
            if c == '"' {
                in_quotes = !in_quotes;
                continue;
            }
            if in_quotes
                && c == '\\'
                && let Some(&(next_idx, escaped)) = iter.peek()
                && (escaped == '"' || escaped == '\\')
            {
                iter.next();
                end = next_idx + escaped.len_utf8();
                buf.push(escaped);
                continue;
            }
            buf.push(c);
        }
        tokens.push(TokenSpan {
            start,
            end,
            text: buf,
        });
    }
    tokens
}

#[cfg(windows)]
fn steam_dir_from_registry() -> Option<PathBuf> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    let candidates = [
        (HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath"),
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Valve\Steam",
            "InstallPath",
        ),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\Valve\Steam", "InstallPath"),
    ];
    let mut fallback = None;
    for (hive, subkey, value) in candidates {
        let Ok(key) = RegKey::predef(hive).open_subkey(subkey) else {
            continue;
        };
        let Ok(raw) = key.get_value::<String, _>(value) else {
            continue;
        };
        let path = PathBuf::from(raw.trim().trim_matches('"'));
        if !path.is_dir() {
            continue;
        }
        if path.join("steamapps").is_dir() || path.join("config").is_dir() {
            return Some(path);
        }
        if fallback.is_none() {
            fallback = Some(path);
        }
    }
    fallback
}

#[cfg(windows)]
fn steam_running() -> bool {
    match process_exes() {
        Ok(names) => names
            .iter()
            .any(|name| name.eq_ignore_ascii_case("steam.exe")),
        Err(_) => true,
    }
}

#[cfg(windows)]
#[repr(C)]
struct ProcessEntry32W {
    size: u32,
    cnt_usage: u32,
    pid: u32,
    heap: usize,
    module: u32,
    threads: u32,
    parent: u32,
    pri: i32,
    flags: u32,
    exe: [u16; 260],
}

#[cfg(windows)]
fn process_exes() -> Result<Vec<String>, String> {
    use std::mem::{size_of, zeroed};

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> isize;
        fn Process32FirstW(snap: isize, entry: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(snap: isize, entry: *mut ProcessEntry32W) -> i32;
        fn CloseHandle(handle: isize) -> i32;
    }

    const TH32CS_SNAPPROCESS: u32 = 0x00000002;
    const INVALID_HANDLE_VALUE: isize = -1;

    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap == 0 {
            return Err("无法枚举进程".to_string());
        }
        let mut entry: ProcessEntry32W = zeroed();
        entry.size = size_of::<ProcessEntry32W>() as u32;
        if Process32FirstW(snap, &mut entry) == 0 {
            CloseHandle(snap);
            return Err("无法读取进程列表".to_string());
        }
        let mut names = Vec::new();
        loop {
            let len = entry
                .exe
                .iter()
                .position(|&unit| unit == 0)
                .unwrap_or(entry.exe.len());
            names.push(String::from_utf16_lossy(&entry.exe[..len]));
            entry.size = size_of::<ProcessEntry32W>() as u32;
            if Process32NextW(snap, &mut entry) == 0 {
                break;
            }
        }
        CloseHandle(snap);
        Ok(names)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("dota2-tips-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn vdf_lines(lines: &[&str]) -> String {
        let mut text = lines.join("\n");
        text.push('\n');
        text
    }

    fn shell() -> String {
        vdf_lines(&[
            r#""UserLocalConfigStore""#,
            "{",
            "\t\"Software\"",
            "\t{",
            "\t\t\"Valve\"",
            "\t\t{",
            "\t\t\t\"Steam\"",
            "\t\t\t{",
            "\t\t\t\t\"apps\"",
            "\t\t\t\t{",
            "\t\t\t\t\t\"570\"",
            "\t\t\t\t\t{",
            "\t\t\t\t\t\t\"LastPlayed\"\t\t\"1\"",
            "\t\t\t\t\t}",
            "\t\t\t\t\t\"730\"",
            "\t\t\t\t\t{",
            "\t\t\t\t\t\t\"LaunchOptions\"\t\t\"-novid\"",
            "\t\t\t\t\t}",
            "\t\t\t\t}",
            "\t\t\t}",
            "\t\t}",
            "\t}",
            "}",
            "// TAIL测试",
        ])
    }

    fn shell_without_570() -> String {
        vdf_lines(&[
            r#""UserLocalConfigStore""#,
            "{",
            "\t\"Software\"",
            "\t{",
            "\t\t\"Valve\"",
            "\t\t{",
            "\t\t\t\"Steam\"",
            "\t\t\t{",
            "\t\t\t\t\"apps\"",
            "\t\t\t\t{",
            "\t\t\t\t\t\"730\"",
            "\t\t\t\t\t{",
            "\t\t\t\t\t\t\"LaunchOptions\"\t\t\"-novid\"",
            "\t\t\t\t\t}",
            "\t\t\t\t}",
            "\t\t\t}",
            "\t\t}",
            "\t}",
            "}",
            "// TAIL测试",
        ])
    }

    fn with_options(options: &str) -> String {
        shell().replace(
            "\"LastPlayed\"\t\t\"1\"",
            &format!(
                "\"LastPlayed\"\t\t\"1\"\n\t\t\t\t\t\t\"LaunchOptions\"\t\t{}",
                quote_vdf(options)
            ),
        )
    }

    #[test]
    fn embedded_cfg_matches_the_listener() {
        assert!(GSI_CFG.contains(GSI_URI_HOST));
        assert!(GSI_CFG.contains(GSI_TOKEN));
    }

    #[test]
    fn adds_flag_once_and_keeps_the_rest_of_the_file() {
        let once = edit_launch_text(&shell(), true).unwrap().unwrap();
        let state = launch_state(&once).unwrap();
        assert!(state.flag);
        assert!(once.contains("TAIL测试"));
        assert!(once.contains("\"730\""));
        assert_eq!(launch_value_of(&once, "730").as_deref(), Some("-novid"));
        assert!(edit_launch_text(&once, true).unwrap().is_none());
        assert_eq!(once.matches(LAUNCH_FLAG).count(), 1);
    }

    #[test]
    fn lowercase_and_mixed_case_vdf_keys_are_detected_and_editable() {
        let text = vdf_lines(&[
            r#""userlocalconfigstore""#,
            "{",
            "\t\"software\"",
            "\t{",
            "\t\t\"valve\"",
            "\t\t{",
            "\t\t\t\"steam\"",
            "\t\t\t{",
            "\t\t\t\t\"Apps\"",
            "\t\t\t\t{",
            "\t\t\t\t\t\"570\"",
            "\t\t\t\t\t{",
            "\t\t\t\t\t\t\"launchoptions\"\t\t\"-novid -gamestateintegration\"",
            "\t\t\t\t\t}",
            "\t\t\t\t}",
            "\t\t\t}",
            "\t\t}",
            "\t}",
            "}",
        ]);
        assert!(launch_state(&text).unwrap().flag);
        assert!(edit_launch_text(&text, true).unwrap().is_none());
        let removed = edit_launch_text(&text, false).unwrap().unwrap();
        assert!(!launch_state(&removed).unwrap().flag);
        assert!(removed.contains("-novid"));
    }

    #[test]
    fn duplicate_vdf_sections_still_detect_and_remove_flag() {
        let text = vdf_lines(&[
            r#""UserLocalConfigStore""#,
            "{",
            "\t\"Software\"",
            "\t{",
            "\t\t\"Valve\"",
            "\t\t{",
            "\t\t\t\"Steam\"",
            "\t\t\t{",
            "\t\t\t\t\"apps\"",
            "\t\t\t\t{",
            "\t\t\t\t\t\"570\"",
            "\t\t\t\t\t{",
            "\t\t\t\t\t\t\"LastPlayed\"\t\t\"1\"",
            "\t\t\t\t\t}",
            "\t\t\t\t}",
            "\t\t\t}",
            "\t\t}",
            "\t}",
            "\t\"software\"",
            "\t{",
            "\t\t\"Valve\"",
            "\t\t{",
            "\t\t\t\"Steam\"",
            "\t\t\t{",
            "\t\t\t\t\"apps\"",
            "\t\t\t\t{",
            "\t\t\t\t\t\"570\"",
            "\t\t\t\t\t{",
            "\t\t\t\t\t\t\"LaunchOptions\"\t\t\"-gamestateintegration\"",
            "\t\t\t\t\t}",
            "\t\t\t\t}",
            "\t\t\t}",
            "\t\t}",
            "\t}",
            "}",
        ]);
        assert!(launch_state(&text).unwrap().flag);
        let removed = edit_launch_text(&text, false).unwrap().unwrap();
        assert!(!launch_state(&removed).unwrap().flag);
    }

    #[test]
    fn appends_to_existing_options_without_touching_other_apps() {
        let original = with_options("-novid   -console");
        let edited = edit_launch_text(&original, true).unwrap().unwrap();
        assert_eq!(
            launch_value_of(&edited, "570").as_deref(),
            Some("-novid   -console -gamestateintegration")
        );
        assert_eq!(launch_value_of(&edited, "730").as_deref(), Some("-novid"));
        let prefix = original.split("\"LaunchOptions\"").next().unwrap();
        assert!(edited.starts_with(prefix));
        assert!(edited.ends_with("TAIL测试\n"));
    }

    #[test]
    fn existing_flag_is_case_insensitive_and_not_rewritten() {
        let original = with_options("-novid -GameStateIntegration");
        assert!(edit_launch_text(&original, true).unwrap().is_none());
        assert!(
            edit_launch_text(&with_options("-gamestateintegrationextra"), true)
                .unwrap()
                .is_some()
        );
    }

    #[test]
    fn empty_options_become_the_flag() {
        let edited = edit_launch_text(&with_options(""), true).unwrap().unwrap();
        assert_eq!(
            launch_value_of(&edited, "570").as_deref(),
            Some(LAUNCH_FLAG)
        );
    }

    #[test]
    fn removes_only_the_flag_and_keeps_other_tokens() {
        let original = with_options("-novid -gamestateintegration -console \"my path\"");
        let edited = edit_launch_text(&original, true).unwrap();
        assert!(edited.is_none());
        let removed = edit_launch_text(&original, false).unwrap().unwrap();
        assert_eq!(
            launch_value_of(&removed, "570").as_deref(),
            Some("-novid -console \"my path\"")
        );
        assert!(edit_launch_text(&removed, false).unwrap().is_none());
        assert_eq!(launch_value_of(&removed, "730").as_deref(), Some("-novid"));
    }

    #[test]
    fn missing_app_block_is_inserted_and_crlf_survives() {
        let text = shell_without_570().replace('\n', "\r\n");
        assert!(!text.contains("\"570\""));
        let edited = edit_launch_text(&text, true).unwrap().unwrap();
        assert!(edited.contains("\r\n"));
        assert!(launch_state(&edited).unwrap().flag);
        assert_eq!(launch_value_of(&edited, "730").as_deref(), Some("-novid"));
        assert!(edit_launch_text(&edited, false).unwrap().is_some());
    }

    #[test]
    fn refuses_to_edit_when_apps_is_missing() {
        let error = edit_launch_text("\"UserLocalConfigStore\"\n{\n}\n", true).unwrap_err();
        assert!(error.contains("apps"));
    }

    #[test]
    fn library_paths_cover_current_and_old_formats() {
        let current = "\
\"libraryfolders\"
{
\t\"0\"
\t{
\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"
\t\t\"apps\"
\t\t{
\t\t\t\"570\"\t\t\"12\"
\t\t}
\t}
}
";
        assert_eq!(
            library_paths_from_vdf(current),
            vec!["C:\\Program Files (x86)\\Steam".to_string()]
        );
        let old = "\
\"LibraryFolders\"
{
\t\"TimeNextStatsReport\"\t\t\"1\"
\t\"ContentStatsID\"\t\t\"2\"
\t\"1\"\t\t\"D:\\\\SteamLibrary\"
}
";
        assert_eq!(
            library_paths_from_vdf(old),
            vec!["D:\\SteamLibrary".to_string()]
        );
    }

    #[test]
    fn manifest_keeps_installdir_spaces() {
        let text = "\"AppState\"\n{\n\t\"installdir\"\t\t\"dota 2 beta\"\n}\n";
        assert_eq!(manifest_installdir(text).as_deref(), Some("dota 2 beta"));
    }

    #[test]
    fn discovers_multiple_accounts_from_loginusers_and_userdata_and_applies_targets() {
        let root = workspace("multi-account");
        fs::create_dir_all(root.join("config")).unwrap();
        let loginusers = "\
\"Users\"
{
\t\"76561197960265770\"
\t{
\t\t\"PersonaName\"\t\t\"Alice\"
\t\t\"Timestamp\"\t\t\"10\"
\t}
\t\"76561197960265800\"
\t{
\t\t\"PersonaName\"\t\t\"Bob\"
\t\t\"Timestamp\"\t\t\"20\"
\t}
}
";
        fs::write(root.join("config").join("loginusers.vdf"), loginusers).unwrap();

        // Account 42 (Alice): no flag yet
        let alice_cfg = root.join("userdata").join("42").join("config").join("localconfig.vdf");
        fs::create_dir_all(alice_cfg.parent().unwrap()).unwrap();
        fs::write(&alice_cfg, with_options("-novid")).unwrap();

        // Account 72 (Bob): already has flag
        let bob_cfg = root.join("userdata").join("72").join("config").join("localconfig.vdf");
        fs::create_dir_all(bob_cfg.parent().unwrap()).unwrap();
        fs::write(&bob_cfg, with_options("-gamestateintegration")).unwrap();

        // Account 99: only exists in userdata (removed from loginusers.vdf)
        let extra_cfg = root.join("userdata").join("99").join("config").join("localconfig.vdf");
        fs::create_dir_all(extra_cfg.parent().unwrap()).unwrap();
        fs::write(&extra_cfg, shell()).unwrap();

        let (accounts, notes) = discover_accounts(&root);
        assert!(notes.is_empty());
        assert_eq!(accounts.len(), 3);
        assert_eq!(accounts[0].id, 72);
        assert!(accounts[0].flag_present);
        assert_eq!(accounts[1].id, 42);
        assert!(!accounts[1].flag_present);
        assert_eq!(accounts[2].id, 99);
        assert!(accounts[2].persona.is_empty());

        let mut status = SetupStatus::empty();
        status.steam_found = true;
        status.accounts = accounts;

        // 默认选择：保存了 42 就选 42，否则按排序选 72
        assert_eq!(status.pick_default_account_id(Some(42)), Some(42));
        assert_eq!(status.pick_default_account_id(None), Some(72));

        // 单账号安装 42
        let res = apply_launch(&status, Some(AccountTarget::Single(42)), true, || false);
        assert_eq!(res, LaunchOutcome::Added);
        assert!(launch_state(&fs::read_to_string(&alice_cfg).unwrap()).unwrap().flag);
        assert!(!launch_state(&fs::read_to_string(&extra_cfg).unwrap()).unwrap().flag);

        // 全部账号安装：42 与 72 刷新后再批量安装，应只新增 99
        let (accounts, _) = discover_accounts(&root);
        status.accounts = accounts;
        let batch = apply_launch(&status, Some(AccountTarget::All), true, || false);
        assert_eq!(
            batch,
            LaunchOutcome::Batch {
                updated: 1,
                already: 2,
                skipped_missing: 0,
                skipped_steam_running: 0,
                failed: Vec::new(),
            }
        );
        assert!(launch_state(&fs::read_to_string(&extra_cfg).unwrap()).unwrap().flag);
    }

    #[test]
    fn finds_real_dota_dir_over_stale_empty_library() {
        let root = workspace("library-priority");
        let steam = root.join("steam");
        let stale_lib = root.join("stale_lib");
        let real_lib = root.join("real_lib");

        // 旧盘符残留空目录（无 dota2.exe）
        let stale_dota = stale_lib
            .join("steamapps")
            .join("common")
            .join("dota 2 beta")
            .join("game")
            .join("dota");
        fs::create_dir_all(&stale_dota).unwrap();
        fs::write(
            stale_lib.join("steamapps").join("appmanifest_570.acf"),
            "\"AppState\"\n{\n\t\"installdir\"\t\t\"dota 2 beta\"\n}\n",
        )
        .unwrap();

        // 真实安装目录（含 dota2.exe）
        let real_dota = real_lib
            .join("steamapps")
            .join("common")
            .join("dota 2 beta");
        fs::create_dir_all(real_dota.join("game").join("dota")).unwrap();
        fs::create_dir_all(real_dota.join("game").join("bin").join("win64")).unwrap();
        fs::write(real_dota.join("game").join("bin").join("win64").join("dota2.exe"), b"mz").unwrap();
        fs::write(
            real_lib.join("steamapps").join("appmanifest_570.acf"),
            "\"AppState\"\n{\n\t\"installdir\"\t\t\"dota 2 beta\"\n}\n",
        )
        .unwrap();

        fs::create_dir_all(steam.join("config")).unwrap();
        let listed = format!(
            "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t{}\n\t}}\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t{}\n\t}}\n}}\n",
            quote_vdf(&stale_lib.to_string_lossy()),
            quote_vdf(&real_lib.to_string_lossy())
        );
        fs::write(steam.join("config").join("libraryfolders.vdf"), listed).unwrap();

        let found = find_dota_dir(&steam).unwrap();
        assert_eq!(normalize_dir(&found), normalize_dir(&real_dota));
    }

    #[test]
    fn cfg_detects_crlf_equivalence_and_other_compatible_cfg_files() {
        let root = workspace("cfg-compat");
        let dota = root.join("dota");
        let gsi_dir = cfg_dir(&dota);
        fs::create_dir_all(&gsi_dir).unwrap();

        // 其他文件名但配置了相同端口与 token
        let custom = gsi_dir.join("gamestate_integration_custom.cfg");
        fs::write(&custom, GSI_CFG).unwrap();
        assert_eq!(
            cfg_presence_in_dota(&dota),
            CfgPresence::OtherFile("gamestate_integration_custom.cfg".to_string())
        );

        // 本工具文件使用 CRLF 换行仍视为 Same
        let crlf = GSI_CFG.replace('\n', "\r\n");
        fs::write(cfg_path(&dota), crlf).unwrap();
        assert_eq!(cfg_presence_in_dota(&dota), CfgPresence::Same);
        assert_eq!(write_cfg(&dota).unwrap(), CfgOutcome::Already);
    }

    #[test]
    fn cfg_write_is_idempotent_and_remove_only_deletes_our_file() {
        let root = workspace("cfg");
        let dota = root.join("dota");
        fs::create_dir_all(dota.join("game").join("dota")).unwrap();
        let other = cfg_path(&dota).with_file_name("gamestate_integration_other.cfg");
        fs::create_dir_all(other.parent().unwrap()).unwrap();
        fs::write(&other, "keep").unwrap();
        assert_eq!(write_cfg(&dota).unwrap(), CfgOutcome::Written);
        assert_eq!(cfg_presence(&cfg_path(&dota)), CfgPresence::Same);
        assert_eq!(write_cfg(&dota).unwrap(), CfgOutcome::Already);
        fs::write(cfg_path(&dota), "stale").unwrap();
        assert_eq!(cfg_presence(&cfg_path(&dota)), CfgPresence::Different);
        assert_eq!(write_cfg(&dota).unwrap(), CfgOutcome::Written);
        assert_eq!(fs::read(cfg_path(&dota)).unwrap(), GSI_CFG.as_bytes());
        assert_eq!(remove_cfg(&dota).unwrap(), CfgOutcome::Removed);
        assert_eq!(remove_cfg(&dota).unwrap(), CfgOutcome::Absent);
        assert_eq!(fs::read_to_string(other).unwrap(), "keep");
    }

    #[test]
    fn launch_file_backup_and_steam_guard() {
        let root = workspace("launch");
        let path = root.join("localconfig.vdf");
        fs::write(&path, with_options("-novid")).unwrap();
        let blocked = write_launch(&path, true, || true);
        assert_eq!(blocked, LaunchOutcome::SkippedSteamRunning);
        assert!(!sibling(&path, "bak").exists());
        assert_eq!(
            launch_value_of(&fs::read_to_string(&path).unwrap(), "570").as_deref(),
            Some("-novid")
        );

        let calls = std::cell::Cell::new(0);
        let raced = write_launch(&path, true, || {
            let seen = calls.get() + 1;
            calls.set(seen);
            seen == 2
        });
        assert_eq!(raced, LaunchOutcome::SkippedSteamRunning);
        assert!(!sibling(&path, "bak").exists());

        assert_eq!(write_launch(&path, true, || false), LaunchOutcome::Added);
        let bak = fs::read_to_string(sibling(&path, "bak")).unwrap();
        assert_eq!(launch_value_of(&bak, "570").as_deref(), Some("-novid"));
        let updated = fs::read_to_string(&path).unwrap();
        assert_eq!(
            launch_value_of(&updated, "570").as_deref(),
            Some("-novid -gamestateintegration")
        );
        assert_eq!(
            write_launch(&path, true, || false),
            LaunchOutcome::AlreadyPresent
        );
        assert_eq!(write_launch(&path, false, || false), LaunchOutcome::Removed);
        let removed = fs::read_to_string(&path).unwrap();
        assert_eq!(launch_value_of(&removed, "570").as_deref(), Some("-novid"));
    }

    #[test]
    fn utf16_launch_file_roundtrips() {
        let root = workspace("utf16");
        let path = root.join("localconfig.vdf");
        let original = with_options("-console");
        fs::write(&path, encode(&original, TextEncoding::Utf16Le)).unwrap();
        assert_eq!(write_launch(&path, true, || false), LaunchOutcome::Added);
        let (text, encoding) = read_encoded(&path).unwrap();
        assert!(matches!(encoding, TextEncoding::Utf16Le));
        assert_eq!(
            launch_value_of(&text, "570").as_deref(),
            Some("-console -gamestateintegration")
        );
        assert!(text.contains("TAIL测试"));
    }

    fn launch_value_of(text: &str, app: &str) -> Option<String> {
        let doc = parse_document(text).ok()?;
        let apps = collect_steam_apps(&doc).ok()?;
        for obj in apps {
            if let Some(app_entry) = obj.entries.iter().find(|entry| entry.key == app)
                && let Vals::Obj(app_obj) = &app_entry.value
                && let Some(val) = entry_str(app_obj, "LaunchOptions")
            {
                return Some(val);
            }
        }
        None
    }

    #[test]
    fn strip_flag_preserves_embedded_quotes_and_windows_paths() {
        let original = with_options(
            r#"-con_logfile="a b.log" -gamestateintegration C:\tools\wrap.exe %command%"#,
        );
        let removed = edit_launch_text(&original, false).unwrap().unwrap();
        assert_eq!(
            launch_value_of(&removed, "570").as_deref(),
            Some(r#"-con_logfile="a b.log" C:\tools\wrap.exe %command%"#)
        );
    }

    #[test]
    fn compatible_cfg_ignores_comments_and_respects_vdf_depth() {
        let commented = "// 127.0.0.1:5394 dota2-tips\n\"Other\"\n{\n\t\"uri\"\t\"http://127.0.0.1:9999\"\n}\n";
        assert!(!looks_like_compatible_cfg(commented));
        assert!(looks_like_compatible_cfg(GSI_CFG));

        let mut deep = String::new();
        for _ in 0..80 {
            deep.push_str("\"a\" { ");
        }
        for _ in 0..80 {
            deep.push_str("} ");
        }
        assert!(parse_document(&deep).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn toolhelp_lists_processes() {
        #[cfg(target_pointer_width = "64")]
        assert_eq!(std::mem::size_of::<ProcessEntry32W>(), 568);
        let names = process_exes().expect("toolhelp");
        assert!(
            names
                .iter()
                .any(|name| name.to_ascii_lowercase().ends_with(".exe"))
        );
    }
}
