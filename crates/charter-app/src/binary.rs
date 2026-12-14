//! Probing, resolving, downloading, verifying and installing external executables (`FFmpeg`,
//! `beatthis-cli` and `timingator-cli`).

use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

use charter_session::Ticket;
use sha2::{Digest, Sha256};

/// Lowercase hexadecimal representation of a digest.
#[expect(clippy::expect_used, reason = "formatting into a String cannot fail")]
pub(crate) fn sha256_hex(digest: &[u8]) -> String {
    use std::fmt::Write as _;

    let mut hex = String::with_capacity(digest.len().saturating_mul(2));
    for byte in digest {
        write!(&mut hex, "{byte:02x}").expect("formatting into a String cannot fail");
    }
    hex
}

/// The operating system families charter knows how to install external tools on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Platform {
    /// Windows (`x86_64`).
    Windows,
    /// macOS (`aarch64` or `x86_64`).
    MacOs,
    /// Linux (`x86_64`).
    Linux,
    /// Any other target; the user supplies binaries manually.
    Other,
}

/// Platform this binary was built for.
pub(crate) const fn native_platform() -> Platform {
    if cfg!(target_os = "windows") {
        Platform::Windows
    } else if cfg!(target_os = "macos") {
        Platform::MacOs
    } else if cfg!(target_os = "linux") {
        Platform::Linux
    } else {
        Platform::Other
    }
}

/// Resolution of one configured executable on a worker thread.
#[derive(Debug, Default)]
pub(crate) enum Probe {
    /// No configured path has been resolved yet.
    #[default]
    Unchecked,
    /// Probe of the current selection on a worker.
    Checking {
        /// Setting being checked.
        configured: String,
        /// Worker's resolved path.
        work: Receiver<Option<PathBuf>>,
    },
    /// The selection has been probed.
    Checked {
        /// Setting that was resolved.
        configured: String,
        /// Executable that passed the probe, when one was found.
        binary: Option<PathBuf>,
    },
}

/// One probe poll, distinguishing a stopped worker from a missing binary.
pub(crate) enum ProbeUpdate {
    /// No probe is active.
    Idle,
    /// Probe worker has not finished.
    Checking,
    /// Current selection resolved to an optional validated binary.
    Resolved(Option<PathBuf>),
    /// Probe worker exited without a result.
    Stopped,
}

impl Probe {
    /// Begin a probe only when the configured setting has changed, including A→B→A.
    pub(crate) fn start(
        &mut self,
        selected: &str,
        find: impl FnOnce(&str) -> Option<PathBuf> + Send + 'static,
    ) -> bool {
        let current = match self {
            Self::Unchecked => None,
            Self::Checking { configured, .. } | Self::Checked { configured, .. } => {
                Some(configured.as_str())
            }
        };
        if current == Some(selected) {
            return false;
        }
        let configured = selected.to_owned();
        let chosen = configured.clone();
        let (send, work) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            drop(send.send(find(&chosen)));
        });
        *self = Self::Checking { configured, work };
        true
    }

    /// Validated executable, or none while probing and when unavailable.
    pub(crate) fn binary(&self) -> Option<&Path> {
        match self {
            Self::Checked { binary, .. } => binary.as_deref(),
            Self::Unchecked | Self::Checking { .. } => None,
        }
    }

    /// Return the cached binary when `selected` was already checked, otherwise resolve on demand.
    pub(crate) fn resolve_or(
        &self,
        selected: &str,
        find: impl FnOnce(&str) -> Option<PathBuf>,
    ) -> Option<PathBuf> {
        match self {
            Self::Checked { configured, binary } if configured == selected => binary.clone(),
            Self::Unchecked | Self::Checking { .. } | Self::Checked { .. } => find(selected),
        }
    }

    /// Resolve a probe once, disregarding any superseded worker's result.
    pub(crate) fn poll(&mut self) -> ProbeUpdate {
        let Self::Checking { configured, work } = self else {
            return ProbeUpdate::Idle;
        };
        let (result, binary) = match work.try_recv() {
            Ok(binary) => (ProbeUpdate::Resolved(binary.clone()), binary),
            Err(TryRecvError::Empty) => return ProbeUpdate::Checking,
            Err(TryRecvError::Disconnected) => (ProbeUpdate::Stopped, None),
        };
        *self = Self::Checked {
            configured: configured.clone(),
            binary,
        };
        result
    }

    /// Inject a pre-resolved binary in unit tests without spawning processes.
    #[cfg(test)]
    pub(crate) fn set_checked(&mut self, binary: Option<PathBuf>) {
        *self = Self::Checked {
            configured: String::new(),
            binary,
        };
    }
}

