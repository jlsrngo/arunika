use gpui_kit::{AssetSource, Pixels, Result, SharedString, Styled as _, Svg, svg};
use std::borrow::Cow;

pub const ARUNIKA_LOGO_PATH: &str = "icons/arunika-logo.svg";
pub const WIFI_ICON_PATH: &str = "icons/wifi.svg";
pub const HISTORY_ICON_PATH: &str = "icons/history.svg";
pub const MESSAGE_SQUARE_ICON_PATH: &str = "icons/message-square.svg";
pub const KANBAN_ICON_PATH: &str = "icons/kanban.svg";

const ARUNIKA_LOGO_SVG: &[u8] = include_bytes!("../assets/arunika-logo.svg");
const WIFI_ICON_SVG: &[u8] = include_bytes!("../assets/wifi.svg");
const HISTORY_ICON_SVG: &[u8] = include_bytes!("../assets/history.svg");
const MESSAGE_SQUARE_ICON_SVG: &[u8] = include_bytes!("../assets/message-square.svg");
const KANBAN_ICON_SVG: &[u8] = include_bytes!("../assets/kanban.svg");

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
