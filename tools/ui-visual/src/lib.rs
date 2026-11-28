//! Development-only native host for inspecting the production save editor.

mod fixture;
mod output;

use std::path::Path;

use fefw_ui::app::fefw_editor_surface;
use fefw_ui::state::AppLifetimeGuard;
use nsh_core::element::desktop::current_window;
use nsh_core::prelude::*;

use fixture::Fixture;

/// The native editor host exported to the thin TSX entry.
#[native_module("fefw-visual/native")]
fn native(registry: &mut Registry) {
    registry.register::<FefwVisualHost>();
}

/// Startup options for one disposable editor instance.
#[derive(Debug, Clone, PartialEq, Props)]
pub struct FefwVisualHostProps {
    /// Fixture name: `welcome`, `studio`, `rich`, `catalog`, `copy`, or `copy:<path>`.
    #[prop(default = SharedString::from("studio"))]
    pub fixture: Prop<SharedString>,
    /// UI locale loaded before the editor starts.
    #[prop(default = SharedString::from("en-US"))]
    pub lang: Prop<SharedString>,
    /// Saved appearance preference: light, dark, or system.
    #[prop(default = SharedString::from("system"))]
    pub theme: Prop<SharedString>,
    /// Original directory to copy when fixture is copy; it is never mounted directly.
    pub save_dir: Prop<Option<SharedString>>,
    /// Absolute screenshot directory, checked against the original copy source before startup.
    pub screenshot_dir: Prop<Option<SharedString>>,
    /// Forwarded native-window close request counter.
    #[prop(default)]
    pub close_request: Prop<u32>,
}

/// Mounts the real Rust editor in a fresh temporary workspace for this component's lifetime.
#[component]
pub fn FefwVisualHost(props: FefwVisualHostProps) -> impl IntoElement {
    let kind = props.fixture.get();
    let source = props.save_dir.get();
    let copy_source = kind.strip_prefix("copy:").map(Path::new).or_else(|| {
        (kind.as_str() == "copy")
            .then(|| source.as_ref().map(|value| Path::new(value.as_str())))
            .flatten()
    });
    let output = match output::validate_directory(
        props
            .screenshot_dir
            .get()
            .as_ref()
            .map(SharedString::as_str),
        copy_source,
    ) {
        Ok(output) => output,
        Err(error) => return setup_error(&error, props.close_request),
    };
    if let Err(error) = std::fs::create_dir_all(&output) {
        return setup_error(
            &format!("create screenshot directory {}: {error}", output.display()),
            props.close_request,
        );
    }
    match Fixture::prepare(
        kind.as_str(),
        props.lang.get().as_str(),
        props.theme.get().as_str(),
        source.as_ref().map(|value| Path::new(value.as_str())),
    ) {
        Ok(fixture) => {
            let Some(app_dir) = fixture
                .app_dir()
                .to_str()
                .map(|path| SharedString::from(path.to_owned()))
            else {
                return setup_error(
                    "temporary app directory cannot be represented as UTF-8",
                    props.close_request,
                );
            };
            let catalog_dir = fixture
                .catalog_dir()
                .map(|directory| SharedString::from(directory.to_string_lossy().into_owned()));
            provide_context(AppLifetimeGuard::new(fixture));
            fefw_editor_surface()
                .app_dir(Some(app_dir))
                .catalog_dir(catalog_dir)
                .close_request(move || props.close_request.get())
                .into_element()
        }
        Err(error) => setup_error(&error.to_string(), props.close_request),
    }
}

fn setup_error(message: &str, close_request: Prop<u32>) -> AnyElement {
    let editor_window = current_window();
    let last_close_request = stored(close_request.get());
    effect(move || {
        let request = close_request.get();
        if last_close_request.replace(request) != request {
            editor_window.close();
        }
    });
    let message = format!("Visual fixture setup failed: {message}");
    view()
        .flex_1()
        .p_4()
        .bg(fefw_ui::theme::colors::BG_APP)
        .child(
            text(message)
                .test_id("visual-fixture-error")
                .text_color(fefw_ui::theme::colors::TEXT_PRIMARY),
        )
        .into_element()
}
