use std::io::Read;
#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;

const MAX_OCR_OUTPUT_BYTES: usize = 512 * 1024; // 512 KiB per page/image
#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrAvailability {
    pub engine_available: bool,
    pub engine_source: String,
    pub tessdata_available: bool,
    pub available_languages: Vec<String>,
    pub pdf_rasterizer_available: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrInstallResult {
    pub installed: bool,
    pub already_installed: bool,
    pub message: String,
    pub availability: OcrAvailability,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OcrError {
    EngineUnavailable,
    LanguageMissing(String),
    RasterizerUnavailable,
    Cancelled,
    TimedOut,
    ExecutionFailed(String),
}

impl OcrError {
    pub fn safe_code(&self) -> &'static str {
        match self {
            Self::EngineUnavailable => "OCR_ENGINE_UNAVAILABLE",
            Self::LanguageMissing(_) => "OCR_LANGUAGE_MISSING",
            Self::RasterizerUnavailable => "SCANNED_PDF_RASTERIZER_UNAVAILABLE",
            Self::Cancelled => "OCR_CANCELLED",
            Self::TimedOut => "OCR_TIMEOUT",
            Self::ExecutionFailed(_) => "OCR_EXECUTION_FAILED",
        }
    }

    pub fn user_message(&self) -> String {
        match self {
            Self::EngineUnavailable => {
                "Local Tesseract OCR is not installed or bundled yet. Still searchable by filename."
                    .to_string()
            }
            Self::LanguageMissing(lang) => format!(
                "OCR language pack ({lang}) is not available locally. Still searchable by filename."
            ),
            Self::RasterizerUnavailable => {
                "Scanned PDF page rasterizer is not available locally. Digital text (if any) and filename remain searchable."
                    .to_string()
            }
            Self::Cancelled => "Text recognition cancelled.".to_string(),
            Self::TimedOut => {
                "Local OCR timed out on this file. Still searchable by filename; retry later."
                    .to_string()
            }
            Self::ExecutionFailed(_) => {
                "Local OCR could not read this image. Still searchable by filename.".to_string()
            }
        }
    }
}

pub trait OcrEngine: Send + Sync + 'static {
    fn availability(&self) -> OcrAvailability;
    fn recognize_image(
        &self,
        image_path: &Path,
        language: &str,
        timeout: Duration,
        cancelled: &AtomicBool,
    ) -> Result<String, OcrError>;
}

pub trait PdfRasterizer: Send + Sync + 'static {
    fn is_available(&self) -> bool;
    fn rasterize_page(
        &self,
        pdf_path: &Path,
        page_number: u32,
        output_png: &Path,
        timeout: Duration,
        cancelled: &AtomicBool,
    ) -> Result<(), OcrError>;
}

/// Validates OCR language parameter against a strict local allowlist so arbitrary
/// CLI flags can never be injected into the Tesseract subprocess.
pub fn validate_ocr_language(raw: &str) -> Result<&'static str, OcrError> {
    match raw.trim() {
        "eng" => Ok("eng"),
        "eng+fil" => Ok("eng+fil"),
        "fil" => Ok("fil"),
        other => Err(OcrError::LanguageMissing(other.to_string())),
    }
}

/// Local process-isolated Tesseract CLI adapter.
/// Searches bundled Tauri resources first, then env overrides, then standard Windows paths.
#[derive(Debug, Clone)]
pub struct TesseractCliOcr {
    bundled_bin: Option<PathBuf>,
    bundled_tessdata: Option<PathBuf>,
}

impl TesseractCliOcr {
    pub fn new(bundled_bin: Option<PathBuf>, bundled_tessdata: Option<PathBuf>) -> Self {
        Self {
            bundled_bin,
            bundled_tessdata,
        }
    }

    fn discover_binary(&self) -> Option<(PathBuf, &'static str)> {
        if let Some(ref p) = self.bundled_bin {
            if p.is_file() {
                return Some((p.clone(), "bundled-sidecar"));
            }
        }
        if let Ok(env_path) = std::env::var("TESSERACT_PATH") {
            let p = PathBuf::from(env_path);
            if p.is_file() {
                return Some((p, "env-override"));
            }
        }
        #[cfg(target_os = "windows")]
        {
            for candidate in [
                r"C:\Program Files\Tesseract-OCR\tesseract.exe",
                r"C:\Program Files (x86)\Tesseract-OCR\tesseract.exe",
            ] {
                let p = PathBuf::from(candidate);
                if p.is_file() {
                    return Some((p, "windows-system"));
                }
            }
        }
        // Check PATH by probing `tesseract --version` only via direct binary resolution.
        if let Ok(path_var) = std::env::var("PATH") {
            let exe_name = if cfg!(target_os = "windows") {
                "tesseract.exe"
            } else {
                "tesseract"
            };
            for dir in std::env::split_paths(&path_var) {
                let candidate = dir.join(exe_name);
                if candidate.is_file() {
                    return Some((candidate, "system-path"));
                }
            }
        }
        None
    }

