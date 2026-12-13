//! Inline message image and generated-image gallery views backed by the node's
//! content-addressed asset store, with native Save-As export.

use std::rc::Rc;

use nsh_core::{
    file_dialog::{FileFilter, SaveDialog},
    prelude::*,
};
use serde_json::Value;

use crate::{
    i18n,
    scenes::chat::rows::ToolResultInfo,
    state::{AppState, ToastTone},
    theme,
    ui::controls::icon_button,
};

pub fn message_image_view(state: Rc<AppState>, asset_id: String, max_side: f32) -> View {
    state.ensure_image_url(asset_id.clone());
    let urls = state.image_urls;
    let id_for_url = asset_id.clone();
    let save_state = state.clone();
    let save_id = asset_id.clone();
    let locale = state.locale;

    let on_save = move || {
        let st = save_state.clone();
        let id = save_id.clone();
        spawn(async move {
            let suggested = format!("{id}.png");
            let picked = pick_save_path(
                SaveDialog::new()
                    .file_name(suggested)
                    .filter(FileFilter::new("Images", ["png", "jpg", "jpeg", "webp"])),
            )
            .await;
            let Ok(Some(path)) = picked else {
                return;
            };
            let node = st.node.clone();
            let write_res = tokio::task::spawn_blocking(move || {
                let bytes = node.image_asset_bytes(&id)?;
                std::fs::write(&path, bytes).map_err(|e| e.to_string())
            })
            .await;
            match write_res {
                Ok(Ok(())) => st.toast(st.t_untracked("image.saved"), ToastTone::Success),
                Ok(Err(err)) => st.notify_error(err),
                Err(err) => st.notify_error(err.to_string()),
            }
        });
    };

    view()
        .relative()
        .rounded_xl()
        .overflow_hidden()
        .bg(theme::fill())
        .border_1()
        .border_color(theme::line())
        .max_w(px(max_side))
        .child(dynamic(move || {
            let maybe_url = urls.with(|map| map.get(&id_for_url).cloned());
            match maybe_url {
                Some(url) => Some(
                    image(url)
                        .w(px(max_side))
                        .h(px(max_side * 0.72))
                        .object_fit(ResizeMode::Contain)
                        .into_element(),
                ),
                None => Some(
                    view()
                        .w(px(160.0))
                        .h(px(108.0))
                        .items_center()
                        .justify_center()
                        .gap_1()
                        .child(theme::icon_colored("image", 20.0, theme::text_muted()))
                        .child(
                            text(move || i18n::t(locale.get(), "common.loading"))
                                .text_size(px(11.5))
                                .text_color(theme::text_muted()),
                        )
                        .into_element(),
                ),
            }
        }))
        .child(
            view()
                .absolute()
                .top_2()
                .right_2()
                .rounded_lg()
                .bg(theme::surface().opacity(0.9))
                .child(icon_button(
                    "download",
                    14.0,
                    move || i18n::t(locale.get(), "image.save"),
                    on_save,
                )),
        )
}

pub fn generated_images_view(
    state: Rc<AppState>,
    result: Option<ToolResultInfo>,
    run_active: bool,
) -> View {
    let locale = state.locale;
    let Some(res) = result else {
        if run_active {
            return view()
                .flex_row()
                .items_center()
                .gap_2()
                .px_3()
                .py_2()
                .rounded_xl()
                .bg(theme::fill())
                .child(theme::icon_colored("image", 16.0, theme::accent()))
                .child(
                    text(move || i18n::t(locale.get(), "image.generating"))
                        .text_size(px(13.0))
                        .text_color(theme::text_secondary()),
                );
        }
        return view();
    };

    if res.is_error {
        return view();
    }

    let asset_ids = parse_generated_asset_ids(&res.content);
    if asset_ids.is_empty() {
        return view();
    }

    let mut grid = view().w_full().flex_row().flex_wrap().gap_3();
    for asset_id in asset_ids {
        grid = grid.child(message_image_view(state.clone(), asset_id, 280.0));
    }
    grid
}

fn parse_generated_asset_ids(content: &str) -> Vec<String> {
    let Ok(val) = serde_json::from_str::<Value>(content) else {
        return Vec::new();
    };
    let Some(assets) = val.get("assets").and_then(Value::as_array) else {
        return Vec::new();
    };
    assets
        .iter()
        .filter_map(|item| {
            item.get("assetId")
                .or_else(|| item.get("asset_id"))
                .and_then(Value::as_str)
                .map(ToOwned::to_owned)
        })
        .collect()
}
