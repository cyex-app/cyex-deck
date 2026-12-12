//! V114-22 Custom Power-ups. The list reads with `bits:read` (the sign-in every account has);
//! making, changing and deleting need `channel:manage:power_ups`. Twitch lets only the app
//! that made a Power-up change or delete it, so a 403 on those says that.

use cyex_twitch::Error;
use cyex_twitch::helix::power_ups::{self as api, Edit, PowerUp, Switch};
use tauri::AppHandle;

use super::{fail, own};

const READ: &str = "bits:read";
const MANAGE: &str = "channel:manage:power_ups";

/// A refusal of a change or delete: the usual line, and for a 403 the reason Twitch has for it.
fn refused(e: &Error) -> String {
    match e {
        Error::Api { status: 403, .. } => "Twitch only lets the app that made a Power-up change it.".into(),
        Error::Api { status: 404, .. } => "That Power-up is gone.".into(),
        other => fail(other),
    }
}

/// Why `edit` can't be saved, or `Ok`.
pub fn check(edit: &Edit) -> Result<(), String> {
    edit.problem().map_or(Ok(()), Err)
}

pub async fn list(app: &AppHandle, account: Option<&str>) -> Result<Vec<PowerUp>, String> {
    // The manage scope reads too, so either one is enough.
    let o = own(app, account, Some(READ)).or_else(|_| own(app, account, Some(MANAGE)))?;
    api::list(&o.http, o.auth(), &o.id).await.map_err(|e| fail(&e))
}

pub async fn create(app: &AppHandle, account: Option<&str>, edit: &Edit) -> Result<Option<PowerUp>, String> {
    check(edit)?;
    let o = own(app, account, Some(MANAGE))?;
    api::create(&o.http, o.auth(), &o.id, edit).await.map_err(|e| fail(&e))
}

pub async fn update(app: &AppHandle, account: Option<&str>, id: &str, edit: &Edit) -> Result<Option<PowerUp>, String> {
    check(edit)?;
    let o = own(app, account, Some(MANAGE))?;
    api::update(&o.http, o.auth(), &o.id, id, edit).await.map_err(|e| refused(&e))
}

pub async fn switch(app: &AppHandle, account: Option<&str>, id: &str, s: Switch) -> Result<Option<PowerUp>, String> {
    let o = own(app, account, Some(MANAGE))?;
    api::switch(&o.http, o.auth(), &o.id, id, s).await.map_err(|e| refused(&e))
}

pub async fn delete(app: &AppHandle, account: Option<&str>, id: &str) -> Result<(), String> {
    let o = own(app, account, Some(MANAGE))?;
    api::delete(&o.http, o.auth(), &o.id, id).await.map_err(|e| refused(&e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v114_22_a_403_on_a_change_names_the_reason() {
        let e = Error::Api { status: 403, message: "Client-Id mismatch".into() };
        assert!(refused(&e).contains("app that made"));
        assert_eq!(refused(&Error::Api { status: 404, message: String::new() }), "That Power-up is gone.");
        assert_eq!(refused(&Error::Api { status: 429, message: String::new() }), fail(&Error::Api { status: 429, message: String::new() }));
    }
}
