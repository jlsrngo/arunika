use gpui_kit::assets::IconName as AssetIcon;
use gpui_kit::component::Icon;
use gpui_kit::{AssetSource, Hsla, Pixels, Result, SharedString, Styled as _, Svg, rgb, svg};
use std::borrow::Cow;
use std::path::Path;

pub const ARUNIKA_LOGO_PATH: &str = "icons/arunika-logo.svg";
pub const WIFI_ICON_PATH: &str = "icons/wifi.svg";
pub const HISTORY_ICON_PATH: &str = "icons/history.svg";
pub const MESSAGE_SQUARE_ICON_PATH: &str = "icons/message-square.svg";
pub const KANBAN_ICON_PATH: &str = "icons/kanban.svg";
pub const COPY_THIN_ICON_PATH: &str = "icons/copy-thin.svg";

const ARUNIKA_LOGO_SVG: &[u8] = include_bytes!("../assets/arunika-logo.svg");
const WIFI_ICON_SVG: &[u8] = include_bytes!("../assets/wifi.svg");
const HISTORY_ICON_SVG: &[u8] = include_bytes!("../assets/history.svg");
const MESSAGE_SQUARE_ICON_SVG: &[u8] = include_bytes!("../assets/message-square.svg");
const KANBAN_ICON_SVG: &[u8] = include_bytes!("../assets/kanban.svg");
const COPY_THIN_ICON_SVG: &[u8] = include_bytes!("../assets/copy-thin.svg");

gpui_kit::assets::icon_assets!(
    ExtraLucideAssets,
    [
        Scissors,
        ClipboardPaste,
        Save,
        FileSearch,
        FolderSearch,
        Presentation,
        Table2,
        FileType,
        Braces,
        FilePen,
        FileCog,
        FileTerminal,
        FileImage,
        FileVideoCamera,
        FileMusic,
        FileArchive,
        FileLock,
        FileKey,
        Database,
        LogOut,
        CheckCheck,
        FolderX,
        MessageSquarePlus,
        BookOpenCheck,
        FileCode,
        Clock,
        Trash,
        Maximize2,
        MessageSquare,
        Kanban,
        Wifi,
        WifiOff,
        Minimize2,
        Paperclip,
        FolderPlus,
        FilePlus,
        Pencil,
        GitFork,
        Sparkles,
        GitPullRequest,
        Terminal,
        GripVertical,
        KeyRound,
        Lock,
        SlidersHorizontal,
        User,
        Globe,
        Copy,
        ExternalLink,
        Brain,
        Flame
    ]
);

#[derive(Clone, Copy, Debug, Default)]
pub struct ArunikaAssets;

impl AssetSource for ArunikaAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match path {
            ARUNIKA_LOGO_PATH => Ok(Some(Cow::Borrowed(ARUNIKA_LOGO_SVG))),
            WIFI_ICON_PATH => Ok(Some(Cow::Borrowed(WIFI_ICON_SVG))),
            HISTORY_ICON_PATH => Ok(Some(Cow::Borrowed(HISTORY_ICON_SVG))),
            MESSAGE_SQUARE_ICON_PATH => Ok(Some(Cow::Borrowed(MESSAGE_SQUARE_ICON_SVG))),
            KANBAN_ICON_PATH => Ok(Some(Cow::Borrowed(KANBAN_ICON_SVG))),
            COPY_THIN_ICON_PATH => Ok(Some(Cow::Borrowed(COPY_THIN_ICON_SVG))),
            _ => {
                if let Some(bytes) = ExtraLucideAssets.load(path)? {
                    return Ok(Some(bytes));
                }
                gpui_kit::assets::Assets.load(path)
            }
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut items = gpui_kit::assets::Assets.list(path)?;
        for extra in [
            ARUNIKA_LOGO_PATH,
            WIFI_ICON_PATH,
            HISTORY_ICON_PATH,
            MESSAGE_SQUARE_ICON_PATH,
            KANBAN_ICON_PATH,
            COPY_THIN_ICON_PATH,
        ] {
            if extra.starts_with(path) {
                items.push(extra.into());
            }
        }
        items.extend(ExtraLucideAssets.list(path)?);
        Ok(items)
    }
}