/// Progress or terminal outcome emitted by a binary installation worker.
#[derive(Debug)]
pub(crate) enum InstallProgress {
    /// Share of the archive downloaded, from 0 to 1.
    Downloaded(f32),
    /// Installed binary path, or why installation failed.
    Finished(Result<PathBuf, String>),
}

/// One poll of an active binary installer.
pub(crate) enum InstallUpdate {
    /// No installation owns the tool's folder.
    Idle,
    /// Active worker has no new message yet.
    Running,
    /// Download progress from the active request.
    Progress(Ticket, f32),
    /// Worker completed with an installed binary or failure.
    Finished(Ticket, Result<PathBuf, String>),
}

/// Background installation lifecycle shared by `FFmpeg` and external tracker releases.
#[derive(Debug, Default)]
pub(crate) enum Install {
    /// No installation owns the release folder.
    #[default]
    Idle,
    /// Archive download, verification, extraction and activation.
    Running {
        /// Request identity.
        ticket: Ticket,
        /// Worker's progress and result.
        work: Receiver<InstallProgress>,
        /// Cooperative cancellation checked between reads and activation.
        cancelled: Arc<AtomicBool>,
    },
    /// Cancelled worker retained until it stops touching staged files.
    Stopping {
        /// Request identity still owned by the worker.
        ticket: Ticket,
        /// Worker channel retained to prevent overlapping installs.
        work: Receiver<InstallProgress>,
        /// The cancelled worker's own flag.
        cancelled: Arc<AtomicBool>,
    },
}

impl Install {
    /// The request whose worker still owns the release folder.
    pub(crate) const fn ticket(&self) -> Option<Ticket> {
        match self {
            Self::Idle => None,
            Self::Running { ticket, .. } | Self::Stopping { ticket, .. } => Some(*ticket),
        }
    }

    /// Start an installation worker when idle; otherwise return a refusal message.
    pub(crate) fn start(
        &mut self,
        ticket: Ticket,
        label: &str,
        run: impl FnOnce(&Sender<InstallProgress>, &AtomicBool) -> Result<PathBuf, String>
        + Send
        + 'static,
    ) -> Result<(), String> {
        if !matches!(self, Self::Idle) {
            return Err(format!("a {label} installation is already running"));
        }
        let (send, work) = std::sync::mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = Arc::clone(&cancelled);
        std::thread::spawn(move || {
            if worker_cancelled.load(Ordering::Relaxed)
                || send.send(InstallProgress::Downloaded(0.0)).is_err()
            {
                return;
            }
            let result = run(&send, &worker_cancelled);
            if !worker_cancelled.load(Ordering::Relaxed) {
                drop(send.send(InstallProgress::Finished(result)));
            }
        });
        *self = Self::Running {
            ticket,
            work,
            cancelled,
        };
        Ok(())
    }

    /// Ask the worker to stop and retain it until disconnect to prevent overlapping writes.
    pub(crate) fn cancel(&mut self) {
        if let Self::Stopping { cancelled, .. } = self {
            cancelled.store(true, Ordering::Relaxed);
        }
        if matches!(self, Self::Running { .. })
            && let Self::Running {
                ticket,
                work,
                cancelled,
            } = std::mem::take(self)
        {
            cancelled.store(true, Ordering::Relaxed);
            *self = Self::Stopping {
                ticket,
                work,
                cancelled,
            };
        }
    }

    /// Consume one worker message; a stopping worker never emits a stale answer.
    pub(crate) fn poll(&mut self) -> InstallUpdate {
        let (ticket, work) = match self {
            Self::Idle => return InstallUpdate::Idle,
            Self::Running { ticket, work, .. } => (*ticket, work),
            Self::Stopping { work, .. } => loop {
                match work.try_recv() {
                    Ok(_) => {}
                    Err(TryRecvError::Empty) => return InstallUpdate::Running,
                    Err(TryRecvError::Disconnected) => {
                        *self = Self::Idle;
                        return InstallUpdate::Idle;
                    }
                }
            },
        };
        match work.try_recv() {
            Ok(InstallProgress::Downloaded(share)) => InstallUpdate::Progress(ticket, share),
            Ok(InstallProgress::Finished(result)) => {
                *self = Self::Idle;
                InstallUpdate::Finished(ticket, result)
            }
            Err(TryRecvError::Empty) => InstallUpdate::Running,
            Err(TryRecvError::Disconnected) => {
                *self = Self::Idle;
                InstallUpdate::Finished(ticket, Err("the download stopped".to_owned()))
            }
        }
    }
}

