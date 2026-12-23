//! Damaged packs and hostile text: no panic, no hang, no more than 64 MB. They start from a real
//! pack (`CYEX_TRANSLATE_PACKS`) and count what the process holds. Run them alone:
//! `cargo test --release -p cyex-translate hostile -- --ignored --test-threads=1`

use std::alloc::{GlobalAlloc, Layout as Block, System};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

use crate::pack::{Layout, Pack, WEIGHTS_END};
use crate::protect::{self, Shown};
use crate::{Error, Limits, MAX_TEXT_BYTES, Translator};

const MB: usize = 1_000_000;
const MOST: usize = 64 * MB;
const ROUNDS: usize = 100_000;

/// The heap of this test program: now and at most.
struct Counting;
static NOW: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

// SAFETY: every call goes straight to the system's allocator; the counters are plain atomics.
#[allow(unsafe_code)]
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, block: Block) -> *mut u8 {
        PEAK.fetch_max(NOW.fetch_add(block.size(), Relaxed) + block.size(), Relaxed);
        // SAFETY: the caller's block, unchanged.
        unsafe { System.alloc(block) }
    }

    unsafe fn dealloc(&self, at: *mut u8, block: Block) {
        NOW.fetch_sub(block.size(), Relaxed);
        // SAFETY: `at` came from `System` with this block.
        unsafe { System.dealloc(at, block) }
    }
}

#[global_allocator]
static HEAP: Counting = Counting;

/// xorshift64*, so a failing round can be repeated.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() >> 16) as usize % n
    }
}

fn path(pair: &str) -> PathBuf {
    let folder = std::env::var_os("CYEX_TRANSLATE_PACKS").expect("set CYEX_TRANSLATE_PACKS");
    PathBuf::from(folder).join(format!("{pair}.pack"))
}

/// The file in a buffer, and where it starts so that its numbers line up.
fn aligned(pair: &str) -> (Vec<u8>, usize) {
    let len = std::fs::metadata(path(pair)).unwrap().len() as usize;
    let mut bytes: Vec<u8> = Vec::with_capacity(len + 64);
    let from = bytes.as_ptr().align_offset(64);
    bytes.resize(from, 0);
    std::io::Read::read_to_end(&mut std::fs::File::open(path(pair)).unwrap(), &mut bytes).unwrap();
    assert_eq!((bytes.len(), bytes.as_ptr().align_offset(4)), (from + len, 0));
    (bytes, from)
}

#[test]
#[ignore = "needs a pack, takes minutes"]
fn hostile_packs() {
    let (mut bytes, from) = aligned("spa-eng");
    let len = bytes.len() - from;
    PEAK.store(NOW.load(Relaxed), Relaxed);
    let mut random = Random(0x5eed);
    let (mut opened, mut answered, mut slowest) = (0, 0, Duration::ZERO);
    for round in 0..ROUNDS {
        // Truncated at any place, mostly in the vocabulary, or damaged in one to eight places.
        let end = match round % 4 {
            0 if round % 8 == 0 => random.below(len),
            0 => WEIGHTS_END + random.below(len - WEIGHTS_END),
            _ => len,
        };
        let mut undo = Vec::new();
        if end == len {
            for _ in 0..1 + random.below(8) {
                let at = match round % 4 {
                    1 => WEIGHTS_END + random.below(len - WEIGHTS_END),
                    // The layers after the vocabulary's weights: more numbers per byte.
                    2 => 8_000_000 + random.below(WEIGHTS_END - 8_000_000),
                    _ => random.below(len),
                };
                let new = match random.below(4) {
                    0 => 0xff,
                    1 => 0x7f,
                    2 => bytes[from + at] ^ (1 << random.below(8)),
                    _ => random.next() as u8,
                };
                undo.push((at, bytes[from + at]));
                bytes[from + at] = new;
            }
        }
        let start = Instant::now();
        if let Ok(layout) = Layout::read(&bytes[from..from + end]) {
            assert_eq!(end, len, "round {round}: accepted a truncated pack");
            opened += 1;
            let mut t = Translator::new(Pack::owned(bytes, from..from + end, layout));
            let limits = Limits {
                max_tokens: 4,
                cancel: None,
            };
            answered += usize::from(t.translate("No 3 más 📺", &limits).is_ok());
            bytes = t.into_pack().into_owned();
        }
        slowest = slowest.max(start.elapsed());
        for (at, old) in undo.into_iter().rev() {
            bytes[from + at] = old;
        }
    }
    let peak = PEAK.load(Relaxed);
    println!("{ROUNDS} packs: {opened} opened, {answered} answered, slowest {slowest:?}, heap peak {peak}");
    assert!(opened > 0 && opened < ROUNDS);
    assert!(slowest < Duration::from_secs(2), "{slowest:?}");
    assert!(peak <= MOST, "{peak}");
    // Undone, the pack still works.
    let layout = Layout::read(&bytes[from..]).unwrap();
    let mut t = Translator::new(Pack::owned(bytes, from..from + len, layout));
    assert_eq!(
        t.translate("No abras la puerta.", &Limits::default()).unwrap(),
        "Do not open the door."
    );
}

