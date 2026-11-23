//! Native confirmations with platform-owned ordering and dismissal.

use std::rc::Rc;

use nsh_base::alert_dialog;
use nsh_core::prelude::*;

use super::dialog::{ConfirmDialogPropsProvider, DialogVariant};

/// Shows a native confirmation once per open request and reports the chosen action.
pub fn ui_alert_dialog(
    open: Signal<bool>,
    props: impl ConfirmDialogPropsProvider,
    on_confirm: impl Fn() + 'static,
    on_cancel: impl Fn() + 'static,
) -> View {
    let pending = stored(false);
    let owner = Owner::current();
    let confirm = Rc::new(on_confirm);
    let cancel = Rc::new(on_cancel);
    effect(move || {
        if !open.get() || pending.with(|pending| *pending) {
            return;
        }
        pending.replace(true);
        let props = untracked(|| props.get_props());
        let dialog = alert_dialog()
            .title(props.title)
            .description(props.message)
            .cancel("cancel", props.cancel_text)
            .close_on_escape(true);
        let dialog = match props.variant {
            DialogVariant::Danger => dialog.destructive("confirm", props.confirm_text),
            DialogVariant::Warning | DialogVariant::Info => {
                dialog.action("confirm", props.confirm_text)
            }
        };
        let answer = dialog.show();
        let confirm = Rc::clone(&confirm);
        let cancel = Rc::clone(&cancel);
        owner.run(move || {
            spawn(async move {
                let confirmed = answer
                    .await
                    .is_ok_and(|answer| answer.action.as_deref() == Some("confirm"));
                pending.replace(false);
                open.set(false);
                if confirmed {
                    confirm();
                } else {
                    cancel();
                }
            });
        });
    });
    view().hidden()
}