/// Command for a helper executable that hides console windows on Windows GUI builds.
pub(crate) fn background_command(program: &Path) -> Command {
    #[cfg_attr(
        not(target_os = "windows"),
        expect(unused_mut, reason = "Windows sets creation flags on the command")
    )]
    let mut command = Command::new(program);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// Check whether `candidate` exits successfully for `version_arg` within two seconds.
pub(crate) fn runs(candidate: &Path, version_arg: &str) -> bool {
    let Ok(mut child) = background_command(candidate)
        .arg(version_arg)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if started.elapsed() < Duration::from_secs(2) => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Ok(None) | Err(_) => {
                drop(child.kill());
                drop(child.wait());
                return false;
            }
        }
    }
}

/// Resolve `executable` by checking `configured`, optional `extra_dirs`, and `path_dirs` in order.
pub(crate) fn resolve(
    configured: &str,
    extra_dirs: impl IntoIterator<Item = PathBuf>,
    path_dirs: impl IntoIterator<Item = PathBuf>,
    exists: impl Fn(&Path) -> bool,
    runs: impl Fn(&Path) -> bool,
    executable: &str,
) -> Option<PathBuf> {
    if !configured.is_empty() {
        let path = Path::new(configured);
        if exists(path) && runs(path) {
            return Some(path.to_path_buf());
        }
    }
    extra_dirs
        .into_iter()
        .chain(path_dirs)
        .map(|folder| folder.join(executable))
        .find(|path| exists(path) && runs(path))
}

/// Find a working `executable` from `configured`, `extra_dirs`, then `PATH`.
pub(crate) fn installed_with_dirs(
    configured: &str,
    executable: &str,
    version_arg: &str,
    extra_dirs: impl IntoIterator<Item = PathBuf>,
) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    resolve(
        configured,
        extra_dirs,
        std::env::split_paths(&path),
        Path::is_file,
        |candidate| runs(candidate, version_arg),
        executable,
    )
}

/// Save an archive as it arrives, refusing an incomplete response, oversized body or bad checksum.
#[expect(
    clippy::too_many_arguments,
    reason = "streaming verification coordinates I/O, limits, label, cancellation and progress"
)]
pub(crate) fn copy_verified(
    reader: &mut impl Read,
    writer: &mut impl Write,
    expected_sha256: &str,
    length: Option<u64>,
    max_bytes: u64,
    label: &str,
    mut check: impl FnMut() -> bool,
    mut progress: impl FnMut(f32) -> bool,
) -> Result<(), String> {
    let mut buffer = vec![0_u8; 1 << 16];
    let mut hash = Sha256::new();
    let (mut read, mut told) = (0_u64, 0_u64);
    loop {
        if !check() {
            return Err(format!("{label} download cancelled"));
        }
        let count = reader
            .read(&mut buffer)
            .map_err(|why| format!("reading the {label} download: {why}"))?;
        if count == 0 {
            break;
        }
        read = read.saturating_add(u64::try_from(count).unwrap_or(u64::MAX));
        if read > max_bytes {
            return Err(format!("the {label} archive is too large"));
        }
        let chunk = buffer.get(..count).unwrap_or_default();
        writer
            .write_all(chunk)
            .map_err(|why| format!("writing the {label} download: {why}"))?;
        hash.update(chunk);
        if let Some(length) = length.filter(|length| *length > 0)
            && read.saturating_mul(100).div_euclid(length) > told
        {
            told = read.saturating_mul(100).div_euclid(length);
            if !progress(download_share(read, length)) {
                return Err(format!("{label} download cancelled"));
            }
        }
    }
    if length.is_some_and(|length| length > 0 && read != length) {
        return Err(format!("incomplete {label} download"));
    }
    if sha256_hex(&hash.finalize()) != expected_sha256 {
        return Err(format!(
            "the {label} download checksum does not match the published value"
        ));
    }
    Ok(())
}

#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "download progress is approximate"
)]
/// Share of a download received when its length is known.
pub(crate) fn download_share(read: u64, length: u64) -> f32 {
    read as f32 / length as f32
}