    fn discover_tessdata(&self, binary_path: Option<&Path>) -> Option<PathBuf> {
        if let Some(ref p) = self.bundled_tessdata {
            if p.is_dir() {
                return Some(p.clone());
            }
        }
        if let Ok(env_dir) = std::env::var("TESSDATA_PREFIX") {
            let p = PathBuf::from(env_dir);
            if p.is_dir() {
                return Some(p);
            }
        }
        if let Some(bin) = binary_path {
            if let Some(parent) = bin.parent() {
                let sibling = parent.join("tessdata");
                if sibling.is_dir() {
                    return Some(sibling);
                }
            }
        }
        None
    }

    fn list_languages(tessdata_dir: &Path) -> Vec<String> {
        let mut langs = Vec::new();
        if let Ok(entries) = std::fs::read_dir(tessdata_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("traineddata") {
                    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                        if matches!(stem, "eng" | "fil") {
                            langs.push(stem.to_string());
                        }
                    }
                }
            }
        }
        langs.sort();
        langs
    }
}

impl OcrEngine for TesseractCliOcr {
    fn availability(&self) -> OcrAvailability {
        let bin = self.discover_binary();
        let tessdata = self.discover_tessdata(bin.as_ref().map(|(p, _)| p.as_path()));
        let available_languages = tessdata
            .as_deref()
            .map(Self::list_languages)
            .unwrap_or_default();

        OcrAvailability {
            engine_available: bin.is_some(),
            engine_source: bin
                .as_ref()
                .map(|(_, src)| (*src).to_string())
                .unwrap_or_else(|| "not-installed".to_string()),
            tessdata_available: tessdata.is_some(),
            available_languages,
            pdf_rasterizer_available: PdftoppmRasterizer::new(None).is_available(),
        }
    }

    fn recognize_image(
        &self,
        image_path: &Path,
        language: &str,
        timeout: Duration,
        cancelled: &AtomicBool,
    ) -> Result<String, OcrError> {
        if cancelled.load(Ordering::SeqCst) {
            return Err(OcrError::Cancelled);
        }

        let safe_lang = validate_ocr_language(language)?;
        let Some((binary, _)) = self.discover_binary() else {
            return Err(OcrError::EngineUnavailable);
        };
        let tessdata = self.discover_tessdata(Some(&binary));

        // Verify required `.traineddata` packs exist if tessdata dir is known.
        if let Some(ref td) = tessdata {
            for part in safe_lang.split('+') {
                let pack = td.join(format!("{part}.traineddata"));
                if !pack.is_file() {
                    return Err(OcrError::LanguageMissing(part.to_string()));
                }
            }
        }

        let mut cmd = Command::new(&binary);
        cmd.arg(image_path)
            .arg("stdout")
            .arg("--oem")
            .arg("1")
            .arg("--psm")
            .arg("3")
            .arg("-l")
            .arg(safe_lang)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        if let Some(ref td) = tessdata {
            cmd.env("TESSDATA_PREFIX", td);
        }

        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let mut child = cmd
            .spawn()
            .map_err(|_| OcrError::ExecutionFailed("spawn failed".to_string()))?;

        // Drain stdout in a bounded thread so the pipe never deadlocks on large outputs.
        let mut stdout_pipe = child
            .stdout
            .take()
            .ok_or_else(|| OcrError::ExecutionFailed("no stdout".to_string()))?;
        let reader_handle = std::thread::spawn(move || {
            let mut buf = Vec::new();
            let mut limited = stdout_pipe.by_ref().take(MAX_OCR_OUTPUT_BYTES as u64);
            let _ = limited.read_to_end(&mut buf);
            buf
        });

        let start = Instant::now();
        let exit_status = loop {
            if cancelled.load(Ordering::SeqCst) {
                let _ = child.kill();
                let _ = child.wait();
                let _ = reader_handle.join();
                return Err(OcrError::Cancelled);
            }
            if start.elapsed() >= timeout {
                let _ = child.kill();
                let _ = child.wait();
                let _ = reader_handle.join();
                return Err(OcrError::TimedOut);
            }
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => std::thread::sleep(Duration::from_millis(25)),
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = reader_handle.join();
                    return Err(OcrError::ExecutionFailed("wait error".to_string()));
                }
            }
        };

        let output_bytes = reader_handle.join().unwrap_or_default();
        if !exit_status.success() {
            return Err(OcrError::ExecutionFailed("non-zero exit".to_string()));
        }

        Ok(String::from_utf8_lossy(&output_bytes).trim().to_string())
    }
}

/// Optional local `pdftoppm` rasterizer for scanned PDF pages (no external service).
#[derive(Debug, Clone)]
pub struct PdftoppmRasterizer {
    bundled_bin: Option<PathBuf>,
}

impl PdftoppmRasterizer {
    pub fn new(bundled_bin: Option<PathBuf>) -> Self {
        Self { bundled_bin }
    }

