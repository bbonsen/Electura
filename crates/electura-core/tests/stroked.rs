//! A track is cut out of a zone as one band: that has to be the area of its stretches one by one.

use electura_core::clip::{area2, grown, stroked, Scene, NM};

/// Numbers that look random, the same ones every time.
struct Dice(u64);
impl Dice {
    fn roll(&mut self, from: f64, to: f64) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        from + (to - from) * ((self.0 >> 33) as f64 / (1u64 << 31) as f64)
    }
}

#[test]
fn a_band_is_the_area_of_its_stretches() {
    let mut dice = Dice(7);
    for case in 0..120 {
        // Straight stretches and arcs of short ones, tight and wide, also over themselves.
        let mut line = vec![[dice.roll(-5.0, 5.0), dice.roll(-5.0, 5.0)]];
        let mut way = dice.roll(-3.0, 3.0);
        for _ in 0..1 + case % 6 {
            let (mut at, turn) = (line[line.len() - 1], dice.roll(-3.1, 3.1));
            if dice.roll(0.0, 1.0) < 0.5 {
                let (n, radius) = (2 * dice.roll(1.0, 15.0) as usize, dice.roll(0.05, 4.0));
                for _ in 0..n {
                    way += turn / n as f64;
                    let step = radius * turn.abs() / n as f64;
                    at = [at[0] + step * way.cos(), at[1] + step * way.sin()];
                    line.push(at);
                }
            } else {
                way += turn;
                let step = dice.roll(0.01, 6.0);
                line.push([at[0] + step * way.cos(), at[1] + step * way.sin()]);
            }
        }
        let r = dice.roll(0.05, 1.2);
        let scene = || {
            let mut scene = Scene::default();
            scene.add(0, &stroked(&line, r));
            line.windows(2).for_each(|l| scene.add(1, &grown(l, r)));
            scene
        };
        let mut whole = Scene::default();
        line.windows(2).for_each(|l| whole.add(0, &grown(l, r)));
        let area = |pieces: Vec<electura_core::clip::Piece>| pieces.iter().map(|p| p.area2()).sum::<i128>() as f64 / 2.0 / NM / NM;
        let all = area(whole.combine(|w| w[0] > 0));
        // Ends of single stretches stick out of the band by no more than their arcs are off.
        let other = area(scene().combine(|w| (w[0] > 0) != (w[1] > 0)));
        let length: f64 = line.windows(2).map(|l| (l[1][0] - l[0][0]).hypot(l[1][1] - l[0][1])).sum();
        assert!(other < 0.005 * (2.0 * length + 7.0 * r), "case {case}: {other} mm² of {all}");
        // Nowhere does it count against what else is there.
        assert!(scene().combine(|w| w[0] < 0).is_empty(), "case {case}");
    }
    assert_eq!(stroked(&[[0.0, 0.0], [1.0, 0.0]], 0.5), grown(&[[0.0, 0.0], [1.0, 0.0]], 0.5));
    assert!(area2(&stroked(&[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]], 0.5)) > 0);
}