/// Extract one matching binary entry from a ZIP archive without trusting archive-supplied paths.
pub(crate) fn extract_zip_binary(
    archive: impl Read + Seek,
    output: &mut impl Write,
    match_entry: impl Fn(&str) -> bool,
    max_bytes: u64,
    wanted: &str,
    label: &str,
) -> Result<(), String> {
    let mut zip = zip::ZipArchive::new(archive)
        .map_err(|why| format!("the {label} download is not a ZIP: {why}"))?;
    let mut found = None;
    for index in 0..zip.len() {
        let entry = zip
            .by_index(index)
            .map_err(|why| format!("cannot read the {label} ZIP: {why}"))?;
        let name = entry
            .name()
            .map_err(|why| format!("cannot read the {label} ZIP entry name: {why}"))?;
        if match_entry(&name) {
            found = Some(index);
            break;
        }
    }
    let index = found.ok_or_else(|| format!("the {label} ZIP does not contain {wanted}"))?;
    let mut entry = zip
        .by_index(index)
        .map_err(|why| format!("cannot read the {label} binary in the ZIP: {why}"))?;
    if entry.size() > max_bytes {
        return Err(format!("the {label} binary in the ZIP is too large"));
    }
    let copied = io::copy(&mut entry, output)
        .map_err(|why| format!("could not extract {label} from the ZIP: {why}"))?;
    if copied != entry.size() {
        return Err(format!("the {label} binary in the ZIP is incomplete"));
    }
    Ok(())
}

/// Extract one matching regular-file binary entry from a `.tar.gz` archive without trusting
/// archive-supplied paths, symlinks or permissions.
pub(crate) fn extract_tar_gz_binary(
    archive: impl Read,
    output: &mut impl Write,
    match_entry: impl Fn(&str) -> bool,
    max_bytes: u64,
    wanted: &str,
    label: &str,
) -> Result<(), String> {
    let mut decoder = flate2::read::GzDecoder::new(archive);
    let mut header = [0_u8; 512];
    let mut long_name: Option<String> = None;

    loop {
        match read_tar_block(&mut decoder, &mut header)
            .map_err(|why| format!("cannot read the {label} tar.gz archive: {why}"))?
        {
            TarBlock::Eof => break,
            TarBlock::Header => {}
        }
        verify_tar_checksum(&header)
            .map_err(|why| format!("corrupt {label} tar.gz header: {why}"))?;
        let size = parse_tar_size(&header)
            .map_err(|why| format!("invalid {label} tar.gz entry size: {why}"))?;
        let padded = size
            .checked_add(512_u64.saturating_sub(size % 512) % 512)
            .ok_or_else(|| format!("invalid {label} tar.gz entry size"))?;
        let typeflag = header[156];

        if typeflag == b'L' {
            if size > 4096 {
                return Err(format!("the {label} tar.gz long filename is too large"));
            }
            let mut raw = Vec::new();
            decoder
                .by_ref()
                .take(size)
                .read_to_end(&mut raw)
                .map_err(|why| format!("reading {label} tar.gz long filename: {why}"))?;
            let skip = padded.saturating_sub(size);
            skip_exact(&mut decoder, skip)
                .map_err(|why| format!("skipping {label} tar.gz padding: {why}"))?;
            let text = String::from_utf8_lossy(&raw);
            long_name = Some(text.trim_end_matches('\0').to_owned());
            continue;
        }

        let name = long_name.take().unwrap_or_else(|| tar_entry_name(&header));
        let is_regular = matches!(typeflag, 0 | b'0');
        if is_regular && match_entry(&name) {
            if size > max_bytes {
                return Err(format!("the {label} binary in the tar.gz is too large"));
            }
            let copied = io::copy(&mut decoder.by_ref().take(size), output)
                .map_err(|why| format!("could not extract {label} from the tar.gz: {why}"))?;
            if copied != size {
                return Err(format!("the {label} binary in the tar.gz is incomplete"));
            }
            return Ok(());
        }
        skip_exact(&mut decoder, padded)
            .map_err(|why| format!("reading the {label} tar.gz archive: {why}"))?;
    }

    Err(format!("the {label} tar.gz does not contain {wanted}"))
}

/// Result of reading the next 512-byte tar header block.
enum TarBlock {
    /// A non-zero header block was read.
    Header,
    /// Reached clean EOF or the all-zero end-of-archive marker.
    Eof,
}

/// Read one 512-byte tar header block, distinguishing clean EOF/zero-block from truncation.
fn read_tar_block(reader: &mut impl Read, block: &mut [u8; 512]) -> io::Result<TarBlock> {
    let mut filled = 0_usize;
    while filled < block.len() {
        let count = reader.read(block.get_mut(filled..).unwrap_or_default())?;
        if count == 0 {
            if filled == 0 {
                return Ok(TarBlock::Eof);
            }
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "truncated tar header block",
            ));
        }
        filled = filled.saturating_add(count);
    }
    if block.iter().all(|&byte| byte == 0) {
        Ok(TarBlock::Eof)
    } else {
        Ok(TarBlock::Header)
    }
}

