use super::super::testing::{counter, order, tab};
use super::*;

fn tabs(ids: &[&str]) -> Tabs {
    Tabs {
        tabs: ids.iter().map(|id| tab(id, id)).collect(),
        active: ids.first().map(|s| (*s).to_owned()),
        ..Tabs::default()
    }
}

fn apply(t: &mut Tabs, op: TabOp) -> Option<String> {
    t.apply(op, &mut counter()).unwrap()
}

fn channel(login: &str) -> TabChannel {
    TabChannel {
        id: format!("u{login}"),
        login: login.into(),
        name: login.into(),
    }
}

fn add(t: &mut Tabs, login: &str, into: Option<&str>) -> String {
    let op = TabOp::Add {
        channel: channel(login),
        show: TileShow {
            player: false,
            chat: true,
        },
        account: Some("me".into()),
        alias: None,
        into: into.map(Into::into),
    };
    apply(t, op).unwrap()
}

/// Channel logins per column, left to right.
fn layout(t: &Tab) -> Vec<Vec<&str>> {
    t.columns
        .iter()
        .map(|c| c.tiles.iter().map(|x| x.channel.login.as_str()).collect())
        .collect()
}

#[test]
fn adding_opens_a_new_tab_and_remembers_the_choice() {
    let mut t = tabs(&["a"]);
    let id = add(&mut t, "xqc", None);
    assert_eq!(order(&t), ["a", id.as_str()]);
    assert_eq!(t.active.as_deref(), Some(id.as_str()));
    assert!(!t.last_show.player);
    let tile = &t.tabs[1].columns[0].tiles[0];
    assert_ne!(tile.id, id);
    assert_eq!(tile.account.as_deref(), Some("me"));
}

#[test]
fn adding_quietly_keeps_the_active_tab_and_last_show() {
    let mut t = tabs(&["a"]);
    let before = t.last_show;
    let op = TabOp::AddQuiet {
        channel: channel("xqc"),
        show: TileShow {
            player: !before.player,
            chat: true,
        },
        account: Some("me".into()),
    };
    let id = apply(&mut t, op).unwrap();
    assert_eq!(order(&t), ["a", id.as_str()]);
    assert_eq!(t.active.as_deref(), Some("a"));
    assert_eq!(t.last_show, before);
    assert_eq!(t.tabs[1].columns[0].tiles[0].channel.login, "xqc");
    assert_eq!(t.tabs[1].columns[0].tiles[0].account.as_deref(), Some("me"));
}

#[test]
fn adding_many_makes_a_grid() {
    let mut t = tabs(&["a"]);
    let many = |logins: &[&str]| TabOp::AddMany {
        channels: logins.iter().map(|l| channel(l)).collect(),
        show: TileShow {
            player: true,
            chat: false,
        },
        account: None,
    };
    let id = apply(&mut t, many(&["x", "y", "z"])).unwrap();
    assert_eq!(t.active.as_deref(), Some(id.as_str()));
    assert_eq!(layout(t.tab(&id).unwrap()), [["x"], ["y"], ["z"]]);
    let muted: Vec<bool> = t.tab(&id).unwrap().tiles().map(|x| x.muted).collect();
    assert_eq!(muted, [false, true, true]);
    assert!(t.last_show.chat);

    let id = apply(&mut t, many(&["1", "2", "3", "4", "5"])).unwrap();
    assert_eq!(
        layout(t.tab(&id).unwrap()),
        [vec!["1", "4"], vec!["2", "5"], vec!["3"]]
    );
    let id = apply(&mut t, many(&["1", "2", "3", "4"])).unwrap();
    assert_eq!(layout(t.tab(&id).unwrap()), [["1", "3"], ["2", "4"]]);
    let lots: Vec<String> = (0..12).map(|i| i.to_string()).collect();
    let lots: Vec<&str> = lots.iter().map(String::as_str).collect();
    let id = apply(&mut t, many(&lots)).unwrap();
    assert_eq!(t.tab(&id).unwrap().tiles().count(), MAX_MULTI);
    assert_eq!(t.apply(many(&[]), &mut counter()), Err(NO_CHANNELS));
}

#[test]
fn adding_into_a_tab_tiles_it() {
    let mut t = tabs(&["a"]);
    assert_eq!(add(&mut t, "lirik", Some("a")), "a");
    assert_eq!(layout(&t.tabs[0]), [["a"], ["lirik"]]);
    let gone = TabOp::Add {
        channel: channel("x"),
        show: TileShow::default(),
        account: None,
        alias: None,
        into: Some("nope".into()),
    };
    assert_eq!(t.apply(gone, &mut counter()), Err(GONE_TAB));
}

#[test]
fn editing_changes_one_tile() {
    let mut t = tabs(&["a"]);
    let op = TabOp::Edit {
        tile: "a-1".into(),
        channel: channel("pokimane"),
        show: TileShow {
            player: true,
            chat: false,
        },
        account: None,
    };
    apply(&mut t, op);
    let tile = &t.tabs[0].columns[0].tiles[0];
    assert_eq!(tile.channel.login, "pokimane");
    assert!(tile.show.player && !tile.show.chat);
    assert_eq!(tile.account, None);
}

#[test]
fn showing_hides_chat_or_stream_without_changing_the_default() {
    let mut t = tabs(&["a"]);
    let before = t.last_show;
    let show = |player, chat| TabOp::Show {
        tile: "a-1".into(),
        show: TileShow { player, chat },
    };
    apply(&mut t, show(true, false));
    let tile = &t.tabs[0].columns[0].tiles[0];
    assert!(tile.show.player && !tile.show.chat);
    assert_eq!(t.last_show, before);
    // Never neither.
    apply(&mut t, show(false, false));
    assert!(t.tabs[0].columns[0].tiles[0].show.player);
}

/// V113-35 Hide chat folds it away kept (joined, loaded); Show chat brings it back unfolded.
#[test]
fn hide_chat_folds_it_kept_and_show_chat_unfolds_it() {
    let mut t = tabs(&["a"]);
    let show = |player, chat| TabOp::Show {
        tile: "a-1".into(),
        show: TileShow { player, chat },
    };
    let tile = |t: &Tabs| t.tabs[0].columns[0].tiles[0].clone();
    assert!(!tile(&t).chat_folded);
    apply(&mut t, show(true, false));
    assert!(tile(&t).chat_kept(), "collapsed: the room stays joined");
    // Folded again (e.g. the menu after the button) stays kept.
    apply(&mut t, show(true, false));
    assert!(tile(&t).chat_kept());
    apply(&mut t, show(true, true));
    assert!(!tile(&t).chat_folded && !tile(&t).chat_kept(), "shown: a plain chat again");
    // Hiding the stream is not a fold.
    apply(&mut t, show(false, true));
    assert!(!tile(&t).chat_folded);
    // Saved only when set, and read back.
    apply(&mut t, show(true, true));
    apply(&mut t, show(true, false));
    let json = serde_json::to_value(&t).unwrap();
    assert_eq!(json["tabs"][0]["columns"][0]["tiles"][0]["chatFolded"], true);
    let back: Tabs = serde_json::from_value(json).unwrap();
    assert!(back.tabs[0].columns[0].tiles[0].chat_kept());
    apply(&mut t, show(true, true));
    let json = serde_json::to_value(&t).unwrap();
    assert!(json["tabs"][0]["columns"][0]["tiles"][0].get("chatFolded").is_none());
}

