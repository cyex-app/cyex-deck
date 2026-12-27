//! V119-26 cyex cosmetics' check in the user's own browser: only Twitch's ID token (`openid`),
//! through the same one-shot listener on 127.0.0.1 as "Sign in with Twitch". For when Twitch's
//! page doesn't come up in the app's window. One at a time with the sign-ins: they share the port.

use std::time::Duration;

use cyex_auth::browser::{self, Fragment};
use cyex_auth::AuthError;
use tauri::{AppHandle, Manager};
use tokio::sync::watch;

use super::Auth;
use super::open::{self, Page, Place};

/// A sign-in this one replaced lets the port go within a tenth of a second.
const PORT_TRIES: u32 = 10;

async fn bind() -> Result<browser::Listener, AuthError> {
    for _ in 1..PORT_TRIES {
        match browser::Listener::bind() {
            Err(AuthError::PortBusy(_)) => tokio::time::sleep(Duration::from_millis(100)).await,
            r => return r,
        }
    }
    browser::Listener::bind()
}

/// Opens Twitch's page (`url_for`: the request's `state`) in the browser and waits for its answer,
/// 5 minutes at most. `judge` gives the result and the line the browser's page shows; `on_open`
/// runs once the page is open, with this attempt's handle: only that shows its page again (`show`)
/// or ends it early (`Auth::cancel_attempt`), never a sign-in started since.
pub async fn in_browser<T: Send + 'static>(
    app: &AppHandle,
    url_for: impl FnOnce(&str) -> String,
    judge: impl Fn(Fragment, &str) -> (T, &'static str) + Send + 'static,
    on_open: impl FnOnce(watch::Receiver<bool>),
) -> Result<T, AuthError> {
    let auth = app.state::<Auth>();
    let cancel = auth.begin_sign_in();
    let mine = cancel.clone();
    // A sign-in window that was open belongs to the sign-in this one ended.
    crate::windows::sign_in::close(app);
    let result = async {
        // Bound first: a taken port fails before any page opens.
        let listener = bind().await?;
        let state = browser::new_state();
        let page = Page::new(Place::Browser, &url_for(&state), None);
        auth.while_mine(&mine, || auth.set_page(page)).ok_or(AuthError::Cancelled)?;
        show(app, &mine).map_err(AuthError::Listener)?;
        on_open(mine.clone());
        tauri::async_runtime::spawn_blocking(move || {
            listener.wait_id_token(&state, browser::TIMEOUT, || *cancel.borrow(), |f| judge(f, &state))
        })
        .await
        .map_err(|e| AuthError::Listener(e.to_string()))?
    }
    .await;
    {
        // Held while the page goes: a sign-in started since has its own there.
        let slot = super::lock(&auth.sign_in);
        if slot.is_none() || super::is_mine(slot.as_ref(), &mine) {
            auth.clear_page();
        }
    }
    result
}

/// Shows the check's page (again) in the browser. Under the Twitch login mock (mocks builds) no
/// browser ever opens: the mock gets the address and plays it.
pub fn show(app: &AppHandle, mine: &watch::Receiver<bool>) -> Result<(), String> {
    let auth = app.state::<Auth>();
    let page = auth.while_mine(mine, || auth.page()).flatten().ok_or("No check is running.")?;
    #[cfg(feature = "mocks")]
    if let Some(host) = crate::windows::twitch::site(app).mock {
        let http = auth.http.clone();
        tauri::async_runtime::spawn(async move {
            let body = serde_json::json!({ "url": page.url });
            let call = cyex_twitch::Call { json: Some(&body), max: 1 << 16, ..Default::default() };
            let _ = http.call(cyex_twitch::Verb::Post, &format!("http://{host}/_mock/browser"), call).await;
        });
        return Ok(());
    }
    open::open(app, &page)
}
