//! The toaster: a stacked live region over the core toast queue.
//!
//! The host owns a [`Toasts`] handle ([`use_toasts`]) and pushes
//! [`NewToast`]s into it. [`Toaster`] paints the queue, sends the host ticks
//! that time the non-error tones out, puts a toast's text on the clipboard,
//! and hands host button presses to `on_action`.

use dioxus::prelude::*;

use crate::widgets::button::Button;
use crate::widgets::data_table::dom;

pub use panel_kit_core::widgets::toast::{
    refusal_toast, reduce, Dismiss, FiredAction, NewToast, Toast, ToastAction, ToastEvent,
    ToastId, ToastReduction, ToastState, ToastText, Tone,
};

/// Milliseconds between the host ticks the toaster sends.
const TICK_MS: i32 = 1000;

/// A host handle on one toast queue. Copy it into handlers freely.
#[derive(Clone, Copy, PartialEq)]
pub struct Toasts {
    state: Signal<ToastState>,
}

/// Create a queue owned by the calling component.
pub fn use_toasts() -> Toasts {
    use_toasts_with(ToastState::default)
}

/// Create a queue that starts as `init` builds it.
pub fn use_toasts_with(init: impl FnOnce() -> ToastState) -> Toasts {
    Toasts {
        state: use_signal(init),
    }
}

impl Toasts {
    /// Enqueue a toast and return the id that shows it; an identical live
    /// toast counts up instead.
    pub fn push(self, toast: NewToast) -> ToastId {
        self.dispatch(ToastEvent::Push(toast))
            .shown
            .expect("a push always shows a toast")
    }

    /// Apply one event to the queue.
    pub fn dispatch(mut self, event: ToastEvent) -> ToastReduction {
        reduce(&mut self.state.write(), event)
    }

    /// A copy of the queue as it is now.
    pub fn snapshot(self) -> ToastState {
        self.state.read().clone()
    }
}

/// Wait `ms` milliseconds; never resolves off the web, so a tick loop idles
/// there instead of spinning.
async fn hold(ms: i32) {
    #[cfg(target_arch = "wasm32")]
    dom::sleep(ms).await;
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = ms;
        std::future::pending::<()>().await;
    }
}

fn mark(tone: Tone) -> &'static str {
    match tone {
        Tone::Info => "i",
        Tone::Ok => "✓",
        Tone::Warn => "!",
        Tone::Err => "✕",
    }
}

/// The stacked toasts of one queue, newest last.
///
/// The region is a polite live region; an error toast is an `alert`, the
/// other tones are `status`. While the pointer or focus is inside the stack
/// the countdown holds.
#[component]
pub fn Toaster(
    /// The queue to paint.
    toasts: Toasts,
    /// Called with each host button press the queue accepts.
    #[props(default)]
    on_action: Option<EventHandler<FiredAction>>,
    /// Position against the nearest positioned ancestor instead of the
    /// viewport.
    #[props(default)]
    anchored: bool,
) -> Element {
    let mut paused = use_signal(|| false);
    let ticking = use_memo(move || toasts.state.read().ticking());
    let _clock = use_resource(move || {
        let ticking = *ticking.read();
        async move {
            if !ticking {
                return;
            }
            loop {
                hold(TICK_MS).await;
                if *paused.peek() {
                    continue;
                }
                toasts.dispatch(ToastEvent::Tick(1));
                if !toasts.state.peek().ticking() {
                    break;
                }
            }
        }
    });

    let list = toasts.state.read().toasts().to_vec();
    rsx! {
        section {
            class: if anchored { "pk-toaster anchored" } else { "pk-toaster" },
            role: "region",
            aria_label: "Notifications",
            aria_live: "polite",
            onmouseenter: move |_| paused.set(true),
            onmouseleave: move |_| paused.set(false),
            onfocusin: move |_| paused.set(true),
            onfocusout: move |_| paused.set(false),
            for toast in list {
                ToastCard { key: "{toast.id.0}", toast: toast.clone(), toasts, on_action }
            }
        }
    }
}

#[component]
fn ToastCard(
    toast: Toast,
    toasts: Toasts,
    #[props(default)] on_action: Option<EventHandler<FiredAction>>,
) -> Element {
    let id = toast.id;
    let tone = toast.tone.as_str();
    let role = if toast.tone == Tone::Err { "alert" } else { "status" };
    let glyph = mark(toast.tone);
    let text = toast.copy_text();
    let copy_label = if toast.copied() { "Copied" } else { "Copy" };
    let copied = toast.copied().then_some("true");
    let count = toast.count;
    let detail = toast.detail.clone().filter(|detail| !detail.is_empty());
    rsx! {
        div {
            class: "pk-toast pk-toast-{tone}",
            role: "{role}",
            "data-toast-id": "{id.0}",
            "data-tone": "{tone}",
            onkeydown: move |event: KeyboardEvent| {
                if event.key() == Key::Escape {
                    event.stop_propagation();
                    toasts.dispatch(ToastEvent::Dismiss(id));
                }
            },
            span { class: "pk-toast-mark", aria_hidden: "true", "{glyph}" }
            div { class: "pk-toast-main",
                div { class: "pk-toast-head",
                    span { class: "pk-toast-title", "{toast.title}" }
                    if count > 1 {
                        span { class: "pk-toast-count", aria_label: "repeated {count} times", "×{count}" }
                    }
                }
                if !toast.body.is_empty() {
                    p { class: "pk-toast-body", "{toast.body}" }
                }
                if let Some(detail) = detail {
                    details { class: "pk-toast-detail",
                        summary { "details" }
                        pre { "{detail}" }
                    }
                }
                if !toast.actions.is_empty() {
                    div { class: "pk-toast-actions",
                        for action in toast.actions.iter() {
                            Button {
                                key: "{action.id}",
                                compact: true,
                                "data-toast-action": "{action.id}",
                                on_press: {
                                    let action = action.id.clone();
                                    move |_| {
                                        let fired = toasts
                                            .dispatch(ToastEvent::Action { toast: id, action: action.clone() })
                                            .fired;
                                        if let (Some(fired), Some(handler)) = (fired, on_action) {
                                            handler.call(fired);
                                        }
                                    }
                                },
                                "{action.label}"
                            }
                        }
                    }
                }
            }
            div { class: "pk-toast-tools",
                Button {
                    compact: true,
                    "data-toast-copy": "true",
                    "data-copied": copied,
                    title: "copy the title, message and details",
                    on_press: move |_| {
                        dom::copy(&text);
                        toasts.dispatch(ToastEvent::Copied(id));
                    },
                    "{copy_label}"
                }
                Button {
                    compact: true,
                    "data-toast-dismiss": "true",
                    aria_label: "Dismiss notification",
                    title: "dismiss (esc)",
                    on_press: move |_| {
                        toasts.dispatch(ToastEvent::Dismiss(id));
                    },
                    "×"
                }
            }
        }
    }
}
