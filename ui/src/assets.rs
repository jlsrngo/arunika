use gpui_kit::{AssetSource, Pixels, Result, SharedString, Styled as _, Svg, svg};
use std::borrow::Cow;

pub const ARUNIKA_LOGO_PATH: &str = "icons/arunika-logo.svg";

const ARUNIKA_LOGO_SVG: &[u8] = include_bytes!("../assets/arunika-logo.svg");

#[derive(Clone, Copy, Debug, Default)]
pub struct ArunikaAssets;

impl AssetSource for ArunikaAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == ARUNIKA_LOGO_PATH {
            return Ok(Some(Cow::Borrowed(ARUNIKA_LOGO_SVG)));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut items = gpui_kit::assets::Assets.list(path)?;
        if ARUNIKA_LOGO_PATH.starts_with(path) {
            items.push(ARUNIKA_LOGO_PATH.into());
        }
        Ok(items)
    }
}

pub fn arunika_logo(size: Pixels) -> Svg {
    svg().path(ARUNIKA_LOGO_PATH).flex_shrink_0().size(size)
}