/// Skip exactly `bytes` from `reader`, failing on premature EOF.
fn skip_exact(reader: &mut impl Read, bytes: u64) -> io::Result<()> {
    let skipped = io::copy(&mut reader.by_ref().take(bytes), &mut io::sink())?;
    if skipped != bytes {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "unexpected end of tar archive",
        ));
    }
    Ok(())
}

/// Verify the standard POSIX/GNU tar header checksum (bytes `148..156` treated as spaces).
fn verify_tar_checksum(header: &[u8; 512]) -> Result<(), String> {
    let expected = parse_tar_octal(&header[148..156])?;
    let mut unsigned_sum = 0_u64;
    for (index, &byte) in header.iter().enumerate() {
        let value = if (148..156).contains(&index) {
            u64::from(b' ')
        } else {
            u64::from(byte)
        };
        unsigned_sum = unsigned_sum.saturating_add(value);
    }
    if unsigned_sum == expected {
        Ok(())
    } else {
        Err("header checksum mismatch".to_owned())
    }
}

/// Parse a tar size field (standard octal or GNU base-256).
#[expect(
    clippy::big_endian_bytes,
    reason = "GNU tar base-256 size fields are big-endian by specification"
)]
fn parse_tar_size(header: &[u8; 512]) -> Result<u64, String> {
    let field: [u8; 12] = header[124..136]
        .try_into()
        .ok()
        .ok_or_else(|| "short tar size field".to_owned())?;
    if field[0] & 0x80 != 0 {
        if field[0] != 0x80 || field[1] != 0 || field[2] != 0 || field[3] != 0 {
            return Err("unsupported base-256 tar size".to_owned());
        }
        return Ok(u64::from_be_bytes([
            field[4], field[5], field[6], field[7], field[8], field[9], field[10], field[11],
        ]));
    }
    parse_tar_octal(&field)
}

/// Parse an ASCII octal field terminated by NUL or space.
fn parse_tar_octal(field: &[u8]) -> Result<u64, String> {
    let trimmed = std::str::from_utf8(field)
        .ok()
        .ok_or_else(|| "non-UTF8 octal field".to_owned())?
        .trim_matches(|ch: char| ch == '\0' || ch == ' ');
    if trimmed.is_empty() {
        return Ok(0);
    }
    u64::from_str_radix(trimmed, 8)
        .ok()
        .ok_or_else(|| format!("invalid octal number '{trimmed}'"))
}

/// Extract a tar entry path from its `name` (`0..100`) and optional POSIX ustar `prefix` (`345..500`).
fn tar_entry_name(header: &[u8; 512]) -> String {
    let nul_str = |slice: &[u8]| {
        let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
        String::from_utf8_lossy(slice.get(..end).unwrap_or_default()).into_owned()
    };
    let name = nul_str(&header[0..100]);
    if &header[257..263] == b"ustar\0" {
        let prefix = nul_str(&header[345..500]);
        if !prefix.is_empty() {
            return format!("{prefix}/{name}");
        }
    }
    name
}

/// Extract and validate a GitHub release tag from a `/releases/latest` `Location` header.
pub(crate) fn parse_release_tag(repo: &str, location: &str) -> Result<String, String> {
    let trimmed = location
        .split(['?', '#'])
        .next()
        .unwrap_or_default()
        .trim_end_matches('/');
    let abs_prefix = format!("https://github.com/{repo}/releases/tag/");
    let rel_prefix = format!("/{repo}/releases/tag/");
    let tag = trimmed
        .strip_prefix(&abs_prefix)
        .or_else(|| trimmed.strip_prefix(&rel_prefix))
        .ok_or_else(|| format!("unexpected GitHub release redirect for {repo}"))?;
    if tag.is_empty()
        || tag.contains("..")
        || !tag
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'))
    {
        return Err(format!("invalid GitHub release tag '{tag}'"));
    }
    Ok(tag.to_owned())
}