/// V113-35 A tile made stream-only in the edit dialog isn't folded: it joins nothing (V102-26).
#[test]
fn the_edit_dialog_unfolds_a_folded_chat() {
    let mut t = tabs(&["a"]);
    apply(
        &mut t,
        TabOp::Show {
            tile: "a-1".into(),
            show: TileShow { player: true, chat: false },
        },
    );
    assert!(t.tabs[0].columns[0].tiles[0].chat_kept());
    apply(
        &mut t,
        TabOp::Edit {
            tile: "a-1".into(),
            channel: channel("other"),
            show: TileShow { player: true, chat: false },
            account: None,
        },
    );
    assert!(!t.tabs[0].columns[0].tiles[0].chat_folded);
}

#[test]
fn closing_shows_a_neighbor() {
    let mut t = tabs(&["a", "b", "c", "d"]);
    apply(&mut t, TabOp::Activate { tab: Some("b".into()) });
    apply(
        &mut t,
        TabOp::Close {
            tabs: vec!["b".into(), "c".into()],
        },
    );
    assert_eq!(order(&t), ["a", "d"]);
    assert_eq!(t.active.as_deref(), Some("d"));
    apply(&mut t, TabOp::CloseTile { tile: "d-1".into() });
    assert_eq!(order(&t), ["a"]);
    assert_eq!(t.active.as_deref(), Some("a"));
}

#[test]
fn renaming_and_clearing_an_alias() {
    let mut t = tabs(&["a"]);
    let rename = |alias: Option<&str>| TabOp::Rename {
        tab: "a".into(),
        alias: alias.map(Into::into),
    };
    apply(&mut t, rename(Some("  🎮 my tab ")));
    assert_eq!(t.tabs[0].label(), "🎮 my tab");
    apply(&mut t, rename(Some("")));
    assert_eq!(t.tabs[0].label(), "A");
}

#[test]
fn moving_a_tab() {
    let mut t = tabs(&["a", "b", "c"]);
    let mv = |tab: &str, before: Option<&str>| TabOp::Move {
        tab: tab.into(),
        before: before.map(Into::into),
        group: None,
    };
    apply(&mut t, mv("c", Some("a")));
    assert_eq!(order(&t), ["c", "a", "b"]);
    apply(&mut t, mv("c", None));
    assert_eq!(order(&t), ["a", "b", "c"]);
}

/// V108-F07 Moving a tab one place with the keyboard is a `Move` before its new neighbour,
/// and the new order is what the store holds.
#[test]
fn moving_a_tab_one_place_keeps_the_new_order() {
    let mut t = tabs(&["a", "b", "c"]);
    let mv = |tab: &str, before: Option<&str>| TabOp::Move {
        tab: tab.into(),
        before: before.map(Into::into),
        group: None,
    };
    apply(&mut t, mv("a", Some("c")));
    assert_eq!(order(&t), ["b", "a", "c"]);
    apply(&mut t, mv("c", Some("a")));
    assert_eq!(order(&t), ["b", "c", "a"]);
}

#[test]
fn groups_keep_their_tabs_together() {
    let mut t = tabs(&["a", "b", "c", "d"]);
    let g = apply(
        &mut t,
        TabOp::NewGroup {
            tabs: vec!["a".into(), "c".into()],
            name: "games".into(),
            color: GroupColor::Blue,
        },
    )
    .unwrap();
    assert_eq!(order(&t), ["a", "c", "b", "d"]);
    apply(
        &mut t,
        TabOp::Group {
            tabs: vec!["d".into()],
            group: Some(g.clone()),
        },
    );
    assert_eq!(order(&t), ["a", "c", "d", "b"]);

    // Dragged out of the group and dropped at the end.
    apply(
        &mut t,
        TabOp::Move {
            tab: "a".into(),
            before: None,
            group: None,
        },
    );
    assert_eq!(order(&t), ["c", "d", "b", "a"]);

    apply(
        &mut t,
        TabOp::EditGroup {
            group: g.clone(),
            name: Some("fps".into()),
            color: None,
            collapsed: Some(true),
        },
    );
    assert_eq!((t.groups[0].name.as_str(), t.groups[0].collapsed), ("fps", true));
    assert_eq!(t.groups[0].color, GroupColor::Blue);

    apply(&mut t, TabOp::Ungroup { group: g });
    assert!(t.groups.is_empty());
    assert!(t.tabs.iter().all(|x| x.group.is_none()));
    let none = TabOp::NewGroup {
        tabs: vec!["zz".into()],
        name: String::new(),
        color: GroupColor::Red,
    };
    assert_eq!(t.apply(none, &mut counter()), Err(NO_TABS));
}

#[test]
fn empty_groups_disappear() {
    let mut t = tabs(&["a", "b"]);
    apply(
        &mut t,
        TabOp::NewGroup {
            tabs: vec!["a".into()],
            name: "x".into(),
            color: GroupColor::Red,
        },
    );
    apply(&mut t, TabOp::Close { tabs: vec!["a".into()] });
    assert!(t.groups.is_empty());
}

#[test]
fn tiles_move_beside_or_swap_with_others() {
    let mut t = tabs(&["a", "b"]);
    add(&mut t, "c", Some("a"));
    let tile_of = |t: &Tabs, login: &str| t.tiles().find(|x| x.channel.login == login).unwrap().id.clone();
    let mv = |t: &mut Tabs, from: &str, to: &str, zone: Zone| {
        let op = TabOp::MoveTile {
            tile: tile_of(t, from),
            target: tile_of(t, to),
            zone,
        };
        apply(t, op);
    };

    // Tab b's only tile moves below a: tab b closes.
    mv(&mut t, "b", "a", Zone::Bottom);
    assert_eq!(order(&t), ["a"]);
    assert_eq!(layout(&t.tabs[0]), [vec!["a", "b"], vec!["c"]]);
    let sizes: Vec<f32> = t.tabs[0].columns[0].tiles.iter().map(|x| x.size).collect();
    assert_eq!(sizes, [1.0, 1.0]);

    mv(&mut t, "c", "a", Zone::Top);
    assert_eq!(layout(&t.tabs[0]), [["c", "a", "b"]]);
    // V119-14 A full-height column is a side of the tab, not of one tile.
    let side = |t: &mut Tabs, from: &str, zone: Zone| {
        let op = TabOp::MoveToSide { tile: tile_of(t, from), tab: "a".into(), zone };
        apply(t, op);
    };
    side(&mut t, "b", Zone::Left);
    assert_eq!(layout(&t.tabs[0]), [vec!["b"], vec!["c", "a"]]);
    side(&mut t, "b", Zone::Right);
    assert_eq!(layout(&t.tabs[0]), [vec!["c", "a"], vec!["b"]]);
    mv(&mut t, "b", "c", Zone::Center);
    assert_eq!(layout(&t.tabs[0]), [vec!["b", "a"], vec!["c"]]);
    assert_eq!(t.active.as_deref(), Some("a"));
}

