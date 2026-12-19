//! Sensor order is part of the trained policy contract.
use crate::geometry::Geometry;
use std::f64::consts::FRAC_PI_2;

pub const ANGLES: [f64; 11] = [
    -1.25, -0.8, -0.4, 0., 0.4, 0.8, 1.25, -1.45, -1.05, 1.05, 1.45,
];
const RANGE: f64 = 240.;

pub struct Pose {
    pub x: f64,
    pub y: f64,
    pub heading: f64,
    pub scale: f64,
    pub footprint: bool,
}

pub struct Telemetry {
    pub speed: f64,
    pub longitudinal: f64,
    pub lateral: f64,
    pub total: f64,
    pub slip_angle: f64,
    pub yaw: f64,
    pub transfer: f64,
    pub rpm: f64,
    pub gear: f64,
    pub slip: [f64; 4],
    pub tyre: [f64; 4],
    pub brake: [f64; 4],
}

impl Geometry {
    pub fn distances(&self, p: &Pose) -> [f64; 11] {
        ANGLES.map(|a| {
            self.raycast(
                p.x,
                p.y,
                (p.heading + a).cos(),
                (p.heading + a).sin(),
                RANGE,
            )
        })
    }
    fn clearance(&self, p: &Pose) -> [f64; 3] {
        let (hx, hy) = (4.619 * 0.5 * p.scale, 2.05 * 0.5 * p.scale);
        let (c, s) = (p.heading.cos(), p.heading.sin());
        let from = |end: f64, side: f64| {
            let x = p.x + end * hx * c - side * hy * s;
            let y = p.y + end * hx * s + side * hy * c;
            let a = p.heading + side * FRAC_PI_2;
            if self.on_road(x, y) {
                self.raycast(x, y, a.cos(), a.sin(), RANGE)
            } else {
                0.
            }
        };
        let side = |sign| from(-1., sign).min(from(1., sign));
        [side(-1.), side(1.), from(1., 0.)]
    }
    pub fn sensors(&self, p: &Pose, half_width: f64, t: &Telemetry) -> [f64; 28] {
        let d = self.distances(p);
        let range = if half_width < 20. {
            (half_width * 5.).clamp(32., RANGE)
        } else {
            RANGE
        };
        let mut result = [0.; 28];
        for (i, distance) in d.iter().enumerate() {
            result[i] = (distance / if i == 3 { RANGE } else { range }).clamp(0., 1.);
        }
        let [l, r, front] = if p.footprint {
            self.clearance(p)
        } else {
            [
                (d[1] + d[2] + d[0] * 0.35) / 2.35,
                (d[4] + d[5] + d[6] * 0.35) / 2.35,
                d[3],
            ]
        };
        let signed = |v: f64| v.clamp(-1., 1.);
        let unit = |v: f64| v.clamp(0., 1.);
        let diff = |l: f64, r: f64| signed((r - l) / (l + r).max(1.));
        result[11..].copy_from_slice(&[
            unit(t.speed / 100.),
            signed(t.longitudinal / 2.5),
            signed(t.lateral / 2.5),
            unit(t.total / 3.),
            signed(t.slip_angle / FRAC_PI_2),
            signed(t.yaw / 4.5),
            signed(t.transfer),
            diff(l, r),
            diff((d[0] + d[7]) * 0.5, (d[6] + d[10]) * 0.5),
            unit(front / RANGE),
            unit((l + r) / (2. * range)),
            unit(t.rpm / 9250.),
            signed(t.gear / 6.),
            signed((t.slip[2] + t.slip[3]) * 0.5),
            signed((t.slip[0] + t.slip[1]) * 0.5),
            unit(t.tyre.iter().sum::<f64>() / 4. / 150.),
            unit(t.brake.iter().sum::<f64>() / 4. / 1000.),
        ]);
        result
    }
}
