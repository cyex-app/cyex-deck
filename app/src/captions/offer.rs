//! Captions pass 7: what a tile would have to download, the models in Settings, and removing one.

use std::time::{Duration, Instant};

use cyex_captions::packs::{self, Spoken, Tier};
use cyex_captions::plan::{self, Plan};
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use super::store::{self, Leaving, Model, Root};
use super::{available, jobs, lock, reroute, spoken, tier};

/// How long a removed model may take to leave the worker's memory. It ends 3 s after its last
/// session.
const LET_GO: Duration = Duration::from_secs(15);

/// Captions as a tile wants them.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wish {
    pub tile: String,
    /// `auto` or a language tag.
    pub spoken: String,
    pub english: bool,
}

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Offer {
    /// Everything is here.
    Ready,
    /// No model for this language.
    Unsupported,
    /// There is a model and no host to get it from.
    #[serde(rename_all = "camelCase")]
    NotYet { spoken: &'static str },
    #[serde(rename_all = "camelCase")]
    Download {
        /// The download's key in `Snapshot`.
        key: String,
        spoken: &'static str,
        /// The speech model is missing, not only the translation.
        speech: bool,
        /// The translation is missing.
        english: bool,
        /// It is the high-accuracy model.
        accurate: bool,
        bytes: u64,
        /// Bytes still to fetch: less than `bytes` after a stopped download.
        left: u64,
    },
}

fn planned(app: &AppHandle, wish: &Wish) -> Result<Option<(&'static str, Root, Plan)>, String> {
    let avail = available();
    let Spoken::Lang(lang) = spoken(app, &wish.tile, &wish.spoken, &avail.languages)?.0 else { return Ok(None) };
    let english = wish.english && avail.translate.contains(&lang);
    let plan = plan::plan(lang, tier(app), english, store::test_build());
    Ok(store::root().zip(plan).map(|(root, plan)| (lang, root, plan)))
}

/// What `wish` still needs. Looks at the disk only.
pub fn offer(app: &AppHandle, wish: &Wish) -> Result<Offer, String> {
    let Some((spoken, root, plan)) = planned(app, wish)? else { return Ok(Offer::Unsupported) };
    let missing = plan.missing(&root.path);
    if missing.is_empty() || !root.own {
        return Ok(Offer::Ready);
    }
    if !jobs::can(&root) {
        let some = super::pack_for(&root.path, spoken, tier(app)).is_some();
        return Ok(if some { Offer::Ready } else { Offer::NotYet { spoken } });
    }
    let translation = plan.translation.map(|t| plan::translation_file(t).rel);
    let english = missing.iter().any(|f| Some(&f.rel) == translation.as_ref());
    Ok(Offer::Download {
        key: plan.key(),
        spoken,
        speech: missing.len() > usize::from(english),
        english,
        accurate: plan.pack.tier == Tier::Accurate,
        bytes: plan::bytes(&missing),
        left: jobs::left(&root.path, &missing),
    })
}

/// The user pressed Download.
pub fn download(app: &AppHandle, wish: &Wish) -> Result<(), String> {
    let Some((spoken, root, plan)) = planned(app, wish)? else { return Err("No captions for this language.".into()) };
    if !jobs::can(&root) {
        return Err("Captions can’t be downloaded yet.".into());
    }
    jobs::start(app, root, &plan, spoken);
    Ok(())
}

pub fn cancel(app: &AppHandle, key: &str) {
    jobs::cancel(app, key);
}

/// One installed model.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listed {
    id: &'static str,
    languages: Vec<&'static str>,
    accurate: bool,
    translation: bool,
    bytes: u64,
    in_use: bool,
}

/// Settings › Captions.
#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Models {
    list: Vec<Listed>,
    /// Files every model shares.
    shared: u64,
    can_download: bool,
    can_remove: bool,
    /// Ids of all models this build offers (the notices list these).
    offered: Vec<&'static str>,
}

fn in_use(m: Model) -> bool {
    let mut s = lock();
    let ids = s.reg.ids();
    ids.into_iter().any(|id| s.reg.get_mut(id).is_some_and(|e| !e.failed && uses(e, m)))
}

fn uses<S>(e: &super::registry::Entry<S>, m: Model) -> bool {
    match m {
        Model::Speech(p) => e.pack == p.id,
        Model::Translation(t) => e.translate && e.spoken == t.source,
    }
}

pub async fn models() -> Models {
    let Some(root) = store::root() else { return Models::default() };
    if root.own && root.path.is_dir() {
        jobs::clean(&root).await;
    }
    let test = store::test_build();
    let runtime = store::models(&root.path).iter().any(|m| matches!(m, Model::Speech(p) if !packs::base(p).is_empty()));
    let mut list: Vec<Listed> = store::models(&root.path)
        .into_iter()
        .map(|m| Listed {
            id: m.id(),
            languages: match m {
                Model::Speech(p) => p.languages.to_vec(),
                Model::Translation(t) => vec![t.source],
            },
            accurate: matches!(m, Model::Speech(p) if p.tier == Tier::Accurate),
            translation: matches!(m, Model::Translation(_)),
            bytes: m.bytes(&root.path),
            in_use: in_use(m),
        })
        .collect();
    // The speech detector lies there once, whatever number of models uses it.
    let mut detector = 0;
    for l in &mut list {
        let own = packs::by_id(l.id).filter(|p| p.setup == packs::Setup::Live);
        if let Some(f) = own.and_then(|p| p.files.iter().find(|f| f.rel.ends_with(packs::TINY_VAD))) {
            detector = f.size;
            l.bytes = l.bytes.saturating_sub(f.size);
        }
    }
    let mut offered: Vec<&str> = plan::offered(test).map(|p| p.id).collect();
    offered.extend(packs::LANGUAGES.iter().filter_map(|l| plan::translation(l, test)).map(|t| t.pair));
    // Its licence is shown where it came with the app (notices.ts).
    if super::worker::brings_runtime() {
        offered.push("app");
    }
    Models {
        shared: detector + if runtime { plan::bytes(&plan::shared()) } else { 0 },
        list,
        can_download: jobs::can(&root),
        can_remove: root.own,
        offered,
    }
}

/// Removes a model. Captions that use it stop first, or go on with another installed model.
pub async fn remove(app: &AppHandle, id: &str) -> Result<(), String> {
    let gone = (Model::by_id(id), store::root().filter(|r| r.own));
    let (Some(model), Some(root)) = gone else { return Err("That model isn’t here.".into()) };
    if model.wanted_by(&jobs::busy()) {
        return Err("A download needs this model. Try again when it’s done.".into());
    }
    let Some(leaving) = Leaving::start(model.id()) else { return Ok(()) };
    reroute(app);
    let until = Instant::now() + LET_GO;
    let done = loop {
        let root = root.clone();
        let deleted = tokio::task::spawn_blocking(move || model.delete(&root, &jobs::busy())).await.unwrap_or(false);
        if deleted || Instant::now() >= until {
            break deleted;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    };
    drop(leaving);
    jobs::changed(app);
    if done { Ok(()) } else { Err("Couldn’t remove all of it, it’s still in use. Try again in a moment.".into()) }
}
