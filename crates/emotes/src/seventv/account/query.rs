//! V1051-02 The GQL documents (research/7tv-cosmetics.md §2).

/// Own state and owned items by Twitch id. Needs no token.
pub const INVENTORY: &str = r#"query Cosmetics($tw: String!, $product: Id!) {
  users { userByConnection(platform: TWITCH, platformId: $tw) {
    id
    style { activePaintId activeBadgeId }
    billing(productId: $product) { subscriptionInfo { activePeriod { end } totalDays } }
    inventory(includeInaccessible: true) {
      paints { accessible from { __typename } to { paint { id name updatedAt data {
        layers { id opacity ty { __typename
          ... on PaintLayerTypeSingleColor { color { hex } }
          ... on PaintLayerTypeLinearGradient { angle repeating stops { at color { hex } } }
          ... on PaintLayerTypeRadialGradient { shape repeating stops { at color { hex } } }
          ... on PaintLayerTypeImage { images { url mime scale frameCount } } } }
        shadows { color { hex } offsetX offsetY blur } } } } }
      badges { accessible from { __typename } to { badge { id name description images { url mime scale frameCount } } } }
    } } }
}"#;

/// V118-93 What [`WEARING`] and [`worn`] read of a user.
macro_rules! wearing_fields {
    () => {
        r#"
    id
    style {
      activePaint { id name data {
        layers { id opacity ty { __typename
          ... on PaintLayerTypeSingleColor { color { hex } }
          ... on PaintLayerTypeLinearGradient { angle repeating stops { at color { hex } } }
          ... on PaintLayerTypeRadialGradient { shape repeating stops { at color { hex } } }
          ... on PaintLayerTypeImage { images { url mime scale frameCount } } } }
        shadows { color { hex } offsetX offsetY blur } } }
      activeBadge { id name images { url mime scale frameCount } }
    }
    inventory(includeInaccessible: false) { paints { to { paintId } } badges { to { badgeId } } }"#
    };
}

/// V108-E1 What an account wears now, with both definitions, and the ids it may wear
/// (7TV's presence shows only those). Needs no token; small next to `INVENTORY`.
pub const WEARING: &str = concat!(
    "query Wearing($tw: String!) { users { userByConnection(platform: TWITCH, platformId: $tw) {",
    wearing_fields!(),
    " } } }"
);

/// V118-93 Most people [`worn`] asks about at once: 7TV refuses 7 as "too complex" (2026/12/25:
/// 6 cost 331, the limit is about 400).
pub const MAX_WORN: usize = 5;

/// V118-93 [`WEARING`] for `n` people (`$t0`, `$t1`, … as `u0`, `u1`, …), with the ids of the emote sets
/// that go with them everywhere.
pub fn worn(n: usize) -> String {
    let vars: Vec<String> = (0..n).map(|i| format!("$t{i}: String!")).collect();
    let users: Vec<String> =
        (0..n).map(|i| format!("u{i}: userByConnection(platform: TWITCH, platformId: $t{i}) {{ ...Worn }}")).collect();
    format!(
        "query Worn({}) {{ users {{ {} }} }} fragment Worn on User {{{} personalEmoteSet {{ id }} specialEmoteSets {{ id }} }}",
        vars.join(", "),
        users.join(" "),
        wearing_fields!()
    )
}

/// The signed-in user: id and connections.
pub const ME: &str = "query Me { users { me { id connections { platform platformId } } } }";

pub const SET_PAINT: &str = "mutation SetPaint($user: Id!, $paint: Id) { users { user(id: $user) { activePaint(paintId: $paint) { id style { activePaintId } } } } }";

pub const SET_BADGE: &str = "mutation SetBadge($user: Id!, $badge: Id) { users { user(id: $user) { activeBadge(badgeId: $badge) { id style { activeBadgeId } } } } }";
