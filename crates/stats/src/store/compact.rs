//! V115-ST1 Compaction: pieces of the same channel, category, kind and stream that touch
//! (gap <= 1 s in wall and media time) become one. `@login` keys become the id once
//! `channels.json` knows it. Totals stay equal.

use crate::piece::Piece;
use crate::side::Names;

const GAP_MS: i64 = 1_000;
const GAP_S: f64 = 1.0;

pub fn compact(mut pieces: Vec<Piece>, names: &Names) -> Vec<Piece> {
    for p in &mut pieces {
        let resolved = names.resolve(&p.c);
        if resolved != p.c {
            p.c = resolved.to_owned();
        }
    }
    pieces.sort_by(|x, y| (&x.c, &x.g, x.k, &x.t, x.s).cmp(&(&y.c, &y.g, y.k, &y.t, y.s)));
    let mut out: Vec<Piece> = Vec::with_capacity(pieces.len());
    for p in pieces {
        if let Some(last) = out.last_mut()
            && last.c == p.c
            && last.g == p.g
            && last.k == p.k
            && last.t == p.t
            && p.s >= last.s
            && p.s - last.e <= GAP_MS
            && p.s >= last.e - GAP_MS
            && media_touches(last, &p)
        {
            // Across a gap the length moves up, so the total stays the same.
            last.e = if p.s > last.e { last.e + p.ms() } else { last.e.max(p.e) };
            if let Some(b) = p.b {
                last.b = Some(last.b.map_or(b, |x| x.max(b)));
            }
            continue;
        }
        out.push(p);
    }
    out.sort_by_key(|p| p.s);
    out
}

fn media_touches(a: &Piece, b: &Piece) -> bool {
    match (a.b, b.a) {
        (Some(end), Some(start)) => (start - end).abs() <= GAP_S,
        (None, None) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::WatchKind;
    use crate::side::Name;

    fn p(c: &str, s: i64, e: i64, a: f64, b: f64) -> Piece {
        Piece { s, e, k: WatchKind::Live, c: c.into(), g: Some("G".into()), t: "1:5".into(), a: Some(a), b: Some(b) }
    }

    #[test]
    fn touching_pieces_merge_and_totals_stay_equal() {
        let pieces = vec![
            p("1", 0, 60_000, 0.0, 60.0),
            p("1", 60_500, 120_000, 60.5, 120.0),
            // A seek: media jumps, stays apart.
            p("1", 120_000, 180_000, 500.0, 560.0),
            // A gap in wall time.
            p("1", 300_000, 360_000, 680.0, 740.0),
        ];
        let before: i64 = pieces.iter().map(Piece::ms).sum();
        let out = compact(pieces, &Names::default());
        assert_eq!(out.len(), 3);
        assert_eq!((out[0].s, out[0].e, out[0].b), (0, 119_500, Some(120.0)));
        let after: i64 = out.iter().map(Piece::ms).sum();
        assert_eq!(before, after);
    }

    #[test]
    fn login_keys_become_ids() {
        let mut names = Names::default();
        names.channels.insert("7".into(), Name { login: "xqc".into(), name: "xQc".into(), avatar: None, seen: 0 });
        let out = compact(vec![p("@xqc", 0, 1_000, 0.0, 1.0)], &names);
        assert_eq!(out[0].c, "7");
    }
}
