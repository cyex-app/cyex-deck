//! `caption-bench build`: deterministic fixtures from FLEURS + synthetic signals
//! (benchmark-v1.md 2.3, 2.4), references, and `manifest.json`.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

use crate::synth::{self, Biquad};
use crate::wav;

pub const LANGS: [(&str, &str); 4] = [
    ("en", "en_us"),
    ("es", "es_419"),
    ("fr", "fr_fr"),
    ("ko", "ko_kr"),
];

#[derive(Clone, Debug)]
pub struct Row {
    pub sid: u64,
    pub file: String,
    pub text: String,
    pub samples: u64,
}

pub fn read_tsv(p: &Path) -> Result<Vec<Row>, String> {
    let s = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let mut rows = Vec::new();
    for line in s.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 6 {
            continue;
        }
        let (Ok(sid), Ok(samples)) = (f[0].parse(), f[5].parse()) else {
            continue;
        };
        rows.push(Row {
            sid,
            file: f[1].to_owned(),
            text: f[2].to_owned(),
            samples,
        });
    }
    Ok(rows)
}

/// First recording per sentence id, ordered by (id, file name).
pub fn unique_sorted(mut rows: Vec<Row>) -> Vec<Row> {
    rows.sort_by(|a, b| a.sid.cmp(&b.sid).then_with(|| a.file.cmp(&b.file)));
    rows.dedup_by_key(|r| r.sid);
    rows
}

/// Takes rows in order until `target` samples are reached.
pub fn pool(rows: &[Row], target: u64) -> Vec<Row> {
    let mut out = Vec::new();
    let mut sum = 0;
    for r in rows {
        if sum >= target {
            break;
        }
        sum += r.samples;
        out.push(r.clone());
    }
    out
}

struct Ctx<'a> {
    assets: &'a Path,
    root: PathBuf,
    rel_root: String,
    refs: Vec<Value>,
    files: Vec<PathBuf>,
    ffmpeg: &'a str,
    tmp: PathBuf,
}

fn silence(secs: f32) -> Vec<f32> {
    vec![0.0; (secs * synth::SR) as usize]
}

