use super::{Car, Cockpit, SteeringWheel};
use bevy::{
    camera::{RenderTarget, visibility::RenderLayers},
    gltf::GltfMaterialName,
    prelude::*,
    render::render_resource::TextureFormat,
};

#[derive(Component)]
pub(crate) struct RearCamera;

#[derive(Resource)]
pub(crate) struct Mirror(Handle<StandardMaterial>);

// Mirror surfaces are visible only to the driver. Keeping them off the
// rear camera's layers prevents a texture read/write feedback loop.
pub fn bind_mirrors(
    mut commands: Commands,
    mirror: Res<Mirror>,
    surfaces: Query<(Entity, &GltfMaterialName), Added<GltfMaterialName>>,
) {
    for (entity, name) in &surfaces {
        if name.0 == "CockpitRearView" {
            commands
                .entity(entity)
                .insert((MeshMaterial3d(mirror.0.clone()), RenderLayers::layer(4)));
        }
    }
}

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
    assets: &AssetServer,
    images: &mut Assets<Image>,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let target = images.add(Image::new_target_texture(
        768,
        144,
        TextureFormat::Rgba8Unorm,
        Some(TextureFormat::Rgba8UnormSrgb),
    ));
    commands.spawn((
        RearCamera,
        Camera3d::default(),
        Camera {
            order: -2,
            is_active: false,
            clear_color: Color::srgb(0.64, 0.76, 0.85).into(),
            ..default()
        },
        Projection::Perspective(PerspectiveProjection {
            fov: 29_f32.to_radians(),
            near: 0.15,
            far: 550.,
            ..default()
        }),
        Msaa::Off,
        RenderTarget::Image(target.clone().into()),
        RenderLayers::from_layers(&[0, 1]),
    ));
    commands.insert_resource(Mirror(materials.add(StandardMaterial {
        base_color_texture: Some(target),
        base_color: Color::srgb(0.81, 0.88, 0.93),
        unlit: true,
        cull_mode: None,
        ..default()
    })));
    // Local +X is forward and +Z is driver's right.
    let cube = meshes.add(Cuboid::default());
    let mut paint = |r, g, b| {
        materials.add(StandardMaterial {
            base_color: Color::srgb_u8(r, g, b),
            unlit: true,
            ..default()
        })
    };
    let black = paint(9, 12, 16);
    let rim = paint(42, 49, 56);
    let amber = paint(255, 185, 37);
    let red = paint(243, 56, 47);
    let green = paint(51, 227, 150);
    let white = paint(231, 249, 255);
    let part = |color: &Handle<StandardMaterial>, x, y, z, dx, dy, dz| {
        (
            Mesh3d(cube.clone()),
            MeshMaterial3d(color.clone()),
            Transform::from_xyz(x, y, z).with_scale(Vec3::new(dx, dy, dz)),
        )
    };
    let assembly = |id| {
        SceneRoot(
            assets.load(bevy::gltf::GltfAssetLabel::Scene(id).from_asset("embedded://cockpit.glb")),
        )
    };
    commands
        .spawn((Cockpit, Transform::default(), Visibility::Hidden))
        .with_children(|cabin| {
            cabin.spawn(assembly(0));
            // Diffuse daylight from the windshield. Local range keeps the
            // fill on the driver controls, including when parked in shade.
            cabin.spawn((
                PointLight {
                    color: Color::srgb(0.86, 0.92, 1.0),
                    intensity: 1300.,
                    range: 1.2,
                    radius: 0.24,
                    ..default()
                },
                Transform::from_xyz(-0.15, 1.06, -0.22),
            ));
            cabin.spawn((
                SteeringWheel,
                Transform::from_xyz(0.197, 0.723, -0.306),
                assembly(1),
            ));
            // Fit the live display inside the original instrument housing.
            cabin
                .spawn((
                    Transform::from_xyz(
                        0.564 - 0.63 * 0.68,
                        0.795 - 0.822 * 0.68,
                        -0.306 + 0.32 * 0.68,
                    )
                    .with_scale(Vec3::splat(0.68)),
                    Visibility::Inherited,
                ))
                .with_children(|p| {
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