pub fn arunika_logo(size: Pixels) -> Svg {
    svg().path(ARUNIKA_LOGO_PATH).flex_shrink_0().size(size)
}

pub fn wifi_icon(size: Pixels) -> Svg {
    svg().path(WIFI_ICON_PATH).flex_shrink_0().size(size)
}

pub fn history_icon(size: Pixels) -> Svg {
    svg().path(HISTORY_ICON_PATH).flex_shrink_0().size(size)
}

pub fn message_square_icon(size: Pixels) -> Svg {
    svg().path(MESSAGE_SQUARE_ICON_PATH).flex_shrink_0().size(size)
}

pub fn kanban_icon(size: Pixels) -> Svg {
    svg().path(KANBAN_ICON_PATH).flex_shrink_0().size(size)
}

pub fn copy_thin_icon(size: Pixels) -> Svg {
    svg().path(COPY_THIN_ICON_PATH).flex_shrink_0().size(size)
}

pub const FOLDER_ICON_COLOR: u32 = 0xe5b567;

pub fn file_icon_spec(name: &str, ext: &str) -> (AssetIcon, Option<u32>) {
    let lower_name = Path::new(name)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(name)
        .to_ascii_lowercase();

    if matches!(
        lower_name.as_str(),
        "cargo.lock" | "package-lock.json" | "pnpm-lock.yaml" | "yarn.lock" | "bun.lockb" | "bun.lock"
    ) {
        return (AssetIcon::FileLock, Some(0xf59e0b));
    }
    if lower_name == ".env" || lower_name.starts_with(".env.") {
        return (AssetIcon::FileCog, Some(0xa855f7));
    }
    if matches!(
        lower_name.as_str(),
        ".gitignore" | ".gitattributes" | ".dockerignore" | ".editorconfig"
    ) {
        return (AssetIcon::FileCog, Some(0x94a3b8));
    }

    let trimmed_ext = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    let derived_ext = if trimmed_ext.is_empty() {
        Path::new(&lower_name)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
    } else {
        trimmed_ext
    };

    match derived_ext.as_str() {
        "xlsx" | "xls" | "xlsm" | "xlsb" | "ods" | "csv" | "tsv" | "numbers" => {
            (AssetIcon::Table2, Some(0x22c55e))
        }
        "docx" | "doc" | "odt" | "rtf" => (AssetIcon::FilePen, Some(0x3b82f6)),
        "pptx" | "ppt" | "odp" => (AssetIcon::Presentation, Some(0xf97316)),
        "pdf" => (AssetIcon::FileType, Some(0xef4444)),
        "md" | "mdx" | "epub" => (AssetIcon::BookOpen, Some(0x38bdf8)),
        "json" | "jsonc" | "json5" | "jsonl" | "ndjson" | "geojson" => {
            (AssetIcon::Braces, Some(0xeab308))
        }
        "toml" | "yaml" | "yml" | "ini" | "conf" | "cfg" | "env" => {
            (AssetIcon::FileCog, Some(0xa855f7))
        }
        "xml" => (AssetIcon::FileCode, Some(0xf97316)),
        "rs" => (AssetIcon::FileCode, Some(0xea580c)),
        "ts" | "tsx" | "mts" | "cts" => (AssetIcon::FileCode, Some(0x3178c6)),
        "js" | "jsx" | "mjs" | "cjs" => (AssetIcon::FileCode, Some(0xfacc15)),
        "py" | "pyw" => (AssetIcon::FileCode, Some(0x3b82f6)),
        "go" => (AssetIcon::FileCode, Some(0x06b6d4)),
        "html" | "htm" => (AssetIcon::FileCode, Some(0xf97316)),
        "css" | "scss" | "sass" | "less" => (AssetIcon::FileCode, Some(0xa855f7)),
        "sql" => (AssetIcon::FileCode, Some(0x14b8a6)),
        "c" | "h" | "cpp" | "cc" | "hpp" | "java" | "kt" | "cs" | "rb" | "php" | "swift"
        | "lua" | "zig" | "vue" | "svelte" => (AssetIcon::FileCode, Some(0x60a5fa)),
        "sh" | "bash" | "zsh" | "fish" | "ps1" | "bat" | "cmd" => {
            (AssetIcon::FileTerminal, Some(0x10b981))
        }
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "ico" | "tif" | "tiff" => {
            (AssetIcon::FileImage, Some(0xc084fc))
        }
        "mp4" | "mkv" | "mov" | "avi" | "webm" | "wmv" | "flv" => {
            (AssetIcon::FileVideoCamera, Some(0xfb7185))
        }
        "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" | "opus" => {
            (AssetIcon::FileMusic, Some(0xe879f9))
        }
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "zst" => {
            (AssetIcon::FileArchive, Some(0xd97706))
        }
        "db" | "sqlite" | "sqlite3" | "duckdb" | "parquet" => {
            (AssetIcon::Database, Some(0x06b6d4))
        }
        "lock" => (AssetIcon::FileLock, Some(0xf59e0b)),
        "pem" | "key" | "crt" | "cer" | "p12" | "pfx" => (AssetIcon::FileKey, Some(0xeab308)),
        "txt" | "log" => (AssetIcon::FileText, Some(0x94a3b8)),
        _ => (AssetIcon::File, None),
    }
}