impl Ctx<'_> {
    fn audio(&self, lang_cfg: &str, split: &str, file: &str) -> Result<Vec<f32>, String> {
        wav::read_mono16k(&self.assets.join("fleurs").join(lang_cfg).join(split).join(file))
    }

    #[allow(clippy::too_many_arguments)]
    fn write(
        &mut self,
        sub: &str,
        name: &str,
        v: &[f32],
        text: &str,
        bounds: Vec<(f64, f64)>,
        src: Vec<String>,
        cat: &str,
    ) -> Result<(), String> {
        let dir = self.root.join(sub);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let p = dir.join(format!("{name}.wav"));
        std::fs::write(&p, wav::encode(16_000, &wav::to_i16(v))).map_err(|e| e.to_string())?;
        self.files.push(p);
        self.refs.push(json!({
            "id": format!("{cat}/{name}"),
            "category": cat,
            "file": format!("{}/{sub}/{name}.wav", self.rel_root),
            "text": text,
            "speech": bounds.iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>(),
            "duration": v.len() as f64 / 16_000.0,
            "sources": src,
        }));
        Ok(())
    }

    fn ffmpeg(&self, input: &[f32], args: &[&str], tag: &str) -> Result<Vec<f32>, String> {
        std::fs::create_dir_all(&self.tmp).map_err(|e| e.to_string())?;
        let inp = self.tmp.join(format!("{tag}-in.wav"));
        std::fs::write(&inp, wav::encode(16_000, &wav::to_i16(input))).map_err(|e| e.to_string())?;
        let run = |a: Vec<String>| -> Result<(), String> {
            let o = Command::new(self.ffmpeg)
                .args(&a)
                .output()
                .map_err(|e| format!("ffmpeg: {e}"))?;
            if !o.status.success() {
                return Err(format!("ffmpeg failed: {}", String::from_utf8_lossy(&o.stderr)));
            }
            Ok(())
        };
        let out = self.tmp.join(format!("{tag}-out.wav"));
        let base = ["-hide_banner", "-loglevel", "error", "-y", "-threads", "1"];
        let s = |x: &str| x.to_owned();
        if args.first() == Some(&"aac") {
            let mid = self.tmp.join(format!("{tag}-mid.aac"));
            let mut a: Vec<String> = base.iter().map(|x| s(x)).collect();
            a.extend(
                [
                    "-i",
                    &inp.to_string_lossy(),
                    "-ar",
                    "48000",
                    "-ac",
                    "2",
                    "-c:a",
                    "aac",
                    "-b:a",
                    "160k",
                    "-fflags",
                    "+bitexact",
                    "-flags:a",
                    "+bitexact",
                    "-f",
                    "adts",
                ]
                .map(s),
            );
            a.push(mid.to_string_lossy().into_owned());
            run(a)?;
            let mut b: Vec<String> = base.iter().map(|x| s(x)).collect();
            b.extend(
                [
                    "-i",
                    &mid.to_string_lossy(),
                    "-ar",
                    "16000",
                    "-ac",
                    "1",
                    "-c:a",
                    "pcm_s16le",
                    "-fflags",
                    "+bitexact",
                    "-flags:a",
                    "+bitexact",
                ]
                .map(s),
            );
            b.push(out.to_string_lossy().into_owned());
            run(b)?;
        } else {
            let mut a: Vec<String> = base.iter().map(|x| s(x)).collect();
            a.extend(["-i", &inp.to_string_lossy()].map(s));
            a.extend(args.iter().map(|x| s(x)));
            a.extend(
                [
                    "-ar",
                    "16000",
                    "-ac",
                    "1",
                    "-c:a",
                    "pcm_s16le",
                    "-fflags",
                    "+bitexact",
                    "-flags:a",
                    "+bitexact",
                ]
                .map(s),
            );
            a.push(out.to_string_lossy().into_owned());
            run(a)?;
        }
        wav::read_mono16k(&out)
    }
}

fn bounds(v: &[f32]) -> Vec<(f64, f64)> {
    synth::speech_bounds(v).into_iter().collect()
}

fn shift(b: Vec<(f64, f64)>, by: f64) -> Vec<(f64, f64)> {
    b.into_iter().map(|(a, e)| (a + by, e + by)).collect()
}

fn join(parts: &[Vec<f32>], gap: f32) -> (Vec<f32>, Vec<(f64, f64)>) {
    let mut out = Vec::new();
    let mut bs = Vec::new();
    for (i, p) in parts.iter().enumerate() {
        if i > 0 {
            out.extend(silence(gap));
        }
        let at = out.len() as f64 / 16_000.0;
        bs.extend(shift(bounds(p), at));
        out.extend_from_slice(p);
    }
    (out, bs)
}

fn has_numbers_or_caps(t: &str, lang: &str) -> bool {
    t.chars().any(|c| c.is_ascii_digit())
        || (lang != "ko"
            && t.split(|c: char| !c.is_alphanumeric())
                .any(|w| w.chars().count() >= 2 && w.chars().all(|c| c.is_alphabetic() && c.is_uppercase())))
}