    fn discover_binary(&self) -> Option<PathBuf> {
        if let Some(ref p) = self.bundled_bin {
            if p.is_file() {
                return Some(p.clone());
            }
        }
        if let Ok(env_path) = std::env::var("PDFTOPPM_PATH") {
            let p = PathBuf::from(env_path);
            if p.is_file() {
                return Some(p);
            }
        }
        if let Ok(path_var) = std::env::var("PATH") {
            let exe = if cfg!(target_os = "windows") {
                "pdftoppm.exe"
            } else {
                "pdftoppm"
            };
            for dir in std::env::split_paths(&path_var) {
                let candidate = dir.join(exe);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        None
    }
}

impl PdfRasterizer for PdftoppmRasterizer {
    fn is_available(&self) -> bool {
        self.discover_binary().is_some()
    }

    fn rasterize_page(
        &self,
        pdf_path: &Path,
        page_number: u32,
        output_png: &Path,
        timeout: Duration,
        cancelled: &AtomicBool,
    ) -> Result<(), OcrError> {
        if cancelled.load(Ordering::SeqCst) {
            return Err(OcrError::Cancelled);
        }
        let Some(binary) = self.discover_binary() else {
            return Err(OcrError::RasterizerUnavailable);
        };

        let prefix = output_png.with_extension("");
        let mut cmd = Command::new(binary);
        cmd.arg("-png")
            .arg("-r")
            .arg("150")
            .arg("-f")
            .arg(page_number.to_string())
            .arg("-l")
            .arg(page_number.to_string())
            .arg("-singlefile")
            .arg(pdf_path)
            .arg(&prefix)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let mut child = cmd
            .spawn()
            .map_err(|_| OcrError::ExecutionFailed("pdftoppm spawn failed".to_string()))?;

        let start = Instant::now();
        let status = loop {
            if cancelled.load(Ordering::SeqCst) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(OcrError::Cancelled);
            }
            if start.elapsed() >= timeout {
                let _ = child.kill();
                let _ = child.wait();
                return Err(OcrError::TimedOut);
            }
            match child.try_wait() {
                Ok(Some(s)) => break s,
                Ok(None) => std::thread::sleep(Duration::from_millis(25)),
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(OcrError::ExecutionFailed(
                        "pdftoppm wait failed".to_string(),
                    ));
                }
            }
        };

        if !status.success() || !output_png.is_file() {
            return Err(OcrError::ExecutionFailed(
                "pdftoppm failed to produce page PNG".to_string(),
            ));
        }
        Ok(())
    }
}

/// Explicitly user-triggered installation of official open-source UB-Mannheim
/// Tesseract OCR (Apache-2.0) on Windows via `winget`. Never called silently.
pub fn install_local_tesseract(engine: &dyn OcrEngine) -> OcrInstallResult {
    let current = engine.availability();
    if current.engine_available {
        return OcrInstallResult {
            installed: true,
            already_installed: true,
            message:
                "Local Tesseract OCR is already installed and ready for offline image reading."
                    .to_string(),
            availability: current,
        };
    }

    #[cfg(target_os = "windows")]
    {
        let mut cmd = Command::new("winget");
        cmd.args([
            "install",
            "--id",
            "UB-Mannheim.TesseractOCR",
            "--exact",
            "--silent",
            "--accept-source-agreements",
            "--accept-package-agreements",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(_) => {
                return OcrInstallResult {
                    installed: false,
                    already_installed: false,
                    message: "Windows Package Manager (winget) is not available on this PC. Install Tesseract OCR manually or continue using filename search."
                        .to_string(),
                    availability: engine.availability(),
                };
            }
        };

        let start = Instant::now();
        let timeout = Duration::from_secs(300);
        let status = loop {
            if start.elapsed() >= timeout {
                let _ = child.kill();
                let _ = child.wait();
                return OcrInstallResult {
                    installed: false,
                    already_installed: false,
                    message: "Tesseract OCR installation timed out. Check your internet connection or try again later."
                        .to_string(),
                    availability: engine.availability(),
                };
            }
            match child.try_wait() {
                Ok(Some(s)) => break s,
                Ok(None) => std::thread::sleep(Duration::from_millis(150)),
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return OcrInstallResult {
                        installed: false,
                        already_installed: false,
                        message: "Could not monitor the Tesseract OCR installer. You can continue using filename search."
                            .to_string(),
                        availability: engine.availability(),
                    };
                }
            }
        };

        let updated = engine.availability();
        if updated.engine_available {
            OcrInstallResult {
                installed: true,
                already_installed: false,
                message: "Local Tesseract OCR installed successfully. Images and screenshots can now be read offline."
                    .to_string(),
                availability: updated,
            }
        } else {
            let reason = if status.success() {
                "Installer finished, but tesseract.exe was not detected yet. Try clicking Re-check or restarting Saan."
            } else {
                "Tesseract OCR installation did not complete (cancelled, offline, or elevation required). Filename search still works."
            };
            OcrInstallResult {
                installed: false,
                already_installed: false,
                message: reason.to_string(),
                availability: updated,
            }
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        OcrInstallResult {
            installed: false,
            already_installed: false,
            message: "Automatic Tesseract installation is currently supported on Windows only."
                .to_string(),
            availability: engine.availability(),
        }
    }
}
