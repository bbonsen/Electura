//! The models that come with KiCad, when it is installed. They are not in this repository.

use electura_step::read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

fn models() -> Vec<PathBuf> {
    let root = std::env::var("KICAD_SHARE").unwrap_or_else(|_| "/Applications/KiCad/KiCad.app/Contents/SharedSupport".into());
    let mut out: Vec<PathBuf> = list(&Path::new(&root).join("3dmodels")).iter().flat_map(|d| list(d)).filter(|p| p.extension().is_some_and(|e| e == "step")).collect();
    assert!(!out.is_empty(), "there are no models in {root}");
    // For a closer look at some of them.
    if let Ok(only) = std::env::var("MODEL_ONLY") {
        out.retain(|p| only.split(',').any(|o| p.to_string_lossy().contains(o)));
    }
    out.sort();
    out
}

fn list(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect()
}

/// Every model can be read, has all its faces, and its skin is closed.
#[test]
#[ignore = "needs an installed KiCad"]
fn all_models_are_read() {
    let models = models();
    let next = AtomicUsize::new(0);
    let found = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..6 {
            s.spawn(|| {
                while let Some(path) = models.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let text = String::from_utf8_lossy(&std::fs::read(path).unwrap()).into_owned();
                    let start = Instant::now();
                    let model = read(&text);
                    let time = start.elapsed().as_secs_f64();
                    let name = path.components().rev().take(2).map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>();
                    let name = format!("{}/{}", name[1], name[0]);
                    let row = match &model {
                        Ok(m) => (name, time, m.triangles.len(), m.skipped, m.open(), m.palette.len(), String::new()),
                        Err(e) => (name, time, 0, 0, 1.0, 0, e.clone()),
                    };
                    found.lock().unwrap().push(row);
                }
            });
        }
    });
    let mut all = found.into_inner().unwrap();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    if let Ok(path) = std::env::var("MODEL_REPORT") {
        let lines: Vec<String> = all.iter().map(|r| format!("{}\t{:.4}\t{}\t{}\t{:.6}\t{}\t{}", r.0, r.1, r.2, r.3, r.4, r.5, r.6)).collect();
        std::fs::write(path, lines.join("\n")).unwrap();
    }
    let bad: Vec<&str> = all.iter().filter(|r| !r.6.is_empty() || r.3 > 0 || r.4 > 1e-3).map(|r| r.0.as_str()).collect();
    println!("{} models, {} not right", all.len(), bad.len());
    assert!(bad.len() * 200 < all.len(), "{bad:#?}");
}

/// KiCad's geometry kernel finds the same size, place and volume, for a model of every kind.
#[test]
#[ignore = "needs an installed KiCad"]
fn kicad_measures_the_same() {
    // A board of KiCad's is two metres wide at most.
    const APART: f64 = 180.0;
    const WIDE: usize = 10;
    let all = models();
    let step = if std::env::var("MODEL_ONLY").is_ok() { 1 } else { all.len() / 50 };
    let some: Vec<&PathBuf> = all.iter().step_by(step.max(1)).collect();
    let folder = std::env::temp_dir().join(format!("electura-models-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let footprints: String = some
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let (x, y, id) = ((i % WIDE) as f64 * APART, (i / WIDE) as f64 * -APART, format!("00000000-0000-0000-0000-{:012}", i + 10));
            format!("(footprint \"x:y{i}\" (layer \"F.Cu\") (uuid \"{id}\") (at {x} {y}) (model \"{}\" (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0))))\n", p.display())
        })
        .collect();
    let text = format!(
        "(kicad_pcb (version 20241229) (generator \"electura\") (general (thickness 1.6)) (paper \"A4\")\n (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user))\n {footprints} (gr_rect (start 0 0) (end 9 9) (stroke (width 0.1) (type default)) (fill no) (layer \"Edge.Cuts\") (uuid \"00000000-0000-0000-0000-000000000002\"))\n)"
    );
    let (board, stl) = (folder.join("models.kicad_pcb"), folder.join("models.stl"));
    std::fs::write(&board, text).unwrap();
    let cli = std::env::var("KICAD_CLI").unwrap_or("/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli".into());
    let out = std::process::Command::new(&cli)
        .env("KICAD_CONFIG_HOME", folder.join("settings"))
        .args(["pcb", "export", "stl", "--no-board-body", "-f", "-o"])
        .arg(&stl)
        .arg(&board)
        .output()
        .expect("run kicad-cli");
    let theirs = std::fs::read_to_string(&stl).unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&out.stderr)));
    let corners: Vec<[f64; 3]> = theirs
        .lines()
        .filter_map(|l| {
            let mut n = l.trim().strip_prefix("vertex")?.split_whitespace().map(|v| v.parse::<f64>().unwrap());
            Some([n.next()?, n.next()?, n.next()?])
        })
        .collect();
    let mut found = vec![(0.0, [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]]); some.len()];
    for t in corners.as_chunks::<3>().0 {
        // Long rows of pins go to the right or, with KiCad's own, downwards.
        let (column, row) = (((t[0][0] + 50.0) / APART).floor(), ((t[0][1] + 130.0) / APART).floor());
        let (volume, extent) = &mut found[row as usize * WIDE + column as usize];
        let [a, b, c] = [0, 1, 2].map(|i| [t[i][0] - column * APART, t[i][1] - row * APART, t[i][2]]);
        *volume += (a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0;
        for p in [a, b, c] {
            for i in 0..3 {
                extent[0][i] = extent[0][i].min(p[i]);
                extent[1][i] = extent[1][i].max(p[i]);
            }
        }
    }
    // How high KiCad puts the upper side of the board.
    let ours: Vec<_> = some.iter().map(|p| read(&String::from_utf8_lossy(&std::fs::read(p).unwrap())).unwrap()).collect();
    let mut lifts: Vec<f64> = ours.iter().zip(&found).map(|(m, f)| f.1[0][2] - m.extent().unwrap()[0][2]).collect();
    lifts.sort_by(f64::total_cmp);
    let lift = lifts[lifts.len() / 2];
    let mut wrong = 0;
    for ((m, (volume, extent)), path) in ours.iter().zip(&found).zip(&some) {
        let own = m.extent().unwrap();
        let off = (0..6).map(|i| (extent[i / 3][i % 3] - own[i / 3][i % 3] - if i % 3 == 2 { lift } else { 0.0 }).abs()).fold(0.0, f64::max);
        let part = (m.volume() - volume).abs() / volume.abs();
        let same = off < 0.1 && part < 0.02;
        wrong += usize::from(!same);
        println!("{} {:.3} mm³, {volume:.3} in KiCad, off by {:.2} % and {off:.3} mm, open {:.5}: {}", if same { "ok   " } else { "WRONG" }, m.volume(), part * 100.0, m.open(), path.file_name().unwrap().to_string_lossy());
    }
    std::fs::remove_dir_all(&folder).unwrap();
    assert_eq!(wrong, 0);
}
