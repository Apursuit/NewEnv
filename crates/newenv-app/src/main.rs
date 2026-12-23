#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod install_task;
mod metrics;
mod views;

use std::borrow::Cow;

use gpui_kit::{
    component::{ThemeMode, TitleBar},
    *,
};

const LOGO_PATHS: [&str; 15] = [
    "logos/php.png",
    "logos/python.png",
    "logos/go.png",
    "logos/java.png",
    "logos/nginx.png",
    "logos/tomcat.png",
    "logos/caddy.png",
    "logos/mariadb.png",
    "logos/postgresql.png",
    "logos/sqlite.png",
    "logos/nodejs.png",
    "logos/mysql.png",
    "logos/llvm-mingw.png",
    "logos/maven.png",
    "logos/composer.png",
];

struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match path {
            "newenv.png" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../../../assets/newenv.png"
            )))),
            "logos/php.png" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../../../assets/logos/php.png"
            )))),
            "logos/python.png" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../../../assets/logos/python.png"
            )))),
            "logos/go.png" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../../../assets/logos/go.png"
            )))),
            "logos/java.png" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../../../assets/logos/java.png"
            )))),
            "logos/nginx.png" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../../../assets/logos/nginx.png"
            )))),
            "logos/tomcat.png" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../../../assets/logos/tomcat.png"
            )))),
            "logos/caddy.png" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../../../assets/logos/caddy.png"
            )))),
            "logos/mariadb.png" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../../../assets/logos/mariadb.png"
            )))),
            "logos/postgresql.png" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../../../assets/logos/postgresql.png"
            )))),
            "logos/sqlite.png" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../../../assets/logos/sqlite.png"
            )))),
            "logos/nodejs.png" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../../../assets/logos/nodejs.png"
            )))),
            "logos/mysql.png" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../../../assets/logos/mysql.png"
            )))),
            "logos/llvm-mingw.png" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../../../assets/logos/llvm-mingw.png"
            )))),
            "logos/maven.png" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../../../assets/logos/maven.png"
            )))),
            "logos/composer.png" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../../../assets/logos/composer.png"
            )))),
            _ => assets::AllAssets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = assets::AllAssets.list(path)?;
        paths.extend(
            LOGO_PATHS
                .iter()
                .filter(|logo| logo.starts_with(path))
                .map(|logo| (*logo).into()),
        );
        Ok(paths)
    }
}

fn main() {
    application().with_assets(AppAssets).run(|cx| {
        init(cx);
        let mode =
            app::load_theme_mode().unwrap_or_else(|| ThemeMode::from(cx.window_appearance()));
        app::apply_theme(mode, cx);
        let bounds = Bounds::centered(None, size(px(1100.0), px(760.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("NewEnv".into()),
                ..TitleBar::title_bar_options()
            }),
            ..TitleBar::window_options()
        };
        open_window(options, cx, |window, cx| {
            cx.new(|cx| app::AppView::new(window, cx))
        })
        .detach_and_log_err(cx);
    });
}

#[cfg(test)]
mod tests {
    use super::{AppAssets, LOGO_PATHS};
    use gpui_kit::AssetSource;

    #[test]
    fn embeds_runtime_logos() {
        for path in LOGO_PATHS {
            let bytes = AppAssets.load(path).unwrap().unwrap();
            assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "{path}");
        }

        let listed = AppAssets.list("logos/").unwrap();
        assert_eq!(listed.len(), LOGO_PATHS.len());

        let app_logo = AppAssets.load("newenv.png").unwrap().unwrap();
        assert_eq!(&app_logo[..8], b"\x89PNG\r\n\x1a\n");
    }
}