/// The tab's tree by channel: `[a / (b | c)]` is a on top, b and c side by side below, with shares.
fn drawn(t: &Tabs, tab: usize) -> String {
    fn go(n: &PanelNode, name: &dyn Fn(&str) -> String) -> String {
        match n {
            PanelNode::Panel { panel } => name(panel),
            PanelNode::Split { dir, parts, sizes } => {
                let by = if *dir == crate::schema::SplitDir::Row { " | " } else { " / " };
                let parts: Vec<String> =
                    parts.iter().zip(sizes).map(|(p, s)| format!("{}{:.0}", go(p, name), s * 100.0)).collect();
                format!("({})", parts.join(by))
            }
        }
    }
    let name = |id: &str| t.tabs[tab].tiles().find(|x| x.id == id).unwrap().channel.login.clone();
    t.tabs[tab].tree.as_ref().map_or_else(|| "columns".into(), |n| go(n, &name))
}

/// V119-14 The owner's drawing: the large one keeps the whole width, and what is dropped beside a
/// tile below it shares that row instead of becoming a column of full height.
#[test]
fn v119_14_tiles_below_a_large_one_stand_side_by_side() {
    let mut t = tabs(&["a"]);
    for c in ["b", "c", "d"] {
        add(&mut t, c, Some("a"));
    }
    let id = |t: &Tabs, login: &str| t.tiles().find(|x| x.channel.login == login).unwrap().id.clone();
    let mv = |t: &mut Tabs, from: &str, to: &str, zone: Zone| {
        let op = TabOp::MoveTile { tile: id(t, from), target: id(t, to), zone };
        apply(t, op);
    };
    let side = |t: &mut Tabs, tile: &str, zone: Zone| {
        let op = TabOp::MoveToSide { tile: id(t, tile), tab: "a".into(), zone };
        apply(t, op);
    };
    side(&mut t, "a", Zone::Top);
    assert_eq!(drawn(&t, 0), "(a50 / (b33 | c33 | d33)50)");
    // The way there by hand, from one column.
    for (x, y) in [("b", "a"), ("c", "b"), ("d", "c")] {
        mv(&mut t, x, y, Zone::Bottom);
    }
    assert_eq!((drawn(&t, 0).as_str(), layout(&t.tabs[0])), ("columns", vec![vec!["a", "b", "c", "d"]]));
    mv(&mut t, "c", "b", Zone::Right);
    assert_eq!(drawn(&t, 0), "(a33 / (b50 | c50)33 / d33)");
    mv(&mut t, "d", "c", Zone::Right);
    assert_eq!(drawn(&t, 0), "(a50 / (b33 | c33 | d33)50)");

    // Dividers, a swap, the disk.
    let mut tree = t.tabs[0].tree.clone().unwrap();
    if let PanelNode::Split { sizes, .. } = &mut tree {
        *sizes = vec![0.6, 0.4];
    }
    apply(&mut t, TabOp::ResizeTree { tab: "a".into(), tree: tree.clone() });
    mv(&mut t, "a", "c", Zone::Center);
    assert_eq!(drawn(&t, 0), "(c60 / (b33 | a33 | d33)40)");
    let back: Tabs = serde_json::from_value(serde_json::to_value(&t).unwrap()).unwrap();
    assert_eq!(drawn(&back, 0), drawn(&t, 0));

    // Another channel joins the row below; closing and sending away close the gap.
    add(&mut t, "e", Some("a"));
    assert_eq!(drawn(&t, 0), "(c60 / (b25 | a25 | d25 | e25)40)");
    apply(&mut t, TabOp::ResizeTree { tab: "a".into(), tree });
    assert_eq!(drawn(&t, 0), "(c60 / (b25 | a25 | d25 | e25)40)", "made for other tiles: ignored");
    let gone = id(&t, "b");
    apply(&mut t, TabOp::CloseTile { tile: gone });
    let away = id(&t, "e");
    apply(&mut t, TabOp::Detach { tile: away, before: None });
    assert_eq!(drawn(&t, 0), "(c60 / (a50 | d50)40)");
    // Back from the other tab, on a side of a tile here.
    mv(&mut t, "e", "a", Zone::Left);
    assert_eq!((drawn(&t, 0).as_str(), t.tabs.len()), ("(c60 / (e33 | a33 | d33)40)", 1));
    let (d, a) = (id(&t, "d"), id(&t, "a"));
    apply(&mut t, TabOp::CloseTile { tile: d });
    apply(&mut t, TabOp::CloseTile { tile: a });
    assert_eq!((drawn(&t, 0).as_str(), layout(&t.tabs[0])), ("columns", vec![vec!["c", "e"]]));
    assert_eq!(t.tabs[0].columns[0].tiles[0].size, 1.2);
}

/// V119-13 Kept with the tab, and only written when folded.
#[test]
fn v119_13_the_bars_of_a_tab_fold_together() {
    let mut t = tabs(&["a", "b"]);
    apply(&mut t, TabOp::FoldBars { tab: "a".into(), folded: true });
    add(&mut t, "c", Some("a"));
    let raw = serde_json::to_value(&t).unwrap();
    assert_eq!((raw["tabs"][0]["barsFolded"].as_bool(), raw["tabs"][1].get("barsFolded")), (Some(true), None));
    let mut back: Tabs = serde_json::from_value(raw).unwrap();
    assert!(back.tabs[0].bars_folded);
    apply(&mut back, TabOp::FoldBars { tab: "a".into(), folded: false });
    assert!(!back.tabs[0].bars_folded);
}