/// The same through real files and the mapping.
#[test]
#[ignore = "needs a pack"]
fn hostile_files() {
    let good = std::fs::read(path("fra-eng")).unwrap();
    let file = std::env::temp_dir().join(format!("cyex-translate-{}.pack", std::process::id()));
    let refused = |bytes: &[u8]| {
        std::fs::write(&file, bytes).unwrap();
        matches!(Pack::open(&file), Err(Error::Damaged(_)))
    };
    for end in [
        0,
        1,
        4096,
        WEIGHTS_END - 1,
        WEIGHTS_END,
        WEIGHTS_END + 5,
        good.len() - 1,
    ] {
        assert!(refused(&good[..end]), "{end}");
    }
    let mut long = good.clone();
    long.push(0);
    assert!(refused(&long));
    // The first piece's length: negative, zero, huge.
    for len in [-1i32, 0, i32::MIN, i32::MAX, 65] {
        let mut bad = good.clone();
        bad[WEIGHTS_END + 4..WEIGHTS_END + 8].copy_from_slice(&len.to_le_bytes());
        assert!(refused(&bad), "{len}");
    }
    std::fs::write(&file, &good).unwrap();
    let pack = Pack::open(&file).unwrap();
    #[cfg(windows)]
    assert!(
        std::fs::File::options().write(true).open(&file).is_err(),
        "writable while mapped"
    );
    drop(pack);
    std::fs::remove_file(&file).unwrap();
    assert!(matches!(Pack::open(&file), Err(Error::Io(_))));
    assert!(Pack::open(&std::env::temp_dir()).is_err());
}

const SCRAPS: [&str; 28] = [
    "hola",
    "que",
    "puerta",
    "enemigo",
    "No",
    "cañón",
    "3",
    "1.000",
    "½",
    "٣",
    "@Luz",
    "@",
    "!",
    "#tv",
    "/",
    ".",
    "https://",
    "https://a.b/c",
    "http://é",
    "Kappa",
    "\u{202e}",
    "\u{200b}",
    "\u{feff}",
    "مرحبا",
    "\0",
    "\n",
    "▁",
    "e\u{301}",
];

fn hostile_text(random: &mut Random) -> String {
    let mut text = String::new();
    let long = random.below(200) == 0;
    for _ in 0..random.below(if long { 3000 } else { 12 }) {
        match random.below(6) {
            0 => text.extend(char::from_u32(random.below(0x11_0000) as u32)),
            1 => text.push(random.below(0x20) as u8 as char),
            2 => text.push(char::from_u32(0x590 + random.below(0x100) as u32).unwrap_or(' ')),
            _ => text.push_str(SCRAPS[random.below(SCRAPS.len())]),
        }
        if random.below(3) > 0 {
            text.push(' ');
        }
    }
    text
}

#[test]
#[ignore = "needs a pack, takes minutes"]
fn hostile_lines() {
    let mut t = Translator::new(Pack::open(&path("spa-eng")).unwrap());
    PEAK.store(NOW.load(Relaxed), Relaxed);
    let mut random = Random(0xbad);
    let (mut new, mut direct, mut slowest) = (0, 0, Duration::ZERO);
    for round in 0..ROUNDS {
        let text = match round % 5000 {
            0 => "🟥".repeat(MAX_TEXT_BYTES / 4),
            1 => "a ".repeat(MAX_TEXT_BYTES / 2),
            2 => "e\u{301}".repeat(1_000_000),
            3 => "x".repeat(MAX_TEXT_BYTES),
            _ => hostile_text(&mut random),
        };
        // Names that aren't in the line, cut it anywhere, or break the rules.
        let emotes: Vec<String> = (0..random.below(4))
            .map(|_| match random.below(8) {
                0 => String::new(),
                1 => "Kappa".repeat(1 + random.below(40)),
                2 => text
                    .chars()
                    .skip(random.below(20))
                    .take(random.below(5))
                    .collect(),
                _ => SCRAPS[random.below(SCRAPS.len())].to_owned(),
            })
            .collect();
        let start = Instant::now();
        let limits = Limits {
            max_tokens: if round % 10 == 0 { usize::MAX } else { 8 },
            cancel: None,
        };
        if let Shown::New(out) = protect::translate(&text, &emotes, |s| t.translate(s, &limits)) {
            new += 1;
            let spans = |s| {
                protect::split(s, &emotes)
                    .into_iter()
                    .skip(1)
                    .step_by(2)
                    .collect::<Vec<_>>()
            };
            assert_eq!(spans(&text), spans(&out), "round {round}");
        }
        // And without the rules in front.
        direct += usize::from(t.translate(&text, &limits).is_ok());
        slowest = slowest.max(start.elapsed());
    }
    let peak = PEAK.load(Relaxed);
    println!("{ROUNDS} lines: {new} shown, {direct} direct, slowest {slowest:?}, heap peak {peak}");
    assert!(new > 0 && direct > 0);
    assert!(slowest < Duration::from_secs(2), "{slowest:?}");
    // The mapped pack on top.
    assert!(peak + t.into_pack().as_bytes().len() <= MOST, "{peak}");
}
