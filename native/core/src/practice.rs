use serde::Serialize;

#[derive(Default, Serialize)]
pub struct Experience {
    centres: Vec<Centre>,
    samples: u64,
}

#[derive(Serialize)]
struct Centre {
    values: Vec<f64>,
    count: u64,
}

impl Experience {
    pub fn remember(&mut self, speed: f64, features: &[f64]) {
        if !speed.is_finite() || speed.abs() < 2. || features.is_empty() {
            return;
        }
        self.samples += 1;
        let mut nearest = 0;
        let mut distance = f64::INFINITY;
        for (i, c) in self.centres.iter().enumerate() {
            let d = c
                .values
                .iter()
                .zip(features)
                .map(|(x, y)| (x - y) * (x - y))
                .sum::<f64>()
                / features.len() as f64;
            if d < distance {
                distance = d;
                nearest = i;
            }
        }
        if distance > 0.0225 {
            let new = || Centre {
                values: features.to_vec(),
                count: 1,
            };
            if self.centres.len() < 12 {
                self.centres.push(new());
                return;
            }
            // The reference chooses the last centre on equal frequencies.
            let rare = self
                .centres
                .iter_mut()
                .rev()
                .min_by_key(|c| c.count)
                .unwrap();
            if rare.count <= 2 {
                *rare = new();
                return;
            }
        }
        let c = &mut self.centres[nearest];
        c.count += 1;
        let rate = 1. / c.count as f64;
        for (x, y) in c.values.iter_mut().zip(features) {
            *x += (*y - *x) * rate;
        }
    }
    pub fn empty(&self) -> bool {
        self.samples == 0
    }
}

pub struct Practice {
    pub stagnation: u32,
    pub frontier: f64,
    pub scale: f64,
}

impl Practice {
    pub fn eligible(&self, progress: f64) -> bool {
        self.stagnation >= 3 && self.frontier >= 50. * self.scale && progress >= self.frontier * 0.9
    }
    pub fn capture(
        &self,
        progress: f64,
        speed: f64,
        saved: Option<(f64, f64)>,
        throttle: f64,
        brake: f64,
    ) -> bool {
        if !self.eligible(progress) {
            return false;
        }
        let (previous, old_speed) = saved.unwrap_or((f64::NEG_INFINITY, f64::INFINITY));
        (speed > 2. && progress > previous + 0.02 * self.scale)
            || (speed <= 0.8 && brake >= 0.05 && throttle <= 0.05 && old_speed > 0.8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn moving_contexts_only() {
        let mut e = Experience::default();
        for v in [0., 1.99, f64::NAN] {
            e.remember(v, &[1.]);
        }
        assert!(e.empty());
        e.remember(-2., &[0.]);
        e.remember(2., &[0.1]);
        assert_eq!(e.centres[0].values, [0.05]);
        for i in 1..=12 {
            e.remember(3., &[i as f64]);
        }
        assert_eq!(e.centres.len(), 12);
        assert_eq!(e.centres[11].values, [12.]);
        assert_eq!(e.centres[0].count, 2);
    }
    #[test]
    fn practice_progress_and_stall() {
        let p = Practice {
            stagnation: 3,
            frontier: 100.,
            scale: 2.,
        };
        assert!(!p.capture(89., 3., None, 0., 0.));
        assert!(p.capture(90., 3., None, 0., 0.));
        assert!(!p.capture(90.03, 3., Some((90., 4.)), 0., 0.));
        assert!(p.capture(90., 0.8, Some((90., 4.)), 0.05, 0.05));
        assert!(!p.capture(90., 0.8, Some((90., 0.8)), 0., 1.));
    }
}
