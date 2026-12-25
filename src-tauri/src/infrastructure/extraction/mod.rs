pub mod ocr;

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use image::{ImageReader, Limits};
use quick_xml::events::Event;
use quick_xml::Reader as XmlReader;
use zip::ZipArchive;

use crate::domain::models::{ItemKind, ItemStatus};
use crate::infrastructure::extraction::ocr::{OcrEngine, OcrError, PdfRasterizer};

pub const EXTRACTION_VERSION: i64 = 2;

#[derive(Debug, Clone)]
pub struct ExtractionLimits {
    pub max_file_bytes: u64,
    pub max_extracted_text_bytes: usize,
    pub max_docx_entries: usize,
    pub max_docx_uncompressed_bytes: u64,
    pub max_pdf_pages: usize,
    pub max_pdf_ocr_pages: usize,
    pub max_image_width: u32,
    pub max_image_height: u32,
    pub max_image_pixels: u64,
    pub max_image_alloc_bytes: u64,
    pub ocr_timeout: Duration,
}

impl Default for ExtractionLimits {
    fn default() -> Self {
        Self {
            max_file_bytes: 50 * 1024 * 1024,
            max_extracted_text_bytes: 512 * 1024,
            max_docx_entries: 256,
            max_docx_uncompressed_bytes: 16 * 1024 * 1024,
            max_pdf_pages: 200,
            max_pdf_ocr_pages: 20,
            max_image_width: 12_000,
            max_image_height: 12_000,
            max_image_pixels: 50_000_000,
            max_image_alloc_bytes: 128 * 1024 * 1024,
            ocr_timeout: Duration::from_secs(20),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractionWarning {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct ExtractionResult {
    pub status: ItemStatus,
    pub extracted_text: String,
    pub warnings: Vec<ExtractionWarning>,
    pub safe_error_code: Option<String>,
    pub status_note: Option<String>,
    pub pages_processed: Option<u32>,
    pub ocr_used: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetectedFormat {
    Png,
    Jpeg,
    Pdf,
    ZipDocx,
    PlainText,
    Unknown,
}

pub fn detect_format_from_header(header: &[u8]) -> DetectedFormat {
    if header.len() >= 8 && header[..8] == [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A] {
        return DetectedFormat::Png;
    }
    if header.len() >= 3 && header[..3] == [0xFF, 0xD8, 0xFF] {
        return DetectedFormat::Jpeg;
    }
    if header.len() >= 5 && &header[..5] == b"%PDF-" {
        return DetectedFormat::Pdf;
    }
    if header.len() >= 4 && &header[..4] == b"PK\x03\x04" {
        return DetectedFormat::ZipDocx;
    }
    if !header.contains(&0u8) {
        return DetectedFormat::PlainText;
    }
    DetectedFormat::Unknown
}

fn clamp_text_utf8(input: &str, max_bytes: usize) -> (String, bool) {
    if input.len() <= max_bytes {
        return (input.to_string(), false);
    }
    let mut end = max_bytes;
    while end > 0 && !input.is_char_boundary(end) {
        end -= 1;
    }
    (input[..end].to_string(), true)
}

fn cancelled_result() -> ExtractionResult {
    ExtractionResult {
        status: ItemStatus::Cancelled,
        extracted_text: String::new(),
        warnings: Vec::new(),
        safe_error_code: None,
        status_note: Some("Cancelled before extraction finished.".to_string()),
        pages_processed: None,
        ocr_used: false,
    }
}

pub struct ContentExtractor {
    ocr: Arc<dyn OcrEngine>,
    rasterizer: Arc<dyn PdfRasterizer>,
    limits: ExtractionLimits,
}

impl ContentExtractor {
    pub fn new(
        ocr: Arc<dyn OcrEngine>,
        rasterizer: Arc<dyn PdfRasterizer>,
        limits: ExtractionLimits,
    ) -> Self {
        Self {
            ocr,
            rasterizer,
            limits,
        }
    }

    pub fn ocr_engine(&self) -> &Arc<dyn OcrEngine> {
        &self.ocr
    }

    pub fn extract(
        &self,
        kind: ItemKind,
        managed_path: &Path,
        ocr_language: &str,
        staging_dir: &Path,
        cancelled: &AtomicBool,
    ) -> ExtractionResult {
        if cancelled.load(Ordering::SeqCst) {
            return cancelled_result();
        }

        let meta = match std::fs::metadata(managed_path) {
            Ok(m) => m,
            Err(_) => {
                return ExtractionResult {
                    status: ItemStatus::Failed,
                    extracted_text: String::new(),
                    warnings: Vec::new(),
                    safe_error_code: Some("MANAGED_FILE_UNREADABLE".to_string()),
                    status_note: Some(
                        "Managed file could not be read. Still searchable by filename.".to_string(),
                    ),
                    pages_processed: None,
                    ocr_used: false,
                };
            }
        };

        if meta.len() > self.limits.max_file_bytes {
            return ExtractionResult {
                status: ItemStatus::Failed,
                extracted_text: String::new(),
                warnings: Vec::new(),
                safe_error_code: Some("FILE_SIZE_LIMIT_EXCEEDED".to_string()),
                status_note: Some(
                    "File exceeds extraction size limit. Still searchable by filename.".to_string(),
                ),
                pages_processed: None,
                ocr_used: false,
            };
        }

        match kind {
            ItemKind::Text => self.extract_text_file(managed_path, cancelled),
            ItemKind::Docx => self.extract_docx_file(managed_path, cancelled),
            ItemKind::Pdf => {
                self.extract_pdf_file(managed_path, ocr_language, staging_dir, cancelled)
            }
            ItemKind::Image => self.extract_image_file(managed_path, ocr_language, cancelled),
            ItemKind::Note | ItemKind::Url => ExtractionResult {
                status: ItemStatus::Ready,
                extracted_text: String::new(),
                warnings: Vec::new(),
                safe_error_code: None,
                status_note: None,
                pages_processed: None,
                ocr_used: false,
            },
        }
    }

    fn extract_text_file(&self, path: &Path, cancelled: &AtomicBool) -> ExtractionResult {
        if cancelled.load(Ordering::SeqCst) {
            return cancelled_result();
        }
        let Ok(file) = File::open(path) else {
            return ExtractionResult {
                status: ItemStatus::Failed,
                extracted_text: String::new(),
                warnings: Vec::new(),
                safe_error_code: Some("TEXT_READ_FAILED".to_string()),
                status_note: Some(
                    "Could not read text file. Still searchable by filename.".to_string(),
                ),
                pages_processed: None,
                ocr_used: false,
            };
        };

        let mut buf = Vec::new();
        let mut limited = file.take((self.limits.max_extracted_text_bytes + 1) as u64);
        if limited.read_to_end(&mut buf).is_err() {
            return ExtractionResult {
                status: ItemStatus::Failed,
                extracted_text: String::new(),
                warnings: Vec::new(),
                safe_error_code: Some("TEXT_READ_FAILED".to_string()),
                status_note: Some(
                    "Could not read text file. Still searchable by filename.".to_string(),
                ),
                pages_processed: None,
                ocr_used: false,
            };
        }

        let truncated = buf.len() > self.limits.max_extracted_text_bytes;
        if truncated {
            buf.truncate(self.limits.max_extracted_text_bytes);
        }

        if buf.contains(&0u8) {
            return ExtractionResult {
                status: ItemStatus::Failed,
                extracted_text: String::new(),
                warnings: Vec::new(),
                safe_error_code: Some("INVALID_TEXT_ENCODING".to_string()),
                status_note: Some(
                    "File appears to contain binary data rather than plain text. Searchable by filename."
                        .to_string(),
                ),
                pages_processed: None,
                ocr_used: false,
            };
        }

        // Strip UTF-8 BOM if present.
        let slice = buf.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&buf);

        match std::str::from_utf8(slice) {
            Ok(text) => {
                let (clamped, _) =
                    clamp_text_utf8(text.trim(), self.limits.max_extracted_text_bytes);
                ExtractionResult {
                    status: if truncated {
                        ItemStatus::Partial
                    } else {
                        ItemStatus::Ready
                    },
                    extracted_text: clamped,
                    warnings: if truncated {
                        vec![ExtractionWarning {
                            code: "TEXT_TRUNCATED".to_string(),
                            message: "Large text file indexed up to 512 KB limit.".to_string(),
                        }]
                    } else {
                        Vec::new()
                    },
                    safe_error_code: None,
                    status_note: if truncated {
                        Some("Large text file indexed up to 512 KB limit.".to_string())
                    } else {
                        None
                    },
                    pages_processed: None,
                    ocr_used: false,
                }
            }
            Err(_) => {
                let lossy = String::from_utf8_lossy(slice).trim().to_string();
                ExtractionResult {
                    status: ItemStatus::Partial,
                    extracted_text: lossy,
                    warnings: vec![ExtractionWarning {
                        code: "UNSUPPORTED_TEXT_ENCODING".to_string(),
                        message: "Non-UTF-8 characters were replaced; original file unchanged."
                            .to_string(),
                    }],
                    safe_error_code: Some("UNSUPPORTED_TEXT_ENCODING".to_string()),
                    status_note: Some(
                        "Unsupported text encoding detected; partial text recovered. Original unchanged."
                            .to_string(),
                    ),
                    pages_processed: None,
                    ocr_used: false,
                }
            }
        }
    }

    fn extract_docx_file(&self, path: &Path, cancelled: &AtomicBool) -> ExtractionResult {
        if cancelled.load(Ordering::SeqCst) {
            return cancelled_result();
        }
        let Ok(file) = File::open(path) else {
            return ExtractionResult {
                status: ItemStatus::Failed,
                extracted_text: String::new(),
                warnings: Vec::new(),
                safe_error_code: Some("DOCX_READ_FAILED".to_string()),
                status_note: Some(
                    "Could not open DOCX file. Still searchable by filename.".to_string(),
                ),
                pages_processed: None,
                ocr_used: false,
            };
        };

        let mut archive = match ZipArchive::new(BufReader::new(file)) {
            Ok(a) => a,
            Err(_) => {
                return ExtractionResult {
                    status: ItemStatus::Failed,
                    extracted_text: String::new(),
                    warnings: Vec::new(),
                    safe_error_code: Some("INVALID_DOCX_ARCHIVE".to_string()),
                    status_note: Some(
                        "Malformed or corrupted DOCX archive. Still searchable by filename."
                            .to_string(),
                    ),
                    pages_processed: None,
                    ocr_used: false,
                };
            }
        };

        if archive.len() > self.limits.max_docx_entries {
            return ExtractionResult {
                status: ItemStatus::Failed,
                extracted_text: String::new(),
                warnings: Vec::new(),
                safe_error_code: Some("DOCX_ENTRY_LIMIT_EXCEEDED".to_string()),
                status_note: Some(
                    "DOCX archive exceeds safe entry limit. Still searchable by filename."
                        .to_string(),
                ),
                pages_processed: None,
                ocr_used: false,
            };
        }

        // Validate entry paths (no zip-slip traversal) and collect Word XML parts.
        let mut xml_parts = Vec::new();
        let mut declared_uncompressed: u64 = 0;

        for idx in 0..archive.len() {
            if cancelled.load(Ordering::SeqCst) {
                return cancelled_result();
            }
            let Ok(entry) = archive.by_index(idx) else {
                return ExtractionResult {
                    status: ItemStatus::Failed,
                    extracted_text: String::new(),
                    warnings: Vec::new(),
                    safe_error_code: Some("INVALID_DOCX_ARCHIVE".to_string()),
                    status_note: Some(
                        "Corrupted DOCX entry. Still searchable by filename.".to_string(),
                    ),
                    pages_processed: None,
                    ocr_used: false,
                };
            };

            let Ok(name_cow) = entry.name() else {
                return ExtractionResult {
                    status: ItemStatus::Failed,
                    extracted_text: String::new(),
                    warnings: Vec::new(),
                    safe_error_code: Some("INVALID_DOCX_ARCHIVE".to_string()),
                    status_note: Some(
                        "DOCX contains unreadable entry filename. Still searchable by filename."
                            .to_string(),
                    ),
                    pages_processed: None,
                    ocr_used: false,
                };
            };
            let name = name_cow.into_owned();
            if name.contains("..")
                || name.starts_with('/')
                || name.starts_with('\\')
                || name.contains(':')
            {
                return ExtractionResult {
                    status: ItemStatus::Failed,
                    extracted_text: String::new(),
                    warnings: Vec::new(),
                    safe_error_code: Some("DOCX_UNSAFE_ARCHIVE_PATH".to_string()),
                    status_note: Some(
                        "DOCX archive rejected due to unsafe internal path. Still searchable by filename."
                            .to_string(),
                    ),
                    pages_processed: None,
                    ocr_used: false,
                };
            }

            declared_uncompressed = declared_uncompressed.saturating_add(entry.size());
            if declared_uncompressed > self.limits.max_docx_uncompressed_bytes {
                return ExtractionResult {
                    status: ItemStatus::Failed,
                    extracted_text: String::new(),
                    warnings: Vec::new(),
                    safe_error_code: Some("DOCX_SIZE_LIMIT_EXCEEDED".to_string()),
                    status_note: Some(
                        "DOCX uncompressed content exceeds safe size limit. Still searchable by filename."
                            .to_string(),
                    ),
                    pages_processed: None,
                    ocr_used: false,
                };
            }

            if name == "word/document.xml"
                || (name.starts_with("word/header") && name.ends_with(".xml"))
                || (name.starts_with("word/footer") && name.ends_with(".xml"))
            {
                xml_parts.push(name);
            }
        }

        if xml_parts.is_empty() {
            return ExtractionResult {
                status: ItemStatus::Failed,
                extracted_text: String::new(),
                warnings: Vec::new(),
                safe_error_code: Some("DOCX_MISSING_DOCUMENT_XML".to_string()),
                status_note: Some(
                    "Archive does not contain a readable Word document body. Searchable by filename."
                        .to_string(),
                ),
                pages_processed: None,
                ocr_used: false,
            };
        }

        // Put `word/document.xml` first for deterministic ordering.
        xml_parts.sort_by(|a, b| {
            let a_main = a == "word/document.xml";
            let b_main = b == "word/document.xml";
            b_main.cmp(&a_main).then_with(|| a.cmp(b))
        });

        let mut total_bytes_read: u64 = 0;
        let mut combined_text = String::new();

        for part_name in xml_parts {
            if cancelled.load(Ordering::SeqCst) {
                return cancelled_result();
            }
            let Ok(entry) = archive.by_name(&part_name) else {
                continue;
            };
            let remaining = self
                .limits
                .max_docx_uncompressed_bytes
                .saturating_sub(total_bytes_read);
            let mut xml_bytes = Vec::new();
            if entry
                .take(remaining.saturating_add(1))
                .read_to_end(&mut xml_bytes)
                .is_err()
            {
                return ExtractionResult {
                    status: ItemStatus::Failed,
                    extracted_text: String::new(),
                    warnings: Vec::new(),
                    safe_error_code: Some("DOCX_XML_READ_FAILED".to_string()),
                    status_note: Some(
                        "Could not decompress DOCX XML. Still searchable by filename.".to_string(),
                    ),
                    pages_processed: None,
                    ocr_used: false,
                };
            }
            total_bytes_read = total_bytes_read.saturating_add(xml_bytes.len() as u64);
            if total_bytes_read > self.limits.max_docx_uncompressed_bytes {
                return ExtractionResult {
                    status: ItemStatus::Failed,
                    extracted_text: String::new(),
                    warnings: Vec::new(),
                    safe_error_code: Some("DOCX_SIZE_LIMIT_EXCEEDED".to_string()),
                    status_note: Some(
                        "DOCX uncompressed content exceeds safe size limit. Still searchable by filename."
                            .to_string(),
                    ),
                    pages_processed: None,
                    ocr_used: false,
                };
            }

            match parse_wordprocessingml_text(&xml_bytes) {
                Ok(part_text) => {
                    if !part_text.is_empty() {
                        if !combined_text.is_empty() {
                            combined_text.push('\n');
                        }
                        combined_text.push_str(&part_text);
                    }
                }
                Err(_) => {
                    return ExtractionResult {
                        status: ItemStatus::Failed,
                        extracted_text: String::new(),
                        warnings: Vec::new(),
                        safe_error_code: Some("DOCX_XML_MALFORMED".to_string()),
                        status_note: Some(
                            "Malformed DOCX XML content. Still searchable by filename.".to_string(),
                        ),
                        pages_processed: None,
                        ocr_used: false,
                    };
                }
            }
        }

        let (clamped, truncated) =
            clamp_text_utf8(combined_text.trim(), self.limits.max_extracted_text_bytes);
        ExtractionResult {
            status: if truncated {
                ItemStatus::Partial
            } else {
                ItemStatus::Ready
            },
            extracted_text: clamped,
            warnings: if truncated {
                vec![ExtractionWarning {
                    code: "TEXT_TRUNCATED".to_string(),
                    message: "Extracted DOCX text truncated at 512 KB limit.".to_string(),
                }]
            } else {
                Vec::new()
            },
            safe_error_code: None,
            status_note: if truncated {
                Some("Extracted DOCX text truncated at 512 KB limit.".to_string())
            } else {
                None
            },
            pages_processed: None,
            ocr_used: false,
        }
    }

    fn extract_pdf_file(
        &self,
        path: &Path,
        ocr_language: &str,
        staging_dir: &Path,
        cancelled: &AtomicBool,
    ) -> ExtractionResult {
        if cancelled.load(Ordering::SeqCst) {
            return cancelled_result();
        }

        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(_) => {
                return ExtractionResult {
                    status: ItemStatus::Failed,
                    extracted_text: String::new(),
                    warnings: Vec::new(),
                    safe_error_code: Some("PDF_READ_FAILED".to_string()),
                    status_note: Some(
                        "Could not read PDF file. Still searchable by filename.".to_string(),
                    ),
                    pages_processed: None,
                    ocr_used: false,
                };
            }
        };

        if detect_format_from_header(&bytes) != DetectedFormat::Pdf {
            return ExtractionResult {
                status: ItemStatus::Failed,
                extracted_text: String::new(),
                warnings: Vec::new(),
                safe_error_code: Some("INVALID_FILE_SIGNATURE".to_string()),
                status_note: Some(
                    "File header is not a valid PDF. Still searchable by filename.".to_string(),
                ),
                pages_processed: None,
                ocr_used: false,
            };
        }

        let doc = match lopdf::Document::load_mem(&bytes) {
            Ok(d) => d,
            Err(_) => {
                return ExtractionResult {
                    status: ItemStatus::Failed,
                    extracted_text: String::new(),
                    warnings: Vec::new(),
                    safe_error_code: Some("PDF_MALFORMED".to_string()),
                    status_note: Some(
                        "Malformed or unsupported PDF structure. Still searchable by filename."
                            .to_string(),
                    ),
                    pages_processed: None,
                    ocr_used: false,
                };
            }
        };

        // Never attempt to bypass password protection.
        if doc.is_encrypted() {
            return ExtractionResult {
                status: ItemStatus::Failed,
                extracted_text: String::new(),
                warnings: Vec::new(),
                safe_error_code: Some("PDF_PASSWORD_PROTECTED".to_string()),
                status_note: Some(
                    "Password-protected PDF cannot be read automatically. Still searchable by filename."
                        .to_string(),
                ),
                pages_processed: None,
                ocr_used: false,
            };
        }

        let pages = doc.get_pages();
        let mut page_numbers: Vec<u32> = pages.keys().copied().collect();
        page_numbers.sort_unstable();

        let total_pages = page_numbers.len();
        let page_limit_hit = total_pages > self.limits.max_pdf_pages;
        page_numbers.truncate(self.limits.max_pdf_pages);

        let mut combined_text = String::new();
        let mut scanned_pages: Vec<u32> = Vec::new();
        let mut warnings = Vec::new();
        let mut ocr_used = false;
        let mut ocr_error: Option<OcrError> = None;

        for &page_num in &page_numbers {
            if cancelled.load(Ordering::SeqCst) {
                return cancelled_result();
            }
            let raw_page_text = doc.extract_text(&[page_num]).unwrap_or_default();
            let trimmed = raw_page_text.trim();
            let non_ws_chars = trimmed.chars().filter(|c| !c.is_whitespace()).count();
            if non_ws_chars >= 15 {
                if !combined_text.is_empty() {
                    combined_text.push('\n');
                }
                combined_text.push_str(trimmed);
            } else {
                if !trimmed.is_empty() {
                    if !combined_text.is_empty() {
                        combined_text.push('\n');
                    }
                    combined_text.push_str(trimmed);
                }
                scanned_pages.push(page_num);
            }
        }

        // Scanned PDF fallback: rasterize + local OCR up to `max_pdf_ocr_pages`.
        if !scanned_pages.is_empty() {
            let ocr_cap_hit = scanned_pages.len() > self.limits.max_pdf_ocr_pages;
            let pages_to_ocr: Vec<u32> = scanned_pages
                .iter()
                .copied()
                .take(self.limits.max_pdf_ocr_pages)
                .collect();

            if !self.rasterizer.is_available() {
                ocr_error = Some(OcrError::RasterizerUnavailable);
                warnings.push(ExtractionWarning {
                    code: OcrError::RasterizerUnavailable.safe_code().to_string(),
                    message: OcrError::RasterizerUnavailable.user_message(),
                });
            } else {
                for page_num in pages_to_ocr {
                    if cancelled.load(Ordering::SeqCst) {
                        return cancelled_result();
                    }
                    let temp_png = staging_dir.join(format!(
                        "pdf_ocr_{}_{}.png",
                        uuid::Uuid::new_v4(),
                        page_num
                    ));
                    let raster_res = self.rasterizer.rasterize_page(
                        path,
                        page_num,
                        &temp_png,
                        self.limits.ocr_timeout,
                        cancelled,
                    );
                    match raster_res {
                        Ok(()) => {
                            let ocr_res = self.ocr.recognize_image(
                                &temp_png,
                                ocr_language,
                                self.limits.ocr_timeout,
                                cancelled,
                            );
                            let _ = std::fs::remove_file(&temp_png);
                            match ocr_res {
                                Ok(page_ocr_text) => {
                                    ocr_used = true;
                                    if !page_ocr_text.trim().is_empty() {
                                        if !combined_text.is_empty() {
                                            combined_text.push('\n');
                                        }
                                        combined_text.push_str(page_ocr_text.trim());
                                    }
                                }
                                Err(OcrError::Cancelled) => return cancelled_result(),
                                Err(err) => {
                                    ocr_error = Some(err.clone());
                                    warnings.push(ExtractionWarning {
                                        code: err.safe_code().to_string(),
                                        message: err.user_message(),
                                    });
                                    break;
                                }
                            }
                        }
                        Err(OcrError::Cancelled) => {
                            let _ = std::fs::remove_file(&temp_png);
                            return cancelled_result();
                        }
                        Err(err) => {
                            let _ = std::fs::remove_file(&temp_png);
                            ocr_error = Some(err.clone());
                            warnings.push(ExtractionWarning {
                                code: err.safe_code().to_string(),
                                message: err.user_message(),
                            });
                            break;
                        }
                    }
                }
            }

            if ocr_cap_hit {
                warnings.push(ExtractionWarning {
                    code: "PDF_OCR_PAGE_LIMIT".to_string(),
                    message: format!(
                        "Scanned PDF OCR capped at {} pages.",
                        self.limits.max_pdf_ocr_pages
                    ),
                });
            }
        }

        if page_limit_hit {
            warnings.push(ExtractionWarning {
                code: "PDF_PAGE_LIMIT".to_string(),
                message: format!(
                    "PDF text extraction capped at {} pages.",
                    self.limits.max_pdf_pages
                ),
            });
        }

        let (clamped, truncated) =
            clamp_text_utf8(combined_text.trim(), self.limits.max_extracted_text_bytes);
        if truncated {
            warnings.push(ExtractionWarning {
                code: "TEXT_TRUNCATED".to_string(),
                message: "Extracted PDF text truncated at 512 KB limit.".to_string(),
            });
        }

        let (status, safe_error_code, status_note) = if clamped.is_empty() {
            if let Some(err) = ocr_error {
                (
                    ItemStatus::Failed,
                    Some(err.safe_code().to_string()),
                    Some(err.user_message()),
                )
            } else {
                (
                    ItemStatus::Partial,
                    None,
                    Some(
                        "PDF contains no readable text. Still searchable by filename.".to_string(),
                    ),
                )
            }
        } else if !warnings.is_empty() {
            let note = warnings
                .first()
                .map(|w| w.message.clone())
                .unwrap_or_else(|| "Partial PDF text extracted.".to_string());
            let code = ocr_error.map(|e| e.safe_code().to_string());
            (ItemStatus::Partial, code, Some(note))
        } else {
            (ItemStatus::Ready, None, None)
        };

        ExtractionResult {
            status,
            extracted_text: clamped,
            warnings,
            safe_error_code,
            status_note,
            pages_processed: Some(page_numbers.len() as u32),
            ocr_used,
        }
    }

    fn extract_image_file(
        &self,
        path: &Path,
        ocr_language: &str,
        cancelled: &AtomicBool,
    ) -> ExtractionResult {
        if cancelled.load(Ordering::SeqCst) {
            return cancelled_result();
        }

        // Check signature first.
        let mut header = [0u8; 8];
        let read_n = File::open(path)
            .and_then(|mut f| f.read(&mut header))
            .unwrap_or(0);
        let fmt = detect_format_from_header(&header[..read_n]);
        if !matches!(fmt, DetectedFormat::Png | DetectedFormat::Jpeg) {
            return ExtractionResult {
                status: ItemStatus::Failed,
                extracted_text: String::new(),
                warnings: Vec::new(),
                safe_error_code: Some("INVALID_FILE_SIGNATURE".to_string()),
                status_note: Some(
                    "Image header is not a valid PNG or JPEG. Still searchable by filename."
                        .to_string(),
                ),
                pages_processed: None,
                ocr_used: false,
            };
        }

        // Validate dimensions & pixel limits safely before decoding or spawning OCR.
        let mut reader = match ImageReader::open(path) {
            Ok(r) => r,
            Err(_) => {
                return ExtractionResult {
                    status: ItemStatus::Failed,
                    extracted_text: String::new(),
                    warnings: Vec::new(),
                    safe_error_code: Some("IMAGE_READ_FAILED".to_string()),
                    status_note: Some(
                        "Could not open image file. Still searchable by filename.".to_string(),
                    ),
                    pages_processed: None,
                    ocr_used: false,
                };
            }
        };

        let mut img_limits = Limits::default();
        img_limits.max_image_width = Some(self.limits.max_image_width);
        img_limits.max_image_height = Some(self.limits.max_image_height);
        img_limits.max_alloc = Some(self.limits.max_image_alloc_bytes);
        reader.limits(img_limits);

        let (width, height) = match reader.into_dimensions() {
            Ok(dims) => dims,
            Err(_) => {
                return ExtractionResult {
                    status: ItemStatus::Failed,
                    extracted_text: String::new(),
                    warnings: Vec::new(),
                    safe_error_code: Some("IMAGE_MALFORMED_OR_OVERSIZED".to_string()),
                    status_note: Some(
                        "Image is corrupted or exceeds safe dimension limits. Searchable by filename."
                            .to_string(),
                    ),
                    pages_processed: None,
                    ocr_used: false,
                };
            }
        };

        let pixels = u64::from(width).saturating_mul(u64::from(height));
        if width == 0
            || height == 0
            || width > self.limits.max_image_width
            || height > self.limits.max_image_height
            || pixels > self.limits.max_image_pixels
        {
            return ExtractionResult {
                status: ItemStatus::Failed,
                extracted_text: String::new(),
                warnings: Vec::new(),
                safe_error_code: Some("IMAGE_PIXEL_LIMIT_EXCEEDED".to_string()),
                status_note: Some(
                    "Image exceeds safe pixel dimensions for local OCR. Still searchable by filename."
                        .to_string(),
                ),
                pages_processed: None,
                ocr_used: false,
            };
        }

        match self
            .ocr
            .recognize_image(path, ocr_language, self.limits.ocr_timeout, cancelled)
        {
            Ok(text) => {
                let (clamped, truncated) =
                    clamp_text_utf8(text.trim(), self.limits.max_extracted_text_bytes);
                if clamped.is_empty() {
                    ExtractionResult {
                        status: ItemStatus::Partial,
                        extracted_text: String::new(),
                        warnings: vec![ExtractionWarning {
                            code: "OCR_NO_TEXT_FOUND".to_string(),
                            message: "No readable text detected in image. Searchable by filename."
                                .to_string(),
                        }],
                        safe_error_code: None,
                        status_note: Some(
                            "No readable text detected in image. Still searchable by filename."
                                .to_string(),
                        ),
                        pages_processed: Some(1),
                        ocr_used: true,
                    }
                } else {
                    ExtractionResult {
                        status: if truncated {
                            ItemStatus::Partial
                        } else {
                            ItemStatus::Ready
                        },
                        extracted_text: clamped,
                        warnings: Vec::new(),
                        safe_error_code: None,
                        status_note: if truncated {
                            Some("OCR text truncated at 512 KB limit.".to_string())
                        } else {
                            None
                        },
                        pages_processed: Some(1),
                        ocr_used: true,
                    }
                }
            }
            Err(OcrError::Cancelled) => cancelled_result(),
            Err(err) => ExtractionResult {
                status: ItemStatus::Failed,
                extracted_text: String::new(),
                warnings: vec![ExtractionWarning {
                    code: err.safe_code().to_string(),
                    message: err.user_message(),
                }],
                safe_error_code: Some(err.safe_code().to_string()),
                status_note: Some(err.user_message()),
                pages_processed: None,
                ocr_used: false,
            },
        }
    }
}

/// Safe bounded WordprocessingML XML parser (no external entities, no macro execution).
fn parse_wordprocessingml_text(xml_bytes: &[u8]) -> Result<String, ()> {
    let mut reader = XmlReader::from_reader(xml_bytes);
    reader.config_mut().trim_text(false);

    let mut out = String::new();
    let mut buf = Vec::new();
    let mut in_text_node = false;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let name = e.local_name();
                if name.as_ref() == "t" {
                    in_text_node = true;
                } else if name.as_ref() == "tab" {
                    out.push(' ');
                }
            }
            Ok(Event::Empty(ref e)) => {
                let name = e.local_name();
                if name.as_ref() == "br" || name.as_ref() == "cr" {
                    out.push('\n');
                } else if name.as_ref() == "tab" {
                    out.push(' ');
                }
            }
            Ok(Event::End(ref e)) => {
                let name = e.local_name();
                if name.as_ref() == "t" {
                    in_text_node = false;
                } else if name.as_ref() == "p" && !out.ends_with('\n') && !out.is_empty() {
                    out.push('\n');
                }
            }
            Ok(Event::Text(ref e)) => {
                if in_text_node {
                    let decoded: &str = e.as_ref();
                    let unescaped = quick_xml::escape::unescape(decoded)
                        .map(|c| c.into_owned())
                        .unwrap_or_else(|_| decoded.to_owned());
                    out.push_str(&unescaped);
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => return Err(()),
            _ => {}
        }
        buf.clear();
    }

    Ok(out.trim().to_string())
}
