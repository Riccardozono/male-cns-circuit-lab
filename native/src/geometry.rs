use circuit_core::geometry::Geometry;
use rquickjs::{Ctx, Function, Object, Result};
use std::rc::Rc;
pub fn build(ctx: Ctx<'_>, json: String) -> Result<Object<'_>> {
    let geometry = Rc::new(serde_json::from_str::<Geometry>(&json).map_err(|_| {
        rquickjs::Exception::throw_message(&ctx, "Geometria del circuito non valida")
    })?);
    let object = Object::new(ctx.clone())?;
    let sensors = geometry.clone();
    object.set(
        "sense",
        Function::new(ctx.clone(), move |car: Object<'_>, width: f64| {
            read_sensors(&sensors, car, width)
        })?,
    )?;
    let track = geometry.clone();
    object.set(
        "locate",
        Function::new(ctx.clone(), move |x, y| track.locate(x, y))?,
    )?;
    let track = geometry.clone();
    object.set(
        "onRoad",
        Function::new(ctx.clone(), move |x, y| track.on_road(x, y))?,
    )?;
    let track = geometry.clone();
    object.set(
        "raycast",
        Function::new(ctx.clone(), move |x, y, dx, dy, limit| {
            track.raycast(x, y, dx, dy, limit)
        })?,
    )?;
    object.set(
        "collided",
        Function::new(ctx, move |x, y, cos, sin, hx, hy| {
            geometry.collided(x, y, cos, sin, hx, hy)
        })?,
    )?;
    Ok(object)
}

fn read_sensors(track: &Geometry, car: Object<'_>, width: f64) -> Result<()> {
    use circuit_core::sensors::{Pose, Telemetry};
    let v: Object = car.get("vehicle")?;
    let wheels: rquickjs::Array = v.get("wheels")?;
    let mut t = Telemetry {
        speed: v.get("speedMps")?,
        longitudinal: car.get("longitudinalG")?,
        lateral: car.get("lateralG")?,
        total: car.get("totalG")?,
        slip_angle: car.get("slipAngle")?,
        yaw: car.get("yawRate")?,
        transfer: car.get("loadTransfer")?,
        rpm: v.get("rpm")?,
        gear: v.get("gear")?,
        slip: [0.; 4],
        tyre: [0.; 4],
        brake: [0.; 4],
    };
    for i in 0..4 {
        let wheel: Object = wheels.get(i)?;
        t.slip[i] = wheel.get("slip")?;
        t.tyre[i] = wheel.get("temperatureC")?;
        t.brake[i] = wheel.get("brakeC")?;
    }
    let pose = Pose {
        x: car.get("x")?,
        y: car.get("y")?,
        heading: car.get("heading")?,
        scale: car.get("pixelsPerMeter")?,
        footprint: car
            .get::<_, Option<bool>>("footprintSensorsEnabled")?
            .unwrap_or(false),
    };
    let values = track.sensors(&pose, width, &t);
    car.set("inputs", values[..11].to_vec())?;
    car.set("physicsInputs", values[11..].to_vec())?;
    car.set("sensorVector", values.to_vec())
}