/// Builds one split for every language plus the shared non-speech fixtures.
pub fn build(assets: &Path, repo: &Path, split: &str, ffmpeg: &str) -> Result<Vec<PathBuf>, String> {
    let fleurs_split = if split == "eval" { "test" } else { "dev" };
    let target = match split {
        "eval" => 19_200_000,
        "dev" => 4_800_000,
        _ => 0,
    };
    let rel_root = format!("fixtures/v1/{split}");
    let mut written = Vec::new();
    // Pools of every language first (A18 needs the English/Spanish one).
    let mut pools = Vec::new();
    let mut all_rows = Vec::new();
    for (lang, cfg) in LANGS {
        let rows = unique_sorted(read_tsv(
            &assets
                .join("fleurs")
                .join(cfg)
                .join(format!("{fleurs_split}.tsv")),
        )?);
        let p = if split == "smoke" {
            rows.iter().take(8).cloned().collect()
        } else {
            pool(&rows, target)
        };
        pools.push((lang, cfg, p));
        all_rows.push(rows);
    }
    for (li, (lang, cfg, p)) in pools.iter().enumerate() {
        let mut c = Ctx {
            assets,
            root: assets.join(&rel_root),
            rel_root: rel_root.clone(),
            refs: Vec::new(),
            files: Vec::new(),
            ffmpeg,
            tmp: assets.join("tmp").join(format!("{split}-{lang}")),
        };
        let at = |i: usize| &p[i % p.len()];
        let load = |c: &Ctx, r: &Row| c.audio(cfg, fleurs_split, &r.file);
        let name = |r: &Row| r.file.trim_end_matches(".wav").to_owned();
        let sub = |cat: &str| format!("{lang}/{cat}");
        // A01
        for r in p.iter() {
            let a = load(&c, r)?;
            c.write(
                &sub("A01"),
                &name(r),
                &a,
                &r.text,
                bounds(&a),
                vec![r.file.clone()],
                "A01",
            )?;
        }
        // A21 (smoke too: first 4).
        let a21: Vec<usize> = if split == "smoke" {
            (0..4).collect()
        } else {
            (200..220).collect()
        };
        for i in a21 {
            let r = at(i);
            let a = load(&c, r)?;
            let mut v = silence(5.0);
            v.extend_from_slice(&a);
            c.write(
                &sub("A21"),
                &name(r),
                &v,
                &r.text,
                shift(bounds(&a), 5.0),
                vec![r.file.clone()],
                "A21",
            )?;
        }
        if split == "smoke" {
            written.append(&mut c.files);
            write_refs(repo, split, lang, &c.refs)?;
            continue;
        }
        for i in 0..20 {
            let r = at(i);
            let a = c.ffmpeg(&load(&c, r)?, &["-af", "atempo=1.25"], "a02")?;
            c.write(
                &sub("A02"),
                &name(r),
                &a,
                &r.text,
                bounds(&a),
                vec![r.file.clone()],
                "A02",
            )?;
        }
        for i in 20..40 {
            let r = at(i);
            let src = load(&c, r)?;
            let mut a = src.clone();
            synth::gain(&mut a, -26.0);
            c.write(
                &sub("A03"),
                &name(r),
                &a,
                &r.text,
                bounds(&src),
                vec![r.file.clone()],
                "A03",
            )?;
        }
        for i in 40..60 {
            let r = at(i);
            let src = load(&c, r)?;
            let mut a = src.clone();
            let pk = synth::peak(&a).max(1e-6);
            for s in a.iter_mut() {
                *s /= pk;
            }
            synth::gain(&mut a, 9.0);
            synth::soft_clip(&mut a, 1.0);
            c.write(
                &sub("A04"),
                &name(r),
                &a,
                &r.text,
                bounds(&src),
                vec![r.file.clone()],
                "A04",
            )?;
        }
        for k in 0..5 {
            let rs: Vec<&Row> = (60 + 4 * k..64 + 4 * k).map(at).collect();
            let parts: Vec<Vec<f32>> = rs.iter().map(|r| load(&c, r)).collect::<Result<_, _>>()?;
            let (v, b) = join(&parts, 0.3);
            let text = rs.iter().map(|r| r.text.as_str()).collect::<Vec<_>>().join(" ");
            c.write(
                &sub("A06"),
                &format!("multi{k}"),
                &v,
                &text,
                b,
                rs.iter().map(|r| r.file.clone()).collect(),
                "A06",
            )?;
        }
        for i in 0..10 {
            let (r1, r2) = (at(80 + i), at(90 + i));
            let a1 = load(&c, r1)?;
            let mut a2 = load(&c, r2)?;
            let g = synth::active_rms(&a1) / synth::active_rms(&a2).max(1e-9) * synth::db(-6.0);
            for s in a2.iter_mut() {
                *s *= g;
            }
            let off = a1.len() * 2 / 5;
            let mut v = a1.clone();
            v.resize(v.len().max(off + a2.len()), 0.0);
            for (j, s) in a2.iter().enumerate() {
                v[off + j] += s;
            }
            c.write(
                &sub("A07"),
                &format!("overlap{i}"),
                &v,
                &r1.text,
                bounds(&a1),
                vec![r1.file.clone(), r2.file.clone()],
                "A07",
            )?;
        }
        let game = synth::game(9, 60.0);
        for i in 100..120 {
            let r = at(i);
            let src = load(&c, r)?;
            let v = synth::mix_at_snr(&src, &game, 10.0);
            c.write(
                &sub("A09"),
                &name(r),
                &v,
                &r.text,
                bounds(&src),
                vec![r.file.clone()],
                "A09",
            )?;
        }
        let music = synth::music(10, 60.0);
        for i in 120..140 {
            let r = at(i);
            let src = load(&c, r)?;
            let v = synth::mix_at_snr(&src, &music, 10.0);
            c.write(
                &sub("A10"),
                &name(r),
                &v,
                &r.text,
                bounds(&src),
                vec![r.file.clone()],
                "A10",
            )?;
        }
        // A16: 24 shortest, in pool order, 6 per file.
        let mut idx: Vec<usize> = (0..p.len()).collect();
        idx.sort_by_key(|&i| (p[i].samples, i));
        let mut short: Vec<usize> = idx.into_iter().take(24).collect();
        short.sort_unstable();
        for (k, ch) in short.chunks(6).enumerate() {
            let rs: Vec<&Row> = ch.iter().map(|&i| &p[i]).collect();
            let parts: Vec<Vec<f32>> = rs.iter().map(|r| load(&c, r)).collect::<Result<_, _>>()?;
            let (v, b) = join(&parts, 0.15);
            let text = rs.iter().map(|r| r.text.as_str()).collect::<Vec<_>>().join(" ");
            c.write(
                &sub("A16"),
                &format!("rapid{k}"),
                &v,
                &text,
                b,
                rs.iter().map(|r| r.file.clone()).collect(),
                "A16",
            )?;
        }
        for k in 0..3 {
            let rs: Vec<&Row> = (140 + 6 * k..146 + 6 * k).map(at).collect();
            let parts: Vec<Vec<f32>> = rs.iter().map(|r| load(&c, r)).collect::<Result<_, _>>()?;
            let (v, b) = join(&parts, 0.0);
            let text = rs.iter().map(|r| r.text.as_str()).collect::<Vec<_>>().join(" ");
            c.write(
                &sub("A17"),
                &format!("long{k}"),
                &v,
                &text,
                b,
                rs.iter().map(|r| r.file.clone()).collect(),
                "A17",
            )?;
        }
        // A18: this language + English (Spanish for English).
        let other = if *lang == "en" { 1 } else { 0 };
        let (_, ocfg, opool) = &pools[other];
        for i in 0..6 {
            let r1 = at(i);
            let r2 = &opool[i % opool.len()];
            let a1 = load(&c, r1)?;
            let a2 = c.audio(ocfg, fleurs_split, &r2.file)?;
            let (v, b) = join(&[a1, a2], 0.3);
            c.write(
                &sub("A18"),
                &format!("mixed{i}"),
                &v,
                &format!("{} {}", r1.text, r2.text),
                b,
                vec![r1.file.clone(), r2.file.clone()],
                "A18",
            )?;
        }
        for i in 160..180 {
            let r = at(i);
            let src = load(&c, r)?;
            let mut v = src.clone();
            Biquad::highpass(300.0, 0.707).apply(&mut v);
            Biquad::lowpass(3_400.0, 0.707).apply(&mut v);
            let noise = synth::white(19 + i as u64, v.len());
            let mut v = synth::mix_at_snr(&v, &noise, 20.0);
            synth::soft_clip(&mut v, 3.0);
            c.write(
                &sub("A19"),
                &name(r),
                &v,
                &r.text,
                bounds(&src),
                vec![r.file.clone()],
                "A19",
            )?;
        }
        for i in 180..200 {
            let r = at(i);
            let v = c.ffmpeg(&load(&c, r)?, &["aac"], "a20")?;
            c.write(
                &sub("A20"),
                &name(r),
                &v,
                &r.text,
                bounds(&v),
                vec![r.file.clone()],
                "A20",
            )?;
        }
        for i in 220..240 {
            let r = at(i);
            let a = load(&c, r)?;
            let end = synth::speech_bounds(&a)
                .map(|(_, e)| e)
                .unwrap_or(a.len() as f64 / 16_000.0);
            let cut = ((end * 16_000.0) as usize + 320).min(a.len());
            let v = a[..cut].to_vec();
            c.write(
                &sub("A22"),
                &name(r),
                &v,
                &r.text,
                bounds(&v),
                vec![r.file.clone()],
                "A22",
            )?;
        }
        let mut n23 = 0;
        for r in all_rows[li].iter() {
            if n23 == 20 {
                break;
            }
            if has_numbers_or_caps(&r.text, lang) {
                let a = load(&c, r)?;
                c.write(
                    &sub("A23"),
                    &name(r),
                    &a,
                    &r.text,
                    bounds(&a),
                    vec![r.file.clone()],
                    "A23",
                )?;
                n23 += 1;
            }
        }
        for i in 240..260 {
            let r = at(i);
            let src = load(&c, r)?;
            let block = 24_000;
            let ramp = 160;
            let v: Vec<f32> = src
                .iter()
                .enumerate()
                .map(|(j, s)| {
                    let b = j / block;
                    let pos = j % block;
                    let (from, to) = if b % 2 == 0 {
                        (synth::db(-20.0), 1.0)
                    } else {
                        (1.0, synth::db(-20.0))
                    };
                    let g = if b == 0 {
                        1.0
                    } else if pos < ramp {
                        from + (to - from) * pos as f32 / ramp as f32
                    } else {
                        to
                    };
                    s * g
                })
                .collect();
            c.write(
                &sub("A24"),
                &name(r),
                &v,
                &r.text,
                bounds(&src),
                vec![r.file.clone()],
                "A24",
            )?;
        }
        written.append(&mut c.files);
        write_refs(repo, split, lang, &c.refs)?;
    }
    // Shared non-speech fixtures.
    let mut c = Ctx {
        assets,
        root: assets.join(&rel_root),
        rel_root: rel_root.clone(),
        refs: Vec::new(),
        files: Vec::new(),
        ffmpeg,
        tmp: assets.join("tmp").join(format!("{split}-common")),
    };
    let (m, s, k, n) = if split == "smoke" {
        (30.0, 30.0, 0.0, 0.0)
    } else {
        (240.0, 120.0, 120.0, 120.0)
    };
    c.write(
        "common/A11",
        "music",
        &synth::music(if split == "smoke" { 111 } else { 11 }, m),
        "",
        vec![],
        vec![],
        "A11",
    )?;
    c.write("common/A12", "silence", &silence(s), "", vec![], vec![], "A12")?;
    if k > 0.0 {
        c.write(
            "common/A13",
            "keyboard",
            &synth::keyboard(13, k),
            "",
            vec![],
            vec![],
            "A13",
        )?;
        c.write(
            "common/A14",
            "notifications",
            &synth::notifications(14, n),
            "",
            vec![],
            vec![],
            "A14",
        )?;
    }
    written.append(&mut c.files);
    write_refs(repo, split, "common", &c.refs)?;
    let _ = std::fs::remove_dir_all(assets.join("tmp"));
    Ok(written)
}

fn write_refs(repo: &Path, split: &str, lang: &str, refs: &[Value]) -> Result<(), String> {
    let dir = repo.join("tests/captions/references/v1").join(split);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let body = serde_json::to_string_pretty(&json!({
        "suite": "CYEX-CAPTION-BENCH-V1",
        "split": split,
        "language": lang,
        "text_source": "FLEURS raw transcription (CC BY 4.0, Google)",
        "items": refs,
    }))
    .map_err(|e| e.to_string())?;
    std::fs::write(dir.join(format!("{lang}.json")), body).map_err(|e| e.to_string())
}
