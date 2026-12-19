use circuit_core::reward::{self, missing_laps};
use rquickjs::{Ctx, Exception, Function, TypedArray};
pub fn install(ctx: Ctx<'_>) -> rquickjs::Result<()> {
    let globals = ctx.globals();
    globals.set("nativeRewardStep", Function::new(ctx.clone(), step)?)?;
    globals.set(
        "nativeRewardMissingLaps",
        Function::new(ctx.clone(), missing_laps)?,
    )?;
    globals.set(
        "nativeRewardComparison",
        Function::new(ctx.clone(), lap_comparison)?,
    )?;
    Ok(())
}

fn lap_comparison<'js>(
    ctx: Ctx<'js>,
    times: TypedArray<'js, f64>,
    reference: f64,
) -> rquickjs::Result<TypedArray<'js, f64>> {
    let out = reward::lap_comparison(unsafe { times.as_slice() }, reference);
    TypedArray::new(ctx, out)
}
pub fn step<'js>(
    ctx: Ctx<'js>,
    packet: TypedArray<'js, f64>,
) -> rquickjs::Result<TypedArray<'js, f64>> {
    let out = reward::step(unsafe { packet.as_slice() })
        .map_err(|e| Exception::throw_message(&ctx, e))?;
    TypedArray::new(ctx, out)
}