/// Parse a `SHA256SUMS.txt` manifest and return `(sha256_lowercase, filename)` for the unique
/// asset ending with `suffix`.
pub(crate) fn parse_sha256sums_entry(
    body: &str,
    suffix: &str,
    label: &str,
) -> Result<(String, String), String> {
    let mut matched: Option<(String, String)> = None;
    for line in body.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        let (Some(digest), Some(raw_name)) = (parts.next(), parts.next()) else {
            return Err(format!("the {label} SHA256SUMS.txt line is malformed"));
        };
        if parts.next().is_some() {
            return Err(format!("the {label} SHA256SUMS.txt line is malformed"));
        }
        let filename = raw_name.strip_prefix('*').unwrap_or(raw_name);
        if !filename.ends_with(suffix) {
            continue;
        }
        if digest.len() != 64 || !digest.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(format!("the {label} checksum is invalid"));
        }
        if filename.is_empty()
            || filename.contains("..")
            || !filename
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'))
        {
            return Err(format!("the {label} release filename is invalid"));
        }
        if matched.is_some() {
            return Err(format!(
                "multiple {label} release assets match '{suffix}' in SHA256SUMS.txt"
            ));
        }
        matched = Some((digest.to_ascii_lowercase(), filename.to_owned()));
    }
    matched.ok_or_else(|| format!("no {label} release asset matching '{suffix}' in SHA256SUMS.txt"))
}

/// Set executable permission bits on Unix platforms (Linux and macOS).
#[cfg(unix)]
pub(crate) fn set_executable(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt as _;

    let mut permissions = std::fs::metadata(path)
        .map_err(|why| format!("{}: {why}", path.display()))?
        .permissions();
    permissions.set_mode(permissions.mode() | 0o111);
    std::fs::set_permissions(path, permissions)
        .map_err(|why| format!("{}: {why}", path.display()))?;
    Ok(())
}

/// No-op on non-Unix platforms.
#[cfg(not(unix))]
pub(crate) fn set_executable(_path: &Path) -> Result<(), String> {
    Ok(())
}

/// Discard the archive in either case and the binary partial when installation fails.
pub(crate) fn cleanup_partials<T>(
    result: Result<T, String>,
    archive: &Path,
    binary_partial: &Path,
    remove: impl Fn(&Path) -> io::Result<()>,
) -> Result<T, String> {
    drop(remove(archive));
    if result.is_err() {
        drop(remove(binary_partial));
    }
    result
}

/// Validate before asking the platform to replace any installed executable.
pub(crate) fn activate_staged(
    partial: &Path,
    installed: &Path,
    label: &str,
    validate: impl FnOnce(&Path) -> bool,
    publish: impl FnOnce(&Path, &Path) -> Result<(), String>,
) -> Result<(), String> {
    if !validate(partial) {
        return Err(format!(
            "the downloaded {label} could not run on this computer"
        ));
    }
    publish(partial, installed)
}

