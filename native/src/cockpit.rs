use super::{Car, Cockpit, SteeringWheel};
use bevy::prelude::*;

#[derive(Component)]
pub(crate) enum Instrument {
    Digit(usize, u8),
    Shift(u8),
}

const SEGMENTS: [u8; 10] = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];

fn digits(speed: f64, gear: i32) -> [u8; 4] {
    let kmh = (speed.abs() * 3.6).round().min(999.) as usize;
    [
        if kmh >= 100 { SEGMENTS[kmh / 100] } else { 0 },
        if kmh >= 10 {
            SEGMENTS[kmh / 10 % 10]
        } else {
            0
        },
        SEGMENTS[kmh % 10],
        SEGMENTS[gear.clamp(0, 9) as usize],
    ]
}

impl Instrument {
    pub(super) fn lit(&self, car: &Car) -> bool {
        match *self {
            Self::Digit(i, mask) => digits(car.speed, car.gear)[i] & mask != 0,
            // Last light at the 992 automatic upshift threshold.
            Self::Shift(i) => car.rpm >= 2750. + 500. * f64::from(i),
        }
    }
}

pub(super) fn cockpit_model(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    // All parts share a unit mesh. Local +X is forward and +Z is driver's right.
    let cube = meshes.add(Cuboid::default());
    let cylinder = meshes.add(Cylinder::new(1., 1.));
    let mut paint = |r, g, b| {
        materials.add(StandardMaterial {
            base_color: Color::srgb_u8(r, g, b),
            unlit: true,
            ..default()
        })
    };
    let black = paint(9, 12, 16);
    let suede = paint(26, 31, 37);
    let rim = paint(42, 49, 56);
    let metal = paint(97, 108, 116);
    let amber = paint(255, 185, 37);
    let red = paint(243, 56, 47);
    let green = paint(51, 227, 150);
    let blue = paint(38, 165, 246);
    let white = paint(231, 249, 255);
    let part = |color: &Handle<StandardMaterial>, x, y, z, dx, dy, dz| {
        (
            Mesh3d(cube.clone()),
            MeshMaterial3d(color.clone()),
            Transform::from_xyz(x, y, z).with_scale(Vec3::new(dx, dy, dz)),
        )
    };
    let knob = |color: &Handle<StandardMaterial>, x, y, z, r| {
        (
            Mesh3d(cylinder.clone()),
            MeshMaterial3d(color.clone()),
            Transform::from_xyz(x, y, z)
                .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2))
                .with_scale(Vec3::new(r, 0.009, r)),
        )
    };
    commands
        .spawn((Cockpit, Transform::default(), Visibility::Hidden))
        .with_children(|p| {
            // Dashboard with recessed fascia, windshield seals and inclined A-pillars.
            p.spawn(part(&suede, 0.75, 0.613, 0., 0.46, 0.23, 1.82));
            p.spawn(part(&rim, 0.72, 0.732, 0., 0.39, 0.009, 1.81));
            p.spawn(part(&black, 0.94, 0.75, 0., 0.06, 0.04, 1.84));
            p.spawn(part(&black, 0.515, 0.63, 0., 0.016, 0.112, 1.82));
            p.spawn(part(&metal, 0.511, 0.709, 0., 0.022, 0.004, 1.82));
            for side in [-1., 1.] {
                for (color, x, w) in [(&black, 0.585, 0.067), (&suede, 0.54, 0.037)] {
                    let (m, c, t) = part(color, x, 1.04, side * 0.875, w, 1.06, w);
                    p.spawn((m, c, t.with_rotation(Quat::from_rotation_z(0.78))));
                }
                p.spawn(part(&black, 0.53, 0.72, side * 0.851, 0.93, 0.07, 0.12));
            }
            // Door lining below the sill prevents a view through the chassis.
            for side in [-1., 1.] {
                p.spawn(part(&suede, 0.12, 0.435, side * 0.865, 1.86, 0.51, 0.084));
                p.spawn(part(&rim, 0.12, 0.66, side * 0.814, 1.86, 0.012, 0.028));
            }
            for z in [-0.686, 0.07, 0.26, 0.67] {
                p.spawn(part(&rim, 0.501, 0.633, z, 0.012, 0.081, 0.157));
                p.spawn(part(&black, 0.493, 0.633, z, 0.008, 0.071, 0.144));
                for i in -2..=2 {
                    p.spawn(part(
                        &suede,
                        0.487,
                        0.633 + i as f32 * 0.013,
                        z,
                        0.012,
                        0.005,
                        0.141,
                    ));
                }
            }
            // Fixed binnacle stays readable when steering.
            p.spawn(part(&suede, 0.72, 0.811, -0.32, 0.16, 0.18, 0.357));
            p.spawn(part(&black, 0.681, 0.904, -0.32, 0.172, 0.012, 0.37));
            p.spawn(part(&rim, 0.637, 0.822, -0.32, 0.008, 0.139, 0.322));
            p.spawn(part(&black, 0.63, 0.822, -0.32, 0.008, 0.132, 0.315));
            p.spawn(part(&rim, 0.624, 0.807, -0.284, 0.002, 0.085, 0.003));
            for i in 0..13 {
                let z = -0.452 + i as f32 * 0.022;
                p.spawn(part(&rim, 0.624, 0.869, z, 0.002, 0.012, 0.018));
                let color = if i < 6 {
                    &green
                } else if i < 10 {
                    &amber
                } else {
                    &red
                };
                p.spawn((
                    Instrument::Shift(i),
                    part(color, 0.62, 0.869, z, 0.003, 0.012, 0.018),
                ));
            }
            for (i, z) in [-0.432, -0.378, -0.324, -0.224].into_iter().enumerate() {
                let unit = if i == 3 { 0.041 } else { 0.033 };
                let ink = if i == 3 { &amber } else { &white };
                for (bit, (u, v)) in [
                    (0., 1.),
                    (0.5, 0.5),
                    (0.5, -0.5),
                    (0., -1.),
                    (-0.5, -0.5),
                    (-0.5, 0.5),
                    (0., 0.),
                ]
                .into_iter()
                .enumerate()
                {
                    let (h, w) = if u == 0. { (0.16, 0.93) } else { (0.88, 0.16) };
                    p.spawn((
                        Instrument::Digit(i, 1 << bit),
                        part(
                            ink,
                            0.621,
                            0.807 + unit * v,
                            z + unit * u,
                            0.003,
                            h * unit,
                            w * unit,
                        ),
                    ));
                }
            }
            p.spawn((
                SteeringWheel,
                Transform::from_xyz(0.39, 0.705, -0.32),
                Visibility::Inherited,
            ))
            .with_children(|w| {
                w.spawn(part(&black, 0., 0., 0., 0.035, 0.161, 0.293));
                w.spawn(part(&rim, -0.019, 0., 0., 0.008, 0.147, 0.269));
                w.spawn(part(&suede, -0.025, 0., 0., 0.007, 0.137, 0.257));
                w.spawn(part(&black, 0., 0.102, 0., 0.039, 0.033, 0.255));
                w.spawn(part(&amber, -0.002, 0.103, 0., 0.043, 0.034, 0.014));
                for side in [-1., 1.] {
                    let z = side * 0.145;
                    w.spawn(part(&metal, 0.052, 0.03, z * 0.78, 0.01, 0.121, 0.042));
                    w.spawn((
                        Mesh3d(meshes.add(Capsule3d::new(0.027, 0.137))),
                        MeshMaterial3d(black.clone()),
                        Transform::from_xyz(0., 0., z),
                    ));
                    for sign in [-1., 1.] {
                        let (m, c, t) = part(&black, 0., sign * 0.092, z * 0.9, 0.041, 0.036, 0.06);
                        w.spawn((
                            m,
                            c,
                            t.with_rotation(Quat::from_rotation_x(side * sign * 0.56)),
                        ));
                    }
                    for (j, ink) in [if side < 0. { &red } else { &blue }, &amber, &green]
                        .into_iter()
                        .enumerate()
                    {
                        let y = 0.052 - j as f32 * 0.032;
                        w.spawn(knob(&black, -0.032, y, z * 0.73, 0.015));
                        w.spawn(knob(ink, -0.04, y, z * 0.73, 0.01));
                    }
                    w.spawn(knob(&black, -0.035, 0.023, z * 0.42, 0.024));
                    w.spawn(knob(&metal, -0.042, 0.023, z * 0.42, 0.017));
                    w.spawn(part(&white, -0.049, 0.034, z * 0.42, 0.006, 0.014, 0.004));
                }
                w.spawn(knob(&black, -0.035, 0., 0., 0.038));
                w.spawn(knob(&amber, -0.042, 0., 0., 0.02));
            });
        });
}

#[test]
fn dashboard_rounds_kmh_and_blanks_leading_zeroes() {
    assert_eq!(digits(0., 1), [0, 0, SEGMENTS[0], SEGMENTS[1]]);
    assert_eq!(digits(6., 2), [0, SEGMENTS[2], SEGMENTS[2], SEGMENTS[2]]);
    assert_eq!(
        digits(50., 5),
        [SEGMENTS[1], SEGMENTS[8], SEGMENTS[0], SEGMENTS[5]]
    );
}
