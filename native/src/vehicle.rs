use rquickjs::{Ctx, Exception, Function, TypedArray};
pub fn advance<'js>(
    ctx: Ctx<'js>,
    packet: TypedArray<'js, f64>,
    commands: Vec<f64>,
    dt: f64,
    terrain: Option<Function<'js>>,
) -> rquickjs::Result<TypedArray<'js, f64>> {
    let sample = terrain.map(|f| {
        move |x: f64, y: f64| -> rquickjs::Result<[f64; 7]> {
            let v: Vec<f64> = f.call((x, y))?;
            v.try_into().map_err(|_| rquickjs::Error::Unknown)
        }
    });
    let commands = commands
        .try_into()
        .map_err(|_| Exception::throw_message(&ctx, "Comandi non validi"))?;
    // Decode into owned Rust state before terrain callbacks can detach the source.
    let state = circuit_core::vehicle::VehicleState::decode(unsafe { packet.as_slice() })
        .map_err(|msg| Exception::throw_message(&ctx, msg))?;
    let out = state.advance(commands, dt, sample, |msg| {
        Exception::throw_message(&ctx, msg)
    })?;
    TypedArray::new(ctx, out)
}
