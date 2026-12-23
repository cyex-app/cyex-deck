//! V118-32 Someone on an account's block list, from Helix or GQL.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct BlockedUser {
    pub id: String,
    pub login: String,
    /// The display name; may be localized, or empty.
    pub name: String,
}