/// V119-14 A ready-made layout and Reset layout end a free one, and a damaged one is repaired.
#[test]
fn v119_14_a_free_layout_ends_and_heals() {
    let mut t = tabs(&["a"]);
    for c in ["b", "c"] {
        add(&mut t, c, Some("a"));
    }
    let ids: Vec<String> = t.tabs[0].tiles().map(|x| x.id.clone()).collect();
    let free = |t: &mut Tabs| apply(t, TabOp::MoveToSide { tile: ids[0].clone(), tab: "a".into(), zone: Zone::Top });
    free(&mut t);
    assert_eq!(drawn(&t, 0), "(a50 / (b50 | c50)50)");
    apply(&mut t, TabOp::ResetLayout { tab: "a".into() });
    assert_eq!((drawn(&t, 0).as_str(), layout(&t.tabs[0])), ("columns", vec![vec!["a"], vec!["b"], vec!["c"]]));
    free(&mut t);
    let columns = vec![ArrangedColumn { size: 1.0, tiles: ids.clone() }];
    apply(&mut t, TabOp::Arrange { tab: "a".into(), columns });
    assert_eq!((drawn(&t, 0).as_str(), layout(&t.tabs[0])), ("columns", vec![vec!["a", "b", "c"]]));
    free(&mut t);
    let mut raw = serde_json::to_value(&t).unwrap();
    raw["tabs"][0]["tree"] = serde_json::json!({"dir": "column", "sizes": [1, 1], "parts": [{"panel": ids[1]}, {"dir": "row", "sizes": [0, 1], "parts": [{"panel": "gone"}, {"panel": ids[1]}]}]});
    let mut hurt: Tabs = serde_json::from_value(raw).unwrap();
    hurt.sanitize();
    assert_eq!(hurt.tabs[0].tiles().count(), 3, "every tile is still there");
}

#[test]
fn tiles_detach_into_tabs_and_back() {
    let mut t = tabs(&["a", "b"]);
    add(&mut t, "c", Some("a"));
    let c = t.tabs[0].columns[1].tiles[0].id.clone();

    let id = apply(
        &mut t,
        TabOp::Detach {
            tile: c.clone(),
            before: Some("b".into()),
        },
    )
    .unwrap();
    assert_eq!(order(&t), ["a", id.as_str(), "b"]);
    assert_eq!(t.active.as_deref(), Some(id.as_str()));

    apply(&mut t, TabOp::SendTile { tile: c, tab: "b".into() });
    assert_eq!(order(&t), ["a", "b"]);
    assert_eq!(layout(&t.tabs[1]), [["b"], ["c"]]);
    // What stays behind fills its tab again.
    assert_eq!(t.tabs[0].columns[0].size, 1.0);
    assert_eq!(t.active.as_deref(), Some("b"));

    // A tab's only tile "detached" just moves the tab.
    apply(
        &mut t,
        TabOp::Detach {
            tile: "a-1".into(),
            before: None,
        },
    );
    assert_eq!(order(&t), ["b", "a"]);
}

#[test]
fn resizing_needs_the_same_layout() {
    let mut t = tabs(&["a"]);
    add(&mut t, "c", Some("a"));
    let resize = |columns: Vec<f32>, rows: Vec<Vec<f32>>| TabOp::Resize {
        tab: "a".into(),
        columns,
        rows,
    };
    let share = |t: &Tabs| t.tabs[0].columns[0].size / t.tabs[0].columns[1].size;
    apply(&mut t, resize(vec![2.0, 1.0], vec![vec![1.0], vec![1.0]]));
    assert!((share(&t) - 2.0).abs() < 1e-5);
    apply(&mut t, resize(vec![9.0], vec![vec![1.0]]));
    assert!((share(&t) - 2.0).abs() < 1e-5);

    apply(
        &mut t,
        TabOp::Ratio {
            tile: "a-1".into(),
            ratio: 0.4,
        },
    );
    assert_eq!((t.tabs[0].columns[0].tiles[0].ratio, t.last_ratio), (0.4, 0.4));

    apply(&mut t, TabOp::Sound { tile: "a-1".into(), volume: 0.8, muted: true, boost: false });
    let tile = &t.tabs[0].columns[0].tiles[0];
    assert_eq!((tile.volume, tile.muted, t.last_volume), (0.8, true, 0.8));
    apply(&mut t, TabOp::Sound { tile: "a-1".into(), volume: 7.0, muted: false, boost: false });
    assert_eq!(t.tabs[0].columns[0].tiles[0].volume, 1.0, "clamped");

    // V105-10 The boost lifts the cap to 500 % and keeps new tiles at 100 % at most.
    apply(&mut t, TabOp::Sound { tile: "a-1".into(), volume: 3.0, muted: false, boost: true });
    let tile = &t.tabs[0].columns[0].tiles[0];
    assert_eq!((tile.volume, tile.boost, t.last_volume), (3.0, true, 1.0));
    apply(&mut t, TabOp::Sound { tile: "a-1".into(), volume: 9.0, muted: false, boost: true });
    assert_eq!(t.tabs[0].columns[0].tiles[0].volume, 5.0);
    apply(&mut t, TabOp::Sound { tile: "a-1".into(), volume: 3.0, muted: false, boost: false });
    assert_eq!(t.tabs[0].columns[0].tiles[0].volume, 1.0);
}

#[test]
fn feeds_and_filters() {
    let mut t = Tabs::default();
    apply(&mut t, TabOp::AddFeed { name: " Pings ".into(), kind: None });
    let tile = &t.tabs[0].columns[0].tiles[0];
    assert_eq!((tile.feed.as_deref(), tile.show.player), (Some("Pings"), false));
    assert!(t.channel_ids().is_empty(), "feeds have no channel");
    let id = tile.id.clone();
    apply(&mut t, TabOp::Filters { tile: id, filters: vec!["f1".into(), "f1".into()] });
    assert_eq!(t.tabs[0].columns[0].tiles[0].filters, ["f1"]);
    let mut fresh = || "x".to_owned();
    assert!(t.apply(TabOp::AddFeed { name: " ".into(), kind: None }, &mut fresh).is_err());
}

