use circuit_core::surface::{Input, Sampler};
use rquickjs::{Ctx, Function, Object, Result};
use std::rc::Rc;
pub fn build(ctx: Ctx<'_>, json: String) -> Result<Object<'_>> {
    let input = serde_json::from_str::<Input>(&json).map_err(|_| {
        rquickjs::Exception::throw_message(&ctx, "Altimetria del circuito non valida")
    })?;
    let sampler = Rc::new(Sampler::new(input));
    let object = Object::new(ctx.clone())?;
    let copy = sampler.clone();
    object.set(
        "sample",
        Function::new(ctx.clone(), move |x: f64, y: f64| {
            copy.sample(x, y).to_vec()
        })?,
    )?;
    object.set(
        "visualHeight",
        Function::new(ctx, move |x: f64, y: f64| {
            let data = sampler.sample(x, y);
            let dist = (data[6] - 10.0).max(0.0);
            data[0] * (-dist * dist / (95.0 * 95.0)).exp()
        })?,
    )?;
    Ok(object)
}