pub fn file_icon(name: &str, ext: &str, fallback_color: Hsla) -> Icon {
    let (icon_name, color_hex) = file_icon_spec(name, ext);
    let color = color_hex.map(|hex| rgb(hex).into()).unwrap_or(fallback_color);
    Icon::new(icon_name).text_color(color)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_icon_spec_maps_distinct_icons_and_colors() {
        assert_eq!(
            file_icon_spec("REKAP 9-2026.xlsx", "xlsx"),
            (AssetIcon::Table2, Some(0x22c55e))
        );
        assert_eq!(
            file_icon_spec("ORDER.txt", ""),
            (AssetIcon::FileText, Some(0x94a3b8))
        );
        assert_eq!(
            file_icon_spec("notes.DOCX", ".DOCX"),
            (AssetIcon::FilePen, Some(0x3b82f6))
        );
        assert_eq!(
            file_icon_spec("report.pdf", ""),
            (AssetIcon::FileType, Some(0xef4444))
        );
        assert_eq!(
            file_icon_spec("deck.pptx", ""),
            (AssetIcon::Presentation, Some(0xf97316))
        );
        assert_eq!(
            file_icon_spec("README.md", ""),
            (AssetIcon::BookOpen, Some(0x38bdf8))
        );
        assert_eq!(
            file_icon_spec("main.rs", ""),
            (AssetIcon::FileCode, Some(0xea580c))
        );
        assert_eq!(
            file_icon_spec("data.json", ""),
            (AssetIcon::Braces, Some(0xeab308))
        );
        assert_ne!(
            file_icon_spec("data.json", "").0,
            file_icon_spec("ORDER.txt", "").0
        );
        assert_ne!(
            file_icon_spec("REKAP 9-2026.xlsx", "").0,
            file_icon_spec("ORDER.txt", "").0
        );
        assert_ne!(
            file_icon_spec("data.json", "").0,
            file_icon_spec("REKAP 9-2026.xlsx", "").0
        );
        assert_eq!(
            file_icon_spec("Cargo.lock", ""),
            (AssetIcon::FileLock, Some(0xf59e0b))
        );
        assert_eq!(
            file_icon_spec(".env.local", ""),
            (AssetIcon::FileCog, Some(0xa855f7))
        );
        assert_eq!(
            file_icon_spec("unknown.bin", ""),
            (AssetIcon::File, None)
        );
    }
}