/// Publish validated bytes, restoring the previous Windows executable if activation fails.
pub(crate) fn publish_binary(
    partial: &Path,
    installed: &Path,
    #[cfg_attr(
        not(target_os = "windows"),
        expect(
            unused_variables,
            reason = "only Windows needs a backup file beside the binary"
        )
    )]
    backup_name: &str,
    #[cfg_attr(
        not(target_os = "windows"),
        expect(unused_variables, reason = "only Windows needs a backup directory")
    )]
    directory: &Path,
    #[cfg_attr(
        not(target_os = "windows"),
        expect(
            unused_variables,
            reason = "only Windows names the tool in backup errors"
        )
    )]
    label: &str,
) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let backup = directory.join(backup_name);
        let had_old = installed.exists();
        if had_old {
            if backup.exists() {
                return Err(format!(
                    "{} already exists; keeping the installed {label} untouched",
                    backup.display()
                ));
            }
            std::fs::rename(installed, &backup)
                .map_err(|why| format!("{}: {why}", installed.display()))?;
        }
        if let Err(why) = std::fs::rename(partial, installed) {
            if had_old {
                std::fs::rename(&backup, installed).map_err(|restore| {
                    format!(
                        "{}: activation failed: {why}; restoring the previous binary failed: {restore}",
                        installed.display()
                    )
                })?;
            }
            return Err(format!("{}: {why}", installed.display()));
        }
        if had_old {
            drop(std::fs::remove_file(&backup));
        }
    }
    #[cfg(not(target_os = "windows"))]
    std::fs::rename(partial, installed).map_err(|why| format!("{}: {why}", installed.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use flate2::Compression;
    use flate2::write::GzEncoder;

    use super::*;

    fn tar_header(name: &str, size: usize, typeflag: u8) -> [u8; 512] {
        let mut header = [0_u8; 512];
        header[..name.len()].copy_from_slice(name.as_bytes());
        let octal = format!("{size:011o}\0");
        header[124..136].copy_from_slice(octal.as_bytes());
        header[156] = typeflag;
        header[257..263].copy_from_slice(b"ustar\0");
        header[263..265].copy_from_slice(b"00");
        header[148..156].fill(b' ');
        let sum: u32 = header.iter().map(|&b| u32::from(b)).sum();
        let checksum = format!("{sum:06o}\0 ");
        header[148..156].copy_from_slice(checksum.as_bytes());
        header
    }

    fn tar_gz(entries: &[(&str, u8, &[u8])]) -> Vec<u8> {
        let mut raw = Vec::new();
        for &(name, typeflag, data) in entries {
            raw.extend_from_slice(&tar_header(name, data.len(), typeflag));
            raw.extend_from_slice(data);
            let pad = 512_usize.saturating_sub(data.len() % 512) % 512;
            raw.resize(raw.len().saturating_add(pad), 0);
        }
        raw.resize(raw.len().saturating_add(1024), 0);
        let mut gz = GzEncoder::new(Vec::new(), Compression::default());
        gz.write_all(&raw).unwrap();
        gz.finish().unwrap()
    }

    #[test]
    fn verified_copy_accepts_the_published_lowercase_sha256() {
        let mut output = Vec::new();
        copy_verified(
            &mut Cursor::new(b"weights"),
            &mut output,
            "9a129038d9a00aed0cf6a7ea059ca50a813449061ab87848cf1a13eafdf33b2c",
            Some(7),
            7,
            "weights",
            || true,
            |_| true,
        )
        .unwrap();
        assert_eq!(output, b"weights");
    }

    #[test]
    fn zip_extracts_the_matching_binary_entry() {
        let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
        archive
            .start_file("release/tool", zip::write::SimpleFileOptions::default())
            .unwrap();
        archive.write_all(b"binary").unwrap();
        let archive = archive.finish().unwrap();

        let mut output = Vec::new();
        extract_zip_binary(
            archive,
            &mut output,
            |name| name == "release/tool",
            1024,
            "tool",
            "tool",
        )
        .unwrap();
        assert_eq!(output, b"binary");
    }

    #[test]
    fn configured_path_takes_precedence_over_sibling_and_path() {
        let selected = resolve(
            "/custom/beatthis-cli",
            [PathBuf::from("/app")],
            [PathBuf::from("/usr/bin")],
            |_| true,
            |_| true,
            "beatthis-cli",
        );
        assert_eq!(selected, Some(PathBuf::from("/custom/beatthis-cli")));
    }

    #[test]
    fn sibling_directory_takes_precedence_over_path_when_configured_is_empty_or_broken() {
        let selected = resolve(
            "/broken/beatthis-cli",
            [PathBuf::from("/app")],
            [PathBuf::from("/usr/bin")],
            |path| path != Path::new("/missing"),
            |path| path != Path::new("/broken/beatthis-cli"),
            "beatthis-cli",
        );
        assert_eq!(selected, Some(PathBuf::from("/app/beatthis-cli")));
    }

    #[test]
    fn falls_back_to_path_when_sibling_is_missing() {
        let selected = resolve(
            "",
            [PathBuf::from("/app")],
            [PathBuf::from("/usr/local/bin")],
            |path| path == Path::new("/usr/local/bin/timingator-cli"),
            |_| true,
            "timingator-cli",
        );
        assert_eq!(
            selected,
            Some(PathBuf::from("/usr/local/bin/timingator-cli"))
        );
    }

    #[test]
    fn resolve_or_reuses_cache_only_for_the_matching_configuration() {
        let mut probe = Probe::default();
        assert_eq!(
            probe.resolve_or("", |_| Some(PathBuf::from("/fallback"))),
            Some(PathBuf::from("/fallback"))
        );
        probe.set_checked(Some(PathBuf::from("/app/beatthis-cli")));
        assert_eq!(
            probe.resolve_or("", |_| panic!("must reuse cached probe")),
            Some(PathBuf::from("/app/beatthis-cli"))
        );
        assert_eq!(
            probe.resolve_or("/other/beatthis-cli", |path| Some(PathBuf::from(path))),
            Some(PathBuf::from("/other/beatthis-cli"))
        );
    }

    #[test]
    fn tar_gz_extracts_only_the_matching_regular_binary_and_ignores_symlinks() {
        let archive = tar_gz(&[
            ("timingator-cli-0.1.0-linux-x86_64/", b'5', b""),
            ("timingator-cli-0.1.0-linux-x86_64/LICENSE", b'0', b"MIT"),
            (
                "timingator-cli-0.1.0-linux-x86_64/timingator-cli",
                b'2',
                b"",
            ),
            (
                "timingator-cli-0.1.0-linux-x86_64/timingator-cli",
                b'0',
                b"\x7fELF binary",
            ),
        ]);
        let mut output = Vec::new();
        extract_tar_gz_binary(
            Cursor::new(archive),
            &mut output,
            |name| name == "timingator-cli" || name.ends_with("/timingator-cli"),
            1024,
            "timingator-cli",
            "timingator-cli",
        )
        .unwrap();
        assert_eq!(output, b"\x7fELF binary");
    }

    #[test]
    fn tar_gz_handles_gnu_longname_and_rejects_oversized_or_missing_binary() {
        let long_path = format!("{}/beatthis-cli", "a".repeat(120));
        let archive = tar_gz(&[
            ("././@LongLink", b'L', long_path.as_bytes()),
            ("truncated", b'0', b"ELF beatthis"),
        ]);
        let mut output = Vec::new();
        extract_tar_gz_binary(
            Cursor::new(&archive),
            &mut output,
            |name| name.ends_with("/beatthis-cli"),
            1024,
            "beatthis-cli",
            "beatthis-cli",
        )
        .unwrap();
        assert_eq!(output, b"ELF beatthis");

        let too_large = extract_tar_gz_binary(
            Cursor::new(&archive),
            &mut io::sink(),
            |name| name.ends_with("/beatthis-cli"),
            4,
            "beatthis-cli",
            "beatthis-cli",
        )
        .unwrap_err();
        assert!(too_large.contains("too large"), "{too_large}");

        let missing = extract_tar_gz_binary(
            Cursor::new(&archive),
            &mut io::sink(),
            |name| name.ends_with("/other"),
            1024,
            "other",
            "beatthis-cli",
        )
        .unwrap_err();
        assert!(missing.contains("does not contain other"), "{missing}");
    }

    #[test]
    fn parses_github_release_tags_and_rejects_unexpected_redirects() {
        assert_eq!(
            parse_release_tag(
                "cN3rd/timingator-cli",
                "https://github.com/cN3rd/timingator-cli/releases/tag/v0.1.0"
            )
            .unwrap(),
            "v0.1.0"
        );
        assert_eq!(
            parse_release_tag(
                "cN3rd/beatthis-cli",
                "/cN3rd/beatthis-cli/releases/tag/v0.1.1?foo=bar"
            )
            .unwrap(),
            "v0.1.1"
        );
        parse_release_tag(
            "cN3rd/beatthis-cli",
            "https://evil.example/cN3rd/beatthis-cli/releases/tag/v0.1.1",
        )
        .unwrap_err();
        parse_release_tag(
            "cN3rd/beatthis-cli",
            "https://github.com/cN3rd/beatthis-cli/releases/tag/../other",
        )
        .unwrap_err();
    }

    #[test]
    fn parses_sha256sums_manifest_and_rejects_bad_names_or_hashes() {
        let manifest = "\
af622951bd4f7af0220c2acfe51d75b05fa87863f873555e86ca85d2d6d2d582  timingator-cli-0.1.0-linux-x86_64.tar.gz
d929c7ecad6407673b7477da05ae70adc17587ed80494a4c73aefcc5667da67b  timingator-cli-0.1.0-macos-aarch64.tar.gz
3b522e6000a314d99154b79cb7b1c4a28399de02cdb8ea30d7a5ca1045ee4563  *timingator-cli-0.1.0-windows-x86_64.zip
";
        let (sha, file) =
            parse_sha256sums_entry(manifest, "-linux-x86_64.tar.gz", "timingator-cli").unwrap();
        assert_eq!(
            sha,
            "af622951bd4f7af0220c2acfe51d75b05fa87863f873555e86ca85d2d6d2d582"
        );
        assert_eq!(file, "timingator-cli-0.1.0-linux-x86_64.tar.gz");

        let (_, win) =
            parse_sha256sums_entry(manifest, "-windows-x86_64.zip", "timingator-cli").unwrap();
        assert_eq!(win, "timingator-cli-0.1.0-windows-x86_64.zip");

        parse_sha256sums_entry(manifest, "-linux-aarch64.tar.gz", "timingator-cli").unwrap_err();
        parse_sha256sums_entry(
            "af622951bd4f7af0220c2acfe51d75b05fa87863f873555e86ca85d2d6d2d582  ../evil-linux-x86_64.tar.gz",
            "-linux-x86_64.tar.gz",
            "timingator-cli",
        )
        .unwrap_err();
    }
}