#[test]
fn feed_kinds() {
    let mut t = Tabs::default();
    for (kind, label) in [(FeedKind::Live, "Live notifications"), (FeedKind::Automod, "AutoMod"), (FeedKind::Whispers, "Whispers")] {
        let id = apply(&mut t, TabOp::AddFeed { name: "ignored".into(), kind: Some(kind) }).unwrap();
        let tile = &t.tab(&id).unwrap().columns[0].tiles[0];
        assert_eq!((tile.feed.as_deref(), tile.feed_kind), (Some(label), kind));
    }
    let mut c = counter();
    assert!(t.apply(TabOp::AddFeed { name: "x".into(), kind: Some(FeedKind::Live) }, &mut c).is_err(), "one per kind");
    apply(&mut t, TabOp::AddFeed { name: " Pings ".into(), kind: None });
    assert!(t.apply(TabOp::AddFeed { name: "pings".into(), kind: Some(FeedKind::Rules) }, &mut c).is_err(), "one per name");
    assert!(t.apply(TabOp::AddFeed { name: "Other".into(), kind: None }, &mut c).is_ok());

    let tile: Tile = serde_json::from_str(r#"{"id":"a","feed":"Pings"}"#).unwrap();
    assert_eq!(tile.feed_kind, FeedKind::Rules);
    let tile: Tile = serde_json::from_str(r#"{"id":"a","feed":"Pings","feedKind":"bogus"}"#).unwrap();
    assert_eq!(tile.feed_kind, FeedKind::Rules);
    let tile: Tile = serde_json::from_str(r#"{"id":"a","feed":"Live","feedKind":"live"}"#).unwrap();
    assert_eq!(tile.feed_kind, FeedKind::Live);

    let mut tile = Tile { feed_kind: FeedKind::Live, ..Tile::default() };
    super::super::sanitize_tile(&mut tile);
    assert_eq!(tile.feed.as_deref(), Some("Live notifications"));
    let mut tile = Tile { feed_kind: FeedKind::Live, channel: channel("a"), ..Tile::default() };
    tile.channel.id = "1".into();
    super::super::sanitize_tile(&mut tile);
    assert_eq!((tile.feed.as_deref(), tile.feed_kind), (None, FeedKind::Rules));
}

#[test]
fn ops_parse_from_the_ui() {
    let op: TabOp = serde_json::from_str(r#"{"op":"moveTile","tile":"x","target":"y","zone":"left"}"#).unwrap();
    assert!(matches!(op, TabOp::MoveTile { zone: Zone::Left, .. }));
    let op: TabOp = serde_json::from_str(r#"{"op":"activate","tab":null}"#).unwrap();
    assert!(matches!(op, TabOp::Activate { tab: None }));
    let op: TabOp = serde_json::from_str(r#"{"op":"chatSide","tile":"x","side":"bottom"}"#).unwrap();
    assert!(matches!(op, TabOp::ChatSide { side: Some(ChatPosition::Bottom), .. }));
    let op: TabOp = serde_json::from_str(r#"{"op":"arrange","tab":"t","columns":[{"size":3,"tiles":["x"]}]}"#).unwrap();
    assert!(matches!(op, TabOp::Arrange { columns, .. } if columns[0].tiles == ["x"]));
}

#[test]
fn dragged_chat_sides_stay_per_tile_until_reset() {
    let mut t = tabs(&["a", "b"]);
    add(&mut t, "c", Some("a"));
    let side = |t: &Tabs, tab: usize, col: usize| t.tabs[tab].columns[col].tiles[0].chat_side;
    let (a1, c) = (t.tabs[0].columns[0].tiles[0].id.clone(), t.tabs[0].columns[1].tiles[0].id.clone());
    let b1 = t.tabs[1].columns[0].tiles[0].id.clone();
    for (tile, s) in [(&a1, ChatPosition::Bottom), (&b1, ChatPosition::Left)] {
        apply(&mut t, TabOp::ChatSide { tile: tile.clone(), side: Some(s) });
    }
    // V102-23 Moving one chat leaves the others where they were.
    assert_eq!((side(&t, 0, 0), side(&t, 0, 1)), (Some(ChatPosition::Bottom), None));

    // It goes with its tile when tiles swap, and is kept on disk.
    apply(&mut t, TabOp::MoveTile { tile: c, target: a1, zone: Zone::Center });
    assert_eq!((side(&t, 0, 0), side(&t, 0, 1)), (None, Some(ChatPosition::Bottom)));
    let back: Tabs = serde_json::from_value(serde_json::to_value(&t).unwrap()).unwrap();
    assert_eq!(side(&back, 0, 1), Some(ChatPosition::Bottom));

    // V102-26 The mod view's divider is kept with the tile too, and reset with it.
    apply(&mut t, TabOp::ModviewShare { tile: b1.clone(), share: Some(0.6) });
    let share = |t: &Tabs, tab: usize| t.tabs[tab].columns[0].tiles[0].modview_share;
    assert_eq!(share(&t, 1), Some(0.6));
    apply(&mut t, TabOp::ModviewShare { tile: b1.clone(), share: Some(7.0) });
    assert_eq!(share(&t, 1), Some(0.9), "clamped");
    let op: TabOp = serde_json::from_str(r#"{"op":"modviewShare","tile":"x","share":null}"#).unwrap();
    assert!(matches!(op, TabOp::ModviewShare { share: None, .. }));

    apply(&mut t, TabOp::ResetLayout { tab: "a".into() });
    assert_eq!((side(&t, 0, 0), side(&t, 0, 1)), (None, None));
    assert_eq!(side(&t, 1, 0), Some(ChatPosition::Left), "only that tab");
    apply(&mut t, TabOp::ResetLayout { tab: "b".into() });
    assert_eq!(share(&t, 1), None);
    let mut fresh = || "x".to_owned();
    assert!(t.apply(TabOp::ResetLayout { tab: "gone".into() }, &mut fresh).is_err());
}

#[test]
fn hand_made_panel_layouts_are_kept_per_tile_until_reset() {
    let mut t = tabs(&["a"]);
    let tile = t.tabs[0].columns[0].tiles[0].id.clone();
    let op: TabOp = serde_json::from_value(serde_json::json!({
        "op": "layout", "tile": tile,
        "layout": {"dir": "row", "parts": [{"panel": "modview"}, {"dir": "column", "parts": [{"panel": "stream"}, {"panel": "chat"}], "sizes": [3, 1]}], "sizes": [1, 1]}
    }))
    .unwrap();
    apply(&mut t, op);
    let layout = |t: &Tabs| t.tabs[0].columns[0].tiles[0].layout.clone();
    // V103-05 Stored as given, sizes made shares.
    let Some(crate::schema::PanelNode::Split { parts, sizes, .. }) = layout(&t) else { panic!() };
    assert_eq!((parts.len(), sizes), (2, vec![0.5, 0.5]));
    let back: Tabs = serde_json::from_value(serde_json::to_value(&t).unwrap()).unwrap();
    assert_eq!(layout(&back), layout(&t));
    apply(&mut t, TabOp::ResetLayout { tab: "a".into() });
    assert_eq!(layout(&t), None);
}

#[test]
fn a_bad_chat_look_number_does_not_fail_the_tabs() {
    // V108-N19
    let t: Tabs = serde_json::from_value(serde_json::json!({
        "tabs": [
            {"id": "a", "look": {"chatSize": 300, "emoteSize": 120}},
            {"id": "b", "look": {"chatSize": -5, "emoteSize": -1}},
            {"id": "c", "look": {"chatSize": "big", "emoteSize": 70000}},
        ]
    }))
    .unwrap();
    assert_eq!(t.tabs.len(), 3);
    assert_eq!(t.tabs[0].look, TabLook { chat_size: None, emote_size: Some(120) });
    assert!(t.tabs[1].look.is_default() && t.tabs[2].look.is_default());
}

#[test]
fn a_tabs_chat_look_is_kept_clamped_and_resettable() {
    // V108-N19
    let mut t = tabs(&["a", "b"]);
    assert!(t.tabs[0].look.is_default());
    let op: TabOp = serde_json::from_value(serde_json::json!({
        "op": "look", "tab": "a", "look": {"chatSize": 18, "emoteSize": 150}
    }))
    .unwrap();
    apply(&mut t, op);
    assert_eq!(t.tabs[0].look, TabLook { chat_size: Some(18), emote_size: Some(150) });
    assert!(t.tabs[1].look.is_default(), "only that tab");

    let back: Tabs = serde_json::from_value(serde_json::to_value(&t).unwrap()).unwrap();
    assert_eq!(back.tabs[0].look, t.tabs[0].look);
    assert_eq!(back.tabs[0].id, "a", "uid stays");

    apply(&mut t, TabOp::Look { tab: "a".into(), look: TabLook { chat_size: Some(99), emote_size: Some(1) } });
    t.sanitize();
    assert_eq!(t.tabs[0].look, TabLook { chat_size: Some(32), emote_size: Some(50) });

    apply(&mut t, TabOp::Look { tab: "a".into(), look: TabLook::default() });
    assert!(t.tabs[0].look.is_default());
    let mut fresh = || "x".to_owned();
    assert!(t.apply(TabOp::Look { tab: "gone".into(), look: TabLook::default() }, &mut fresh).is_err());
}

#[test]
fn old_tab_files_load_without_a_look() {
    // V108-N19 A file from before the field: the same tab, the default look.
    let old = serde_json::json!({
        "tabs": [{"id": "t1", "alias": "Mine", "columns": [{"size": 1.0, "tiles": [
            {"id": "x1", "channel": {"id": "u1", "login": "xqc", "name": "xQc"}}
        ]}]}]
    });
    let t: Tabs = serde_json::from_value(old).unwrap();
    assert_eq!(t.tabs[0].id, "t1");
    assert_eq!(t.tabs[0].alias.as_deref(), Some("Mine"));
    assert!(t.tabs[0].look.is_default());
    assert_eq!(t.tabs[0].columns[0].tiles[0].id, "x1");
}

fn add_into(t: &mut Tabs, tab: &str, logins: &[&str]) -> Result<Option<String>, TabError> {
    let op = TabOp::AddInto {
        tab: tab.into(),
        channels: logins.iter().map(|l| channel(l)).collect(),
        show: TileShow { player: true, chat: false },
        account: Some("me".into()),
    };
    t.apply(op, &mut counter())
}

#[test]
fn stream_together_fills_the_tab_as_a_grid() {
    let mut t = tabs(&["a"]);
    let tab = add(&mut t, "host", None);
    // One stream plus two: three side by side.
    add_into(&mut t, &tab, &["b", "c"]).unwrap();
    let it = t.tabs.iter().find(|x| x.id == tab).unwrap();
    assert_eq!(layout(it), [vec!["host"], vec!["b"], vec!["c"]]);
    let b = &it.columns[1].tiles[0];
    assert!(b.show.player && !b.show.chat, "video only");
    assert!(b.muted, "the host keeps the sound");
    assert_eq!(b.account.as_deref(), Some("me"));
    assert_eq!(t.active.as_deref(), Some(tab.as_str()));
    assert!(!t.last_show.player, "new tabs still start as the user last picked");
    // Two more: five tiles want three columns, so they go under the shortest, leftmost first.
    add_into(&mut t, &tab, &["d", "e"]).unwrap();
    let it = t.tabs.iter().find(|x| x.id == tab).unwrap();
    assert_eq!(layout(it), [vec!["host", "d"], vec!["b", "e"], vec!["c"]]);
    let col = &it.columns[0];
    assert!((col.tiles[0].size - col.tiles[1].size).abs() < 1e-4, "even rows");
}

#[test]
fn stream_together_skips_channels_already_there_and_stops_at_nine() {
    let mut t = tabs(&["a"]);
    let tab = add(&mut t, "host", None);
    assert_eq!(add_into(&mut t, &tab, &["host", "host"]), Err(NO_CHANNELS));
    add_into(&mut t, &tab, &["b", "b", "host"]).unwrap();
    let it = t.tabs.iter().find(|x| x.id == tab).unwrap();
    assert_eq!(layout(it), [vec!["host"], vec!["b"]]);
    let many: Vec<String> = (0..12).map(|i| format!("p{i}")).collect();
    let refs: Vec<&str> = many.iter().map(String::as_str).collect();
    add_into(&mut t, &tab, &refs).unwrap();
    let it = t.tabs.iter().find(|x| x.id == tab).unwrap();
    assert_eq!(it.columns.iter().map(|c| c.tiles.len()).sum::<usize>(), MAX_MULTI);
    assert_eq!(it.columns.len(), 3);
    assert_eq!(add_into(&mut t, &tab, &["late"]), Err(NO_CHANNELS));
    assert_eq!(add_into(&mut t, "nope", &["x"]), Err(GONE_TAB));
}

fn ids(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn pinned_tabs_move_to_the_front_in_pin_order() {
    let mut t = tabs(&["a", "b", "c", "d"]);
    apply(&mut t, TabOp::Pin { tabs: ids(&["c"]), pinned: true });
    apply(&mut t, TabOp::Pin { tabs: ids(&["b"]), pinned: true });
    assert_eq!(order(&t), ["c", "b", "a", "d"]);
    // Dragging an unpinned tab to the front, or a pinned one to the back, doesn't leave the block.
    apply(&mut t, TabOp::Move { tab: "d".into(), before: Some("c".into()), group: None });
    assert_eq!(order(&t), ["c", "b", "d", "a"]);
    apply(&mut t, TabOp::Move { tab: "c".into(), before: None, group: None });
    assert_eq!(order(&t), ["b", "c", "d", "a"]);
    // Unpinning keeps it at the front of the unpinned.
    apply(&mut t, TabOp::Pin { tabs: ids(&["b"]), pinned: false });
    assert_eq!(order(&t), ["c", "b", "d", "a"]);
    assert!(!t.tabs[1].pinned && t.tabs[0].pinned);
}

#[test]
fn pins_stay_inside_their_group_and_survive_a_round_trip() {
    let mut t = tabs(&["a", "b", "c"]);
    apply(&mut t, TabOp::NewGroup { tabs: ids(&["a", "b", "c"]), name: "g".into(), color: GroupColor::Blue });
    apply(&mut t, TabOp::Pin { tabs: ids(&["c"]), pinned: true });
    assert_eq!(order(&t), ["c", "a", "b"]);
    assert!(t.tabs.iter().all(|x| x.group.is_some()));
    let back: Tabs = serde_json::from_value(serde_json::to_value(&t).unwrap()).unwrap();
    assert_eq!(back, t);
    assert!(back.tabs[0].pinned);
}

#[test]
fn pinning_keeps_a_group_where_it_is() {
    let mut t = tabs(&["a", "b", "c", "d"]);
    apply(&mut t, TabOp::NewGroup { tabs: ids(&["b"]), name: "g".into(), color: GroupColor::Blue });
    apply(&mut t, TabOp::NewGroup { tabs: ids(&["c", "d"]), name: "h".into(), color: GroupColor::Red });
    apply(&mut t, TabOp::Pin { tabs: ids(&["b"]), pinned: true });
    assert_eq!(order(&t), ["a", "b", "c", "d"]);
    apply(&mut t, TabOp::Pin { tabs: ids(&["c", "d"]), pinned: true });
    assert_eq!(order(&t), ["a", "b", "c", "d"]);
    apply(&mut t, TabOp::Pin { tabs: ids(&["a"]), pinned: true });
    assert_eq!(order(&t), ["a", "b", "c", "d"]);
}

#[test]
fn a_tab_colour_is_set_cleared_and_kept_apart_from_its_group() {
    let mut t = tabs(&["a", "b"]);
    apply(&mut t, TabOp::NewGroup { tabs: ids(&["a"]), name: "g".into(), color: GroupColor::Blue });
    apply(&mut t, TabOp::Colour { tabs: ids(&["a", "b"]), color: Some(GroupColor::Red) });
    assert!(t.tabs.iter().all(|x| x.color == Some(GroupColor::Red)));
    assert_eq!(t.groups[0].color, GroupColor::Blue);
    apply(&mut t, TabOp::Colour { tabs: ids(&["a"]), color: None });
    assert_eq!((t.tabs[0].color, t.tabs[1].color), (None, Some(GroupColor::Red)));
    assert!(t.apply(TabOp::Colour { tabs: ids(&["gone"]), color: None }, &mut counter()).is_err());
}

#[test]
fn old_tab_files_load_unpinned_and_uncoloured() {
    let tab: Tab = serde_json::from_str(r#"{"id":"x","columns":[]}"#).unwrap();
    assert!(!tab.pinned && tab.color.is_none());
}

/// V115-P1 What Sort tabs did before `Order`: one `Move` per step (in the tab's own group), the
/// first tab out of place before the one sitting there, until the bar matches or a move changes
/// nothing. Returns how many moves it sent.
fn moves_one_by_one(t: &mut Tabs, want: &[String]) -> usize {
    let mut sent = 0;
    for _ in 0..=want.len() {
        let now: Vec<String> = order(t).into_iter().map(str::to_owned).collect();
        let mut goal: Vec<String> = want.iter().filter(|id| now.contains(id)).cloned().collect();
        goal.extend(now.iter().filter(|id| !want.contains(id)).cloned());
        let Some(at) = now.iter().zip(&goal).position(|(n, g)| n != g) else {
            return sent;
        };
        let group = t.tab(&goal[at]).unwrap().group.clone();
        apply(t, TabOp::Move { tab: goal[at].clone(), before: Some(now[at].clone()), group });
        sent += 1;
        if order(t) == now.iter().map(String::as_str).collect::<Vec<_>>() {
            return sent;
        }
    }
    sent
}

/// A bar with two groups, pinned tabs loose and in a group, and loose tabs between.
fn mixed() -> Tabs {
    let mut t = tabs(&["a", "b", "c", "d", "e", "f", "g", "h", "i"]);
    apply(&mut t, TabOp::NewGroup { tabs: ids(&["c", "d", "e"]), name: "g".into(), color: GroupColor::Blue });
    apply(&mut t, TabOp::NewGroup { tabs: ids(&["g", "h"]), name: "h".into(), color: GroupColor::Red });
    apply(&mut t, TabOp::Pin { tabs: ids(&["b", "d"]), pinned: true });
    t
}

#[test]
fn ordering_at_once_equals_the_moves_one_by_one() {
    let base = mixed();
    let bar: Vec<String> = order(&base).into_iter().map(str::to_owned).collect();
    // Every rotation and its reverse, plus lists with closed and missing ids.
    let mut wants: Vec<Vec<String>> = Vec::new();
    for k in 0..bar.len() {
        let mut w = bar.clone();
        w.rotate_left(k);
        wants.push(w.clone());
        w.reverse();
        wants.push(w);
    }
    wants.push(ids(&["i", "gone", "a", "h"]));
    wants.push(ids(&["e", "e", "c", "f"]));
    wants.push(Vec::new());
    for want in wants {
        let mut one = base.clone();
        moves_one_by_one(&mut one, &want);
        let mut all = base.clone();
        apply(&mut all, TabOp::Order { ids: want.clone() });
        assert_eq!(all, one, "order {want:?}");
    }
}

#[test]
fn ordering_sorts_inside_groups_and_skips_closed_tabs() {
    let mut t = mixed();
    assert_eq!(order(&t), ["b", "a", "d", "c", "e", "f", "g", "h", "i"]);
    // Z-A as Sort tabs asks for it: pins in place, groups sorted inside, loose tabs around them.
    apply(&mut t, TabOp::Order { ids: ids(&["b", "i", "d", "e", "c", "gone", "f", "h", "g", "a"]) });
    assert_eq!(order(&t), ["b", "i", "d", "e", "c", "f", "h", "g", "a"]);
    assert!(t.tab("gone").is_none());
    let same = t.clone();
    apply(&mut t, TabOp::Order { ids: order(&same).into_iter().map(str::to_owned).collect() });
    assert_eq!(t, same);
}

// captions-ui
#[test]
fn captions_belong_to_one_tile() {
    let mut t = tabs(&["a", "b"]);
    t.sanitize();
    let before = t.clone();
    let look = crate::schema::CaptionLook { size: Some(4.0), ..Default::default() };
    apply(&mut t, TabOp::Captions { tile: "a-1".into(), enabled: true, look: Some(look) });
    let tile = &t.tabs[0].columns[0].tiles[0];
    assert!(tile.captions);
    assert_eq!(tile.caption_look.as_ref().unwrap().size, Some(3.0));
    assert_eq!(t.tabs[1], before.tabs[1]);
    apply(&mut t, TabOp::Captions { tile: "a-1".into(), enabled: false, look: None });
    assert_eq!(t, before);
}

fn arrange_op(tab: &str, columns: &[(f32, &[&str])]) -> TabOp {
    TabOp::Arrange {
        tab: tab.into(),
        columns: columns
            .iter()
            .map(|(size, tiles)| ArrangedColumn { size: *size, tiles: ids(tiles) })
            .collect(),
    }
}

#[test]
fn a_layout_moves_every_tile_and_changes_nothing_else() {
    let mut t = tabs(&["a"]);
    let tab = add(&mut t, "host", None);
    add_into(&mut t, &tab, &["b", "c", "d"]).unwrap();
    let id = |t: &Tabs, login: &str| t.tab(&tab).unwrap().tiles().find(|x| x.channel.login == login).unwrap().id.clone();
    let [h, b, c, d] = ["host", "b", "c", "d"].map(|l| id(&t, l));
    let c_tile = c.clone();
    apply(&mut t, TabOp::Sound { tile: c_tile, volume: 0.3, muted: false, boost: false });
    apply(&mut t, TabOp::Activate { tab: Some("a".into()) });
    let before: Vec<Tile> = t.tab(&tab).unwrap().tiles().cloned().collect();

    apply(&mut t, arrange_op(&tab, &[(3.0, &[&c]), (1.0, &[&h, &b, &d])]));
    let it = t.tab(&tab).unwrap();
    assert_eq!(layout(it), [vec!["c"], vec!["host", "b", "d"]]);
    assert!((it.columns[0].size / it.columns[1].size - 3.0).abs() < 1e-4);
    for tile in it.tiles() {
        let was = before.iter().find(|x| x.id == tile.id).expect("ids stay");
        assert_eq!((tile.volume, tile.muted, &tile.channel.id, tile.show), (was.volume, was.muted, &was.channel.id, was.show));
        assert!((tile.size - 1.0).abs() < 1e-4, "even rows");
    }
    assert_eq!(t.active.as_deref(), Some("a"), "the tab on screen stays");

    // Another pick undoes it.
    apply(&mut t, arrange_op(&tab, &[(1.0, &[&h, &c]), (1.0, &[&b, &d])]));
    assert_eq!(layout(t.tab(&tab).unwrap()), [vec!["host", "c"], vec!["b", "d"]]);
}

#[test]
fn a_layout_for_other_tiles_is_ignored() {
    let mut t = tabs(&["a"]);
    let tab = add(&mut t, "host", None);
    add_into(&mut t, &tab, &["b"]).unwrap();
    let all: Vec<String> = t.tab(&tab).unwrap().tiles().map(|x| x.id.clone()).collect();
    let [h, b] = [all[0].as_str(), all[1].as_str()];
    let cases: [&[(f32, &[&str])]; 5] = [
        &[],
        &[(1.0, &[h])],
        &[(1.0, &[h, h])],
        &[(1.0, &[h, b]), (1.0, &[b])],
        &[(1.0, &[h, "a-1"])],
    ];
    for bad in cases {
        apply(&mut t, arrange_op(&tab, bad));
        assert_eq!(layout(t.tab(&tab).unwrap()), [vec!["host"], vec!["b"]], "{bad:?}");
    }
    // Sizes that make no sense are repaired, an empty column goes.
    apply(&mut t, arrange_op(&tab, &[(f32::NAN, &[b]), (1.0, &[]), (1.0, &[h])]));
    let it = t.tab(&tab).unwrap();
    assert_eq!(layout(it), [vec!["b"], vec!["host"]]);
    assert!(it.columns.iter().all(|c| c.size.is_finite() && c.size > 0.0));
    assert_eq!(t.apply(arrange_op("nope", &[]), &mut counter()), Err(GONE_TAB));
}

#[test]
fn v119_22_no_order_of_edits_loses_a_tile() {
    use std::collections::BTreeSet;
    let names = ["a", "b", "c", "d", "e", "f", "g", "h"];
    for seed in 1..=64u64 {
        let mut rng = seed;
        let mut pick = |n: usize| {
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
            (rng >> 32) as usize % n
        };
        let mut t = tabs(&names);
        let mut next = counter();
        let mut stack = Vec::new();
        let mut missing = BTreeSet::new();
        for step in 0..300 {
            let ids: Vec<String> = t
                .tabs
                .iter()
                .flat_map(|tab| tab.tiles().map(|x| x.id.clone()))
                .collect();
            if ids.is_empty() || !stack.is_empty() && pick(6) == 0 {
                let (id, closed) = stack.pop().unwrap();
                missing.remove(&id);
                t.restore(closed, &mut next);
            } else {
                let tile = ids[pick(ids.len())].clone();
                let target = ids[pick(ids.len())].clone();
                let zone = [Zone::Right, Zone::Top, Zone::Bottom, Zone::Left, Zone::Center][pick(5)];
                let tab = t.tabs[pick(t.tabs.len())].id.clone();
                let op = match pick(7) {
                    0 => TabOp::CloseTile { tile: tile.clone() },
                    1 => TabOp::Detach {
                        tile: tile.clone(),
                        before: None,
                    },
                    2 => TabOp::MoveToSide {
                        tile: tile.clone(),
                        tab,
                        zone,
                    },
                    _ => TabOp::MoveTile {
                        tile: tile.clone(),
                        target,
                        zone,
                    },
                };
                let closed = t.closing(&op);
                if !closed.is_empty() {
                    missing.insert(tile.clone());
                    stack.push((tile, closed));
                }
                t.apply(op, &mut next).unwrap();
            }
            t = serde_json::from_slice(&serde_json::to_vec(&t).unwrap()).unwrap();
            t.sanitize();
            let mut seen = missing.clone();
            for tab in &t.tabs {
                let mut ids = Vec::new();
                for x in tab.tiles() {
                    assert!(seen.insert(x.id.clone()));
                    ids.push(x.id.as_str());
                }
                if let Some(root) = &tab.tree {
                    let mut leaves = tree::leaves(root);
                    leaves.sort();
                    ids.sort();
                    assert_eq!(leaves, ids, "{seed}:{step}");
                }
            }
            assert_eq!(
                seen,
                names.iter().map(|s| format!("{s}-1")).collect(),
                "{seed}:{step}"
            );
        }
    }
}

#[test]
fn v119_22_a_broken_layout_hint_keeps_the_tabs() {
    let mut v = serde_json::to_value(tabs(&["a", "b"])).unwrap();
    v["tabs"][0]["tree"] = serde_json::json!({"dir":"row","parts":[{"panel":"a-1"}]});
    v["tabs"][1]["barsFolded"] = serde_json::json!("oops");
    assert_eq!(serde_json::from_value::<Tabs>(v).unwrap(), tabs(&["a", "b"]));
}
