//! 文件类型识别（§3.4 Classifier）：目录 + 扩展名 → 粗分类 + 常见 MIME。
//!
//! 只做命名规则级别的识别（不读文件内容、不依赖 magic-number），
//! 分类结果写入 `file_entries.file_type`，供后续规则/分析使用。

use std::path::Path;

/// 与 `file_entries.file_type` 一一对应的粗分类。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Directory,
    Video,
    Audio,
    Image,
    Archive,
    Installer,
    Document,
    Code,
    Database,
    Log,
    Config,
    Font,
    /// 有扩展名但不在表内。
    File,
    /// 无扩展名。
    Other,
}

impl FileKind {
    pub fn as_str(self) -> &'static str {
        match self {
            FileKind::Directory => "directory",
            FileKind::Video => "video",
            FileKind::Audio => "audio",
            FileKind::Image => "image",
            FileKind::Archive => "archive",
            FileKind::Installer => "installer",
            FileKind::Document => "document",
            FileKind::Code => "code",
            FileKind::Database => "database",
            FileKind::Log => "log",
            FileKind::Config => "config",
            FileKind::Font => "font",
            FileKind::File => "file",
            FileKind::Other => "other",
        }
    }
}

/// (扩展名集合, 分类, 常见 MIME)。MIME 只给最常用的，其余留空。
const TABLE: &[(&[&str], FileKind, Option<&str>)] = &[
    (
        &["mp4", "m4v", "mov", "3gp"],
        FileKind::Video,
        Some("video/mp4"),
    ),
    (
        &["mkv", "avi", "webm", "flv", "wmv", "mpg", "mpeg"],
        FileKind::Video,
        None,
    ),
    (&["mp3"], FileKind::Audio, Some("audio/mpeg")),
    (&["wav"], FileKind::Audio, Some("audio/wav")),
    (
        &["flac", "aac", "ogg", "m4a", "aiff"],
        FileKind::Audio,
        None,
    ),
    (&["jpg", "jpeg"], FileKind::Image, Some("image/jpeg")),
    (&["png"], FileKind::Image, Some("image/png")),
    (
        &[
            "gif", "webp", "heic", "heif", "bmp", "tiff", "tif", "svg", "ico",
        ],
        FileKind::Image,
        None,
    ),
    (&["zip"], FileKind::Archive, Some("application/zip")),
    (
        &["tar", "gz", "tgz", "bz2", "xz", "zst", "7z", "rar"],
        FileKind::Archive,
        None,
    ),
    (
        &["dmg"],
        FileKind::Installer,
        Some("application/x-apple-diskimage"),
    ),
    (
        &["pkg", "exe", "msi", "apk", "deb", "rpm", "appimage"],
        FileKind::Installer,
        None,
    ),
    (&["pdf"], FileKind::Document, Some("application/pdf")),
    (&["txt", "md"], FileKind::Document, Some("text/plain")),
    (
        &[
            "doc", "docx", "xls", "xlsx", "ppt", "pptx", "rtf", "epub", "csv",
        ],
        FileKind::Document,
        None,
    ),
    (
        &[
            "rs", "go", "py", "js", "ts", "tsx", "jsx", "c", "h", "cpp", "hpp", "cc", "java",
            "swift", "kt", "rb", "php", "sh", "dart",
        ],
        FileKind::Code,
        None,
    ),
    (&["db", "sqlite", "sqlite3"], FileKind::Database, None),
    (&["sql"], FileKind::Database, Some("application/sql")),
    (&["log"], FileKind::Log, Some("text/plain")),
    (
        &["json", "yaml", "yml", "toml", "xml", "ini"],
        FileKind::Config,
        None,
    ),
    (&["ttf", "otf", "woff", "woff2"], FileKind::Font, None),
];

/// 按路径识别类型。`is_dir` 为真直接返回 [`FileKind::Directory`]。
pub fn classify(path: &Path, is_dir: bool) -> (FileKind, Option<&'static str>) {
    if is_dir {
        return (FileKind::Directory, None);
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    // *.tar.* 双扩展名（tar.gz / tar.xz …）统一按压缩包处理。
    if name.contains(".tar.") {
        return (FileKind::Archive, None);
    }
    let Some(ext) = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
    else {
        return (FileKind::Other, None);
    };
    for (exts, kind, mime) in TABLE {
        if exts.contains(&ext.as_str()) {
            return (*kind, *mime);
        }
    }
    (FileKind::File, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn kind_of(p: &str) -> &'static str {
        classify(Path::new(p), false).0.as_str()
    }

    #[test]
    fn common_extensions_map_to_kinds() {
        assert_eq!(kind_of("a/b/movie.MP4"), "video");
        assert_eq!(kind_of("song.mp3"), "audio");
        assert_eq!(kind_of("ph.JPG"), "image");
        assert_eq!(kind_of("notes.pdf"), "document");
        assert_eq!(kind_of("main.rs"), "code");
        assert_eq!(kind_of("app.db"), "database");
        assert_eq!(kind_of("app.log"), "log");
        assert_eq!(kind_of("conf.yaml"), "config");
        assert_eq!(kind_of("setup.dmg"), "installer");
        assert_eq!(kind_of("lib.ttf"), "font");
    }

    #[test]
    fn double_extension_and_fallbacks() {
        assert_eq!(kind_of("pkg.tar.zst"), "archive");
        assert_eq!(kind_of("backup.gz"), "archive");
        assert_eq!(kind_of("weird.qwerty"), "file", "未知扩展名 → file");
        assert_eq!(kind_of("LICENSE"), "other", "无扩展名 → other");
    }

    #[test]
    fn directory_shortcut_and_mime() {
        assert_eq!(classify(Path::new("x/y"), true).0, FileKind::Directory);
        assert_eq!(
            classify(Path::new("x/photo.jpeg"), false).1,
            Some("image/jpeg")
        );
        assert_eq!(classify(Path::new("x/mystery"), false).1, None);
    }
}
